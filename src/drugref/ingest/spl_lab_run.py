# src/drugref/ingest/spl_lab_run.py
"""Orchestrate one lab-effect label ingest (#294 step 3): read -> resolve -> read
roles -> clear -> write -> check.

The ONLY writer of the SPL_LAB rows (db/091), per the architecture invariant:
the readers (`spl_lab`, `spl_lab_terms`, `spl_lab_read`) are pure, and this module
owns the transaction. It is `spl_run`'s sibling and follows its order, for its
reasons:

  1. read openFDA (every ranked section of every prescription or unkeyed label)
     and refuse a corpus with no kept label;
  2. read the registry, the class names, the class memberships and the term
     directions -- one transaction, rolled back before the expensive pass (a
     held snapshot pins `xmin` database-wide);
  3. scan DailyMed once for the labels openFDA does not key, and refuse a scan
     that dropped documents for a reading reason;
  4. resolve every label's subject and READ every wording -- still before the run
     exists, because reading is the slow part (minutes) and a crash in it must
     leave no unfinished `ingest_run` behind;
  5. only now open the run, clear this source, write, reconcile what landed
     against what was built, register the worklist questions, finish, commit.

ITS OWN SOURCE, `SPL_LAB`: rebuilding the DDI ingest (`SPL`) never deletes a lab
reading, nor the reverse (db/091).

WHAT THIS MODULE REFUSES TO DO: it reads no role and resolves no subject itself
(`spl_lab_read.read_wording`, `spl_lab.resolve`), stores no prose beyond the
bounded quote windows `spl_lab_quote` chooses (db/094's trigger enforces their
budget), and never retries or writes a partial run -- any exception once the run is
open rolls back everything.
"""
from __future__ import annotations

import collections
import logging
import pathlib
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass, field

import psycopg

from drugref import (provenance, questions, registry_read, spl_class_evidence,
                     spl_evidence)
from drugref import spl_lab_evidence as ev
from drugref.ingest import (spl_checks, spl_lab, spl_lab_comed, spl_lab_quote,
                            spl_lab_read, spl_official_names, spl_release, spl_run,
                            spl_subject)
from drugref.ingest.checksum import archived_checksum

log = logging.getLogger(__name__)


@dataclass(frozen=True, kw_only=True)
class LabSummary:
    """What one run read and wrote. Every count is of its own unit (labels,
    wordings, readings), named so; none is a statement count."""

    records_read: int
    labels: int
    skipped: Mapping[str, int]
    wordings: int
    label_sections: int
    dailymed_targets: int
    dailymed_found: int
    #: resolution -> LABELS (one subject row per label, db/093).
    labels_by_resolution: Mapping[str, int]
    occurrences: int
    #: role_read -> readings (occurrence rows, per wording, not per label).
    readings_by_role: Mapping[str, int] = field(default_factory=dict)
    #: decline reason -> `not_read` readings (`spl_lab_read.NOT_READ_REASONS`, #307).
    #: Counted here only: the stored `role_rule` of a `not_read` row is NULL.
    not_read_by_reason: Mapping[str, int] = field(default_factory=dict)
    #: Quote windows written, and the distinct characters they store (db/094).
    quotes: int = 0
    quoted_chars: int = 0
    #: own class display name -> readings where it was skipped as the label's own
    #: and would otherwise have been read (#304). Not stored: counted so a class
    #: wrongly held "own" (a noisy membership) shows on the run line.
    own_class_skips: Mapping[str, int] = field(default_factory=dict)

    def __str__(self) -> str:
        return (f"{self.labels:,} labels of {self.records_read:,} records "
                f"(skipped {dict(self.skipped)}), {self.wordings:,} wordings, "
                f"{self.label_sections:,} label sections; subjects "
                f"{dict(self.labels_by_resolution)}; {self.occurrences:,} readings "
                f"{dict(self.readings_by_role)}, not_read by reason "
                f"{dict(self.not_read_by_reason)}; {self.quotes:,} quote windows "
                f"({self.quoted_chars:,} characters); "
                f"{sum(self.own_class_skips.values()):,} readings skipped the "
                f"label's own class, most: "
                f"{collections.Counter(self.own_class_skips).most_common(8)}")


def subject_rows(
    labels: Sequence[spl_lab.LabLabel], recovered: Mapping,
    known_uniis: Mapping[str, str],
) -> list[ev.SubjectRow]:
    """One subject row per label (combination and unresolved included). Pure."""
    rows = []
    for label in labels:
        resolution, moiety = spl_lab.resolve(
            label.uniis, recovered.get(label.set_id), known_uniis)
        rows.append(ev.SubjectRow(set_id=label.set_id, version=label.version,
                                  moiety_uuid=moiety, resolution=resolution))
    return rows


def own_moieties_by_wording(
    labels: Sequence[spl_lab.LabLabel], subjects: Sequence[ev.SubjectRow],
) -> dict[str, frozenset[str]]:
    """text_key -> the subject drugs of every label carrying it. A wording's own
    drug is never read as its co-medication ("patients receiving lisinopril" in
    lisinopril's label). Pure; `subjects` is parallel to `labels`."""
    own: dict[str, set[str]] = collections.defaultdict(set)
    for label, subject in zip(labels, subjects, strict=True):
        if subject.moiety_uuid is not None:
            for _, key in label.sections:
                own[key].add(subject.moiety_uuid)
    return {key: frozenset(moieties) for key, moieties in own.items()}


def own_classes_by_wording(
    own: Mapping[str, frozenset[str]], membership: Mapping[str, Collection[str]],
) -> dict[str, frozenset[str]]:
    """text_key -> every class with a direct `class_membership` row for one of
    the wording's own drugs (#304; parents through `class_parent` are not added).

    `membership` is `moiety_uuid -> class_uuids` from `class_membership`, any
    relationship and run, as db/066's `subject_in_class` reads it. On an NSAID
    label "NSAIDs" names the label's own drug, not a partner. Pure; a wording
    whose drugs are in no class gets no entry.
    """
    out = {key: frozenset().union(*(membership.get(m, ()) for m in moieties))
           for key, moieties in own.items()}
    return {key: classes for key, classes in out.items() if classes}


#: First words that name a counter-ion or a chemical prefix, not a base drug. In
#: the #304 registry "sodium" alone heads 227 moieties, "potassium" 75.
_NOT_A_STEM = frozenset({
    "sodium", "disodium", "potassium", "dipotassium", "calcium", "magnesium", "zinc",
    "ferric", "ferrous", "aluminum", "aluminium", "ammonium", "methyl", "ethyl"})


def with_salt_siblings(
    own: Mapping[str, frozenset[str]], display: Mapping[str, str],
) -> dict[str, frozenset[str]]:
    """`own`, each set widened by the moieties sharing a subject's FIRST WORD.

    A diclofenac label names "diclofenac sodium"; gemcitabine hydrochloride's
    table names "gemcitabine" (#304: 3 of 7 wrong attachments were the subject
    under another name). `display` is `moiety_uuid -> display_name`. Pure. A
    counter-ion or chemical-prefix first word ("potassium chloride", "sodium
    bicarbonate", "methyl ...") names no base drug, so it is never a stem.

    shortcut: the first word stands in for #67's salt<->base link. It also joins
    "insulin glargine" to "insulin lispro"; widening only drops a CANDIDATE, but
    the next drug or class after the cue or in the heading may then be read
    instead. Replace with that link when #67 lands.
    """
    def stem(uuid):
        name = display.get(uuid, "")
        word = name.split()[0].lower() if name.strip() else None
        return None if word in _NOT_A_STEM else word

    by_stem: dict[str, set[str]] = collections.defaultdict(set)
    for uuid in display:
        if (s := stem(uuid)) is not None:
            by_stem[s].add(uuid)
    return {key: moieties.union(*(by_stem.get(stem(u), ()) for u in moieties))
            for key, moieties in own.items()}


def occurrence_rows(
    wordings: Mapping[str, str], *, directions: Mapping[str, str], vocab, class_vocab,
    own: Mapping[str, frozenset[str]],
    own_classes: Mapping[str, frozenset[str]] | None = None,
    preferred_classes: frozenset[str] = frozenset(),
    analytes: Mapping[str, str] | None = None,
    progress: Callable[[int, int], None] | None = None,
) -> tuple[list[ev.OccurrenceRow], dict[str, int], dict[str, int]]:
    """Read every wording once, in key order (so two runs write identically).

    Returns the rows and, beside them, `decline reason -> count` for the
    `not_read` readings (#307) and `own class name -> count` for the readings
    that skipped the label's own class (#304): neither has a column, so a run
    reports them. `own` and `own_classes` are `text_key -> ` the label's own
    drugs and the classes holding them (`own_classes_by_wording`): never a
    co-medication, but for "other <own class>" (`spl_lab_comed._first_named`).
    `preferred_classes` and `analytes` are the same for every wording and go to
    `read_wording` as they are (#356, #355).
    """
    own_classes = own_classes or {}
    rows: list[ev.OccurrenceRow] = []
    declined: collections.Counter[str] = collections.Counter()
    skipped: collections.Counter[str] = collections.Counter()
    keys = sorted(wordings)
    for done, key in enumerate(keys, 1):
        for r in spl_lab_read.read_wording(
                wordings[key], directions=directions, vocab=vocab,
                class_vocab=class_vocab, own_moieties=own.get(key, frozenset()),
                own_classes=own_classes.get(key, frozenset()),
                preferred_classes=preferred_classes, analytes=analytes):
            if r.not_read_reason is not None:
                declined[r.not_read_reason] += 1
            if r.own_class_skipped is not None:
                skipped[r.own_class_skipped] += 1
            rows.append(ev.OccurrenceRow(
                text_key=key, char_start=r.char_start, char_end=r.char_end,
                term_id=r.term_id, direction_read=r.direction_read,
                role_read=r.role_read, role_rule=r.role_rule,
                co_medication_moiety_uuid=r.co_medication_moiety_uuid,
                co_medication_class_uuid=r.co_medication_class_uuid,
                scope=r.scope, scope_start=r.scope_start, scope_end=r.scope_end))
        if progress is not None and done % 50_000 == 0:
            progress(done, len(keys))
    return rows, dict(declined), dict(skipped)


def ingest_spl_lab(
    conn: psycopg.Connection, *,
    openfda_dir: str | pathlib.Path,
    dailymed_parts: Sequence[str | pathlib.Path],
    release: str,
    unii_names: str | pathlib.Path | None = None,
    progress: Callable[[str], None] | None = None,
) -> LabSummary:
    """Read both corpora and rebuild the SPL_LAB projection. Two transactions, as
    every orchestrator: `open_run` commits the run record first."""
    clock = provenance.start_clock()  # FIRST (provenance.start_clock, #159)
    if conn.autocommit:
        raise ValueError(
            "spl_lab: this ingest owns its transactions; under autocommit the "
            "per-source clear and the rows replacing it would not commit together.")

    def say(message: str) -> None:
        if progress is not None:
            progress(message)

    openfda_dir = pathlib.Path(openfda_dir)
    partitions = sorted(openfda_dir.glob("drug-label-*.json.zip"))
    if not partitions:
        raise ValueError(f"spl_lab: no openFDA partitions (drug-label-*.json.zip) "
                         f"under {openfda_dir}; refusing to clear the projection.")
    parts = [pathlib.Path(part) for part in dailymed_parts]

    # ---- 1. openFDA ----------------------------------------------------------
    say(f"reading {len(partitions)} openFDA partition(s)")
    corpus = spl_lab.read_corpus(partitions)
    spl_lab.check_something_was_read(corpus)
    label_sections = sum(len(label.sections) for label in corpus.labels)
    say(f"  {len(corpus.labels):,} labels of {corpus.records:,} records "
        f"(skipped {dict(corpus.skipped)}), {len(corpus.wordings):,} wordings")

    # ---- 2. registry, classes, term directions (then close the snapshot) ------
    registry = registry_read.load_registry(conn)
    known_uniis = registry.by_unii
    if not registry.by_name or not known_uniis:
        raise ValueError(
            "spl_lab: the registry is empty; every subject resolves through UNII "
            "and every co-medication through display_name -- run `ingest unii` "
            "and `ingest chebi` first.")
    official = (spl_class_evidence.read_official_name_rows(unii_names, known_uniis)
                if unii_names else None)
    adopted, adoption = spl_official_names.for_run(registry, official)
    vocab = spl_run.build_vocabulary(adopted)
    class_vocab, class_keys = spl_class_evidence.class_vocabulary_for_run(
        conn, registry.by_name, None if official is None else {n for n, _ in official})
    directions = dict(conn.execute(
        "SELECT term_id, direction FROM drugref.lab_effect_term").fetchall())
    # #355: each term's analyte by name, so "Potassium:" over a hyperkalemia
    # sentence is read as the lab heading it is, not as the drug potassium.
    analytes = dict(conn.execute(
        "SELECT t.term_id, lower(a.display_name) FROM drugref.lab_effect_term t "
        "JOIN drugref.lab_analyte a USING (analyte_code)").fetchall())
    # #356: the class read where a phrase folds onto several ("ACE inhibitors").
    preferred, not_found = spl_lab_comed.preferred_classes(conn.execute(
        "SELECT class_uuid, source, class_name FROM drugref.substance_class"))
    membership: dict[str, set[str]] = collections.defaultdict(set)
    for moiety, klass in conn.execute(
            "SELECT DISTINCT moiety_uuid, class_uuid FROM drugref.class_membership"):
        membership[str(moiety)].add(str(klass))
    say(f"  registry: {len(registry.by_name):,} names, {len(known_uniis):,} UNIIs; "
        f"{adoption}")
    say(f"  classes: {class_keys}")   # its WARNINGs (unmatched aliases, #304)
    if not_found:   # keyed by name: a rename upstream must not pass silently
        say(f"  WARNING: {len(not_found)} preferred class(es) not in "
            f"substance_class, their phrases stay ambiguous: {not_found}")
    conn.rollback()

    # ---- 3. DailyMed ---------------------------------------------------------
    targets = spl_subject.dailymed_targets(
        ({"set_id": label.set_id, "uniis": label.uniis} for label in corpus.labels),
        known_uniis=known_uniis)
    say(f"scanning {len(parts)} DailyMed part(s) for {len(targets):,} labels")
    scan = spl_release.scan_release(
        [str(part) for part in parts], targets,
        progress=(lambda part: say(f"  {part}")) if progress else None)
    spl_checks.check_scan_dropped_nothing(scan)

    # ---- 4. subjects and readings (pure, before the run exists) ---------------
    subjects = subject_rows(corpus.labels, scan.found, known_uniis)
    by_resolution = collections.Counter(s.resolution for s in subjects)
    if not any(s.moiety_uuid for s in subjects):
        raise ValueError(
            f"spl_lab: no label resolved to a drug ({dict(by_resolution)}); "
            "refusing to publish a projection that states nothing.")
    say(f"  subjects: {dict(by_resolution)}")
    say(f"reading {len(corpus.wordings):,} wordings")
    own = with_salt_siblings(own_moieties_by_wording(corpus.labels, subjects),
                             {uuid: name for name, uuid in registry.by_name.items()})
    occurrences, declined, own_skips = occurrence_rows(
        corpus.wordings, directions=directions, vocab=vocab,
        class_vocab=class_vocab, own=own,
        own_classes=own_classes_by_wording(own, membership),
        preferred_classes=preferred, analytes=analytes,
        progress=((lambda done, total: say(f"  {done:,}/{total:,}"))
                  if progress else None))
    quotes = spl_lab_quote.quote_rows(
        corpus.wordings, occurrences,
        unquotable=spl_lab_quote.unquotable_wordings(corpus.labels))
    digest = archived_checksum(
        *spl_run.checksummed_inputs(partitions, parts, unii_names))

    # ---- 5. write ------------------------------------------------------------
    try:
        run_id = provenance.open_run(
            conn, source=spl_lab.SOURCE, upstream_release=release,
            source_checksum=digest, writer=spl_lab.WRITER, clock=clock)
        ev.clear_source_spl_lab(conn, spl_lab.SOURCE)
        built = {}

        def put(row_type, rows, table):
            built[table] = ev.write(conn, row_type, rows, ingest_run_id=run_id,
                                    source=spl_lab.SOURCE)
            ev.analyze_table(conn, table)   # BEFORE anything referencing it (#160)

        put(ev.WordingRow, (ev.WordingRow(text_key=k, char_count=len(t))
                            for k, t in sorted(corpus.wordings.items())),
            "spl_lab_wording")
        put(ev.LabelRow, (ev.LabelRow(set_id=label.set_id, version=label.version,
                                      effective_time=label.effective_time)
                          for label in corpus.labels), "spl_lab_label")
        put(ev.SubjectRow, subjects, "spl_lab_label_subject")
        put(ev.SectionRow, (ev.SectionRow(set_id=label.set_id, version=label.version,
                                          section=section, text_key=key)
                            for label in corpus.labels
                            for section, key in label.sections),
            "spl_lab_label_section")
        put(ev.OccurrenceRow, occurrences, "spl_lab_effect_occurrence")
        # AFTER the label sections: db/094's deferred trigger reads them at COMMIT
        # to refuse a quote on a drug_interactions wording.
        put(spl_evidence.QuoteRow, quotes, "spl_lab_wording_quote")

        # RECONCILE what landed against what was built, inside the transaction.
        stored = ev.stored_counts(conn, run_id)
        if stored != built:
            raise RuntimeError(f"spl_lab: stored {stored} != built {built}")

        summary = LabSummary(
            records_read=corpus.records, labels=len(corpus.labels),
            skipped=dict(corpus.skipped), wordings=len(corpus.wordings),
            label_sections=label_sections, dailymed_targets=len(targets),
            dailymed_found=len(scan.found), labels_by_resolution=dict(by_resolution),
            occurrences=len(occurrences),
            readings_by_role=dict(
                collections.Counter(o.role_read for o in occurrences)),
            not_read_by_reason=declined,
            own_class_skips=own_skips,
            quotes=len(quotes),
            quoted_chars=sum(q.char_end - q.char_start for q in quotes))
        # This run feeds gap kind 21 (unconfirmed_label_lab_effect).
        questions.register_from_gaps(conn, run_id)
        provenance.finish_run(conn, run_id)
        conn.commit()
    except Exception:
        conn.rollback()
        log.exception("SPL_LAB ingest failed for release %s; rolled back", release)
        raise

    log.info("spl_lab: %s", summary)
    return summary
