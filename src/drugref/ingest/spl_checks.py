# src/drugref/ingest/spl_checks.py
"""The summary type and the four guards that stand between an SPL ingest and a
silently empty projection.

SPLIT OUT OF `spl_run.py` under CLAUDE.md rule 4: that module had crossed the
~500-line guideline, and this is the half with one job -- deciding whether what
the ingest produced may be reported as success.

**WHY THE GUARDS ARE A MODULE AND NOT A HANDFUL OF `if`s AT THE END OF THE RUN.**
db/050's finding was that every guard in a slice passed VACUOUSLY. Every
reconciliation an orchestrator can do in Python proves it is self-consistent and
none proves it published anything: the all-zeros run satisfies all of them --
`stored (0) == written (0)`, buckets summing to zero -- while the per-source
clear has already deleted the previous release's rows. So the checks that matter
are the ones comparing two quantities derived by DIFFERENT routes, and putting
them where they can be read together, and tested without an ingest, is how they
stay that way.
"""
from __future__ import annotations

import dataclasses
from collections.abc import Mapping
from types import MappingProxyType

import psycopg

from drugref.ingest import spl_release, spl_subject
from drugref.ingest.counts import refuse_negative_counts

#: THE MEASURED PAIR FLOOR, on the 2026-08-22 openFDA and 2026-08-21 DailyMed
#: releases. **A FLOOR, NOT A TARGET, and the check asserts `>=`.**
#:
#: An ingest reproducing MORE is not failing, and the run prints the actual
#: figure so a rise is VISIBLE rather than absorbed. (The design round's lower
#: probe figure scanned only orphan-wording labels; that is history now -- see
#: RESTATED below.)
#:
#: RESTATED by #213 (2026-11-10) from the design round's 29,258 / 25,960 to what
#: the shipped ingest measures once UNII official names are moiety keys
#: (`spl_official_names`): 30,624 / 27,194, up from SPL run 17's 29,952 / 26,598
#: on the same corpus. The floor is now the shipped ingest's own exact output,
#: so it has NO headroom: a run that silently loses those names refuses, and so
#: does any other drop on this corpus (re-measure, never lower it to pass).
MEASURED_PAIR_FLOOR = 30_624
MEASURED_NOVEL_FLOOR = 27_194
#: Class (span, class) rows on the 2026-08-22 corpus. A floor like the two above:
#: an empty class pass is self-consistent, and `register_from_gaps` would close
#: every SPLCLASS: question. RESTATED by #214 (2026-11-15) from SPL run 17's
#: 304,682 to the shipped ingest's own output once the MED-RT PE axis, Electrolyte
#: [EPC], Ophthalmic Solutions and 'non-' spans are dropped (predicted 5,309 fewer
#: rows, measured 5,308). No headroom, as above: re-measure, never lower to pass.
#: RESTATED by #304 (2026-12-08) to 430,491, SPL run 22's output once
#: `spl_class_vocab.CLASS_ALIASES` match ("NSAIDs", "ACE inhibitors", ...; the
#: scratch harness predicted the same figure). The code just before it wrote
#: 299,197, which the old floor would have refused: the 177 "non-" spans with a
#: typeset dash that the PR #247 review dropped after run 19 set 299,374.
MEASURED_CLASS_FLOOR = 430_491

#: The summary fields that are measured only when a UNII_Names file was given
#: (#213's adoption and R19/P1): all None or none None, as db/072's
#: `spl_run_census_official_names_together` CHECK has it.
OFFICIAL_NAME_COUNTS = (
    "official_names_adopted", "official_names_already_named",
    "official_names_shadowed", "official_names_ambiguous", "official_names_excluded",
    "official_names_unfoldable", "official_name_exclusions_unused",
    "class_keys_shadowed_by_official_names")


@dataclasses.dataclass(frozen=True, kw_only=True)
class SplSummary:
    """What one ingest did, in buckets that RECONCILE.

    BE CLEAR ABOUT WHAT EACH CHECK CAN AND CANNOT CATCH -- `drugcentral_run`'s
    `DrugCentralSummary` states the same distinction for its own, and this round
    exists partly because a previous one published three figures that only ever
    agreed with themselves.

    Satisfied BY CONSTRUCTION at the one call site, so they are a contract for a
    future caller rather than a guard that can fire today: the route buckets sum
    to `labels`, because every label is assigned exactly one route by a total
    function.

    The checks that CAN fail are the ones comparing two quantities computed by
    DIFFERENT routes -- `wordings_with_a_moiety <= wordings`, `quoted_chars`
    against the budget, and above all the read-backs in `ingest_spl`, which
    compare what Python thinks it wrote against what the database actually holds.
    """

    records_read: int
    labels: int
    wordings: int
    #: ⇒ ISSUE #163: the openFDA records carrying no section, split into a
    #: missing field and a present-but-blank one (`spl.field_state`). Neither
    #: refuses; the ratio moving between releases is the signal.
    records_field_absent: int
    records_field_blank: int
    #: Labels keyed on openFDA's per-document `id` for want of a `set_id`.
    labels_keyed_on_document_id: int
    labels_by_route: Mapping[str, int]
    dailymed_targets: int
    dailymed_documents_read: int
    dailymed_found: int
    #: ⇒ THE READER'S REPORTED SKIPS, ON THE RETURNED VALUE RATHER THAN ONLY IN
    #: SCROLLBACK. `describe_reported_skips` prints these through `say()`, which
    #: is a no-op whenever `progress` is None -- the default, and what every
    #: library caller and every test uses. A counter that survives only in the
    #: terminal of an interactive run is the "counted and reported, reported
    #: nowhere" defect one level up, so they are carried here too.
    dailymed_reported_skips: str
    occurrences: int
    wordings_with_a_moiety: int
    quotes: int
    quoted_chars: int
    quotable_chars: int
    self_pairs: int
    pairs: int
    novel_pairs: int
    #: The class pass (spl_class_evidence), beside the moiety pass. Machine-read
    #: (span, class) ROWS -- a span folding onto two classes is two rows, so this is
    #: not a mention count; none of it feeds the pair figures above.
    class_occurrences: int
    wordings_with_a_class: int
    #: Moiety occurrences lying WHOLLY inside a class span of the same wording.
    #: Partial overlaps (which longest-match-wins would also have consumed in a
    #: combined vocabulary) are excluded, so this is not directly comparable with
    #: the design round's 11,169 consumed moiety spans.
    moiety_spans_inside_class_spans: int
    #: ⇒ NO DEFAULTS BELOW (db/072 stores each one): a caller that forgot one
    #: would otherwise store 0 or None for a count the run DID measure.
    #: Class (span, class) rows dropped because the span held a sentence boundary
    #: -- the design 7 "sentence-splitter failure" signal (R17) -- and class match
    #: keys dropped because they equal a moiety display name (R16).
    class_spans_dropped_at_a_boundary: int
    class_keys_shadowed_by_moieties: int
    #: R19: class keys equal to a UNII official name (a drug, P1; None when no
    #: UNII_Names file was given, so P1 never ran), and class (span, class) rows
    #: whose word qualifies a non-drug head ('anticoagulant effect', P2).
    class_keys_shadowed_by_official_names: int | None
    class_spans_dropped_on_a_non_drug_head: int
    #: #214: class (span, class) rows after 'non-' (the complement group).
    class_spans_dropped_after_non: int
    #: #248: named class exclusions matching no class row (a renamed class).
    class_exclusions_unused: int
    #: #229: what became of the UNII official names the drug pass may adopt as
    #: moiety keys (#213; `spl_official_names.OfficialNameCounts`). None, not 0,
    #: when no UNII_Names file was given: nothing was checked, so nothing measured.
    official_names_adopted: int | None
    official_names_already_named: int | None
    official_names_shadowed: int | None
    official_names_ambiguous: int | None
    official_names_excluded: int | None
    official_names_unfoldable: int | None
    official_name_exclusions_unused: int | None

    def __post_init__(self) -> None:
        # `frozen=True` freezes the REFERENCE, not a caller's dict: copy into a
        # read-only view so no later `dict.update` can undo the checks below (#165).
        object.__setattr__(self, "labels_by_route",
                           MappingProxyType(dict(self.labels_by_route)))
        # Before any sum: a -1 and a +1 would otherwise cancel (#187).
        refuse_negative_counts(self)
        # Here, not only at the census INSERT that comes after the whole scan.
        unmeasured = [f for f in OFFICIAL_NAME_COUNTS if getattr(self, f) is None]
        if unmeasured and len(unmeasured) != len(OFFICIAL_NAME_COUNTS):
            raise ValueError(
                f"the official-name counts are half measured ({unmeasured} are "
                "None): a UNII_Names file was given or it was not, so all of "
                f"{OFFICIAL_NAME_COUNTS} are None or none is (db/072)")
        if self.labels_keyed_on_document_id > self.labels:
            raise ValueError(
                f"labels_keyed_on_document_id = {self.labels_keyed_on_document_id} "
                f"but only {self.labels} labels: it counts a SUBSET of them")
        accounted = self.labels + self.records_field_absent + self.records_field_blank
        if accounted != self.records_read:
            raise ValueError(
                f"{self.labels} labels + {self.records_field_absent} absent + "
                f"{self.records_field_blank} blank != {self.records_read} records "
                "read -- every record either carries the section or is counted "
                "as not")
        tallied = sum(self.labels_by_route.values())
        if tallied != self.labels:
            raise ValueError(
                f"the route buckets sum to {tallied}, but {self.labels} labels "
                "were read -- every label takes exactly one route")
        for route in self.labels_by_route:
            if route not in spl_subject.SUBJECT_ROUTES:
                raise ValueError(
                    f"route {route!r} is not in the vocabulary db/051's CHECK "
                    f"admits: {spl_subject.SUBJECT_ROUTES}")
        if self.wordings_with_a_moiety > self.wordings:
            raise ValueError(
                f"{self.wordings_with_a_moiety} wordings name a moiety but only "
                f"{self.wordings} were read")
        if self.dailymed_found > self.dailymed_targets:
            raise ValueError(
                f"the scan found {self.dailymed_found} of "
                f"{self.dailymed_targets} targeted labels: it cannot find more "
                "than it looked for, so the two describe different populations")
        if self.wordings_with_a_class > self.wordings:
            raise ValueError(
                f"{self.wordings_with_a_class} wordings name a class but only "
                f"{self.wordings} were read")
        if self.wordings_with_a_class > self.class_occurrences:
            raise ValueError(
                f"{self.wordings_with_a_class} wordings name a class but only "
                f"{self.class_occurrences} class occurrences exist")
        if self.moiety_spans_inside_class_spans > self.occurrences:
            raise ValueError(
                f"{self.moiety_spans_inside_class_spans} moiety spans inside a "
                f"class span, of only {self.occurrences} moiety occurrences")
        # NOT tautological, and it is the licensing determination in one line:
        # `quoted_chars` is summed over the windows actually written, and
        # `quotable_chars` over each wording's independently-computed budget.
        if self.quoted_chars > self.quotable_chars:
            raise ValueError(
                f"{self.quoted_chars} characters quoted against a budget of "
                f"{self.quotable_chars} -- issue 154's determination is a "
                "bounded window, and this ingest exceeded it")

    @property
    def resolved_labels(self) -> int:
        return sum(self.labels_by_route.get(route, 0)
                   for route in spl_subject.RESOLVING_ROUTES)

    @property
    def quoted_share(self) -> float:
        """Stored characters as a share of what the budget would have allowed."""
        return self.quoted_chars / self.quotable_chars if self.quotable_chars else 0.0

    def __str__(self) -> str:
        routes = ", ".join(
            f"{route} {self.labels_by_route.get(route, 0):,}"
            for route in spl_subject.SUBJECT_ROUTES)
        return (
            f"{self.labels:,} labels of {self.records_read:,} records carrying "
            f"{self.wordings:,} wordings ({self.records_field_absent:,} records "
            f"without the field, {self.records_field_blank:,} with it blank, "
            f"{self.labels_keyed_on_document_id:,} labels keyed on a document "
            f"id) -> {self.pairs:,} pairs "
            f"({self.novel_pairs:,} novel); subjects: {routes}; "
            f"{self.occurrences:,} occurrences over "
            f"{self.wordings_with_a_moiety:,} wordings; {self.class_occurrences:,} "
            f"class (span, class) rows over {self.wordings_with_a_class:,} wordings "
            f"({self.moiety_spans_inside_class_spans:,} moiety occurrences lie "
            f"inside a class span; {self.class_spans_dropped_at_a_boundary:,} class "
            f"rows dropped at a sentence boundary, "
            f"{self.class_spans_dropped_on_a_non_drug_head:,} class rows dropped "
            f"on a non-drug head word, {self.class_spans_dropped_after_non:,} "
            f"after 'non-', {self.class_keys_shadowed_by_moieties:,} "
            f"class keys dropped as moiety names, "
            + ("class keys not checked against UNII official names"
               if self.class_keys_shadowed_by_official_names is None else
               f"{self.class_keys_shadowed_by_official_names:,} class keys "
               "dropped as UNII official names")
            + f"); {self.quotes:,} quoted "
            f"windows using {self.quoted_chars:,} of {self.quotable_chars:,} "
            f"budgeted characters ({self.quoted_share:.1%}); "
            f"{self.self_pairs:,} self-pair evidence rows excluded"
            + ("; no UNII official names checked" if self.official_names_adopted
               is None else
               f"; {self.official_names_adopted:,} UNII official names adopted "
               f"as moiety keys ({self.official_names_shadowed:,} shadowed, "
               f"{self.official_names_ambiguous:,} ambiguous, "
               f"{self.official_names_excluded:,} excluded)")
            # Only when there IS something to say: a clause printed on every run
            # reading "none" is one nobody reads.
            + (f"; DailyMed {self.dailymed_reported_skips}"
               if self.dailymed_reported_skips else ""))


def check_scan_dropped_nothing(scan: spl_release.ScanResult) -> None:
    """Refuse a scan that lost documents for a READING reason.

    A document dropped here is republished by `spl_label_subject` as
    `absent_from_dailymed` -- a fact about this code sold as a fact about the
    release, and the design spec turns that route's population into a
    commitment. Measured on the 2026-08-21 Human Rx release: the three counters
    that existed at that run are ZERO, which is what lets *"the limit is the
    release, not the reading"* be a measurement rather than an inference.

    ⇒ AND SO ARE ALL THE OTHERS, NOW MEASURED. Two counters were added after that
    run -- the skips they count were upstream of every counter, so the old
    sentence was true of the documents that REACHED the counters rather than of
    the release -- and they shipped UNMEASURED, refusing over a condition nobody
    had looked for. `tools/spl_skip_census.py` has since read all 54,813
    documents of that release -- the record is
    `docs/superpowers/specs/2026-08-31-drugref-spl-reader-skip-census.md` --
    giving `no_xml_member` 0, `several_xml_members` 0 and
    `not_a_member_zip` 0.

    ⇒ ISSUE #162 CASE 3 IS SPLIT, NOT EXEMPTED, and the distinction is the whole
    fix. An unknown classCode CARRYING A UNII is a drop and refuses this run: it
    is the only shape that could have cost a label its subject, and a future
    ACTIVE code looks exactly like it. The same code carrying no UNII is reported
    only -- because the release carries `COLR` ten times, and refusing over that
    would have aborted the ingest on the corpus this slice was built on. Cases 1
    and 2 measured zero and are drops. See `ScanResult` for each verdict.

    Raised BEFORE the run is opened, so a release this reader cannot handle
    leaves the previous projection standing.
    """
    if scan.total_dropped:
        raise ValueError(
            f"SPL: the DailyMed scan dropped {scan.total_dropped} document(s) "
            f"for a reading reason ({scan.dropped_no_set_id_bytes} with no "
            f"setId in the bytes, {scan.dropped_unreadable} unreadable, "
            f"{scan.dropped_prefilter_disagreed} where the byte pre-filter "
            f"named a different setId than the document, "
            f"{scan.dropped_no_xml_member} member zip(s) with no XML, "
            f"{scan.dropped_several_xml_members} with several, "
            f"{scan.dropped_unreadable_member_zip} that could not be read at "
            f"all, "
            f"{scan.dropped_untrustworthy_prefilter} judged 'not a target' by a "
            f"setId that may not be their own, "
            f"{scan.dropped_junk_version} with an unreadable versionNumber, "
            f"{scan.dropped_unknown_class_code_unii} carrying a UNII under an "
            f"unrecognised HL7 classCode "
            # NAMED, not merely counted: this message ends "fix the reader", and
            # a count of unrecognised codes hands over nothing to fix it with.
            f"[{spl_release.name_the_codes(scan.unknown_class_codes)}]). "
            "They would be "
            "republished as 'absent from DailyMed', which is a fact about this "
            "reader rather than about the release. Fix the reader before "
            "quoting any recovery figure.")


def reconcile(conn: psycopg.Connection, run_id: int, *, wordings: int,
               labels: int, subjects: int, occurrences: int,
               class_occurrences: int = 0) -> None:
    """Compare what Python wrote against what the database holds, and abort if not.

    Scoped `WHERE ingest_run = %s` rather than counting whole tables, so a
    concurrent run's rows could never mask or manufacture a discrepancy in this
    one.

    THE LAST CHECK IS THE ONE NO CONSTRAINT CAN EXPRESS: an occurrence's offsets
    live in one table and the wording's length in another, and a row-local CHECK
    cannot see across them. A span reaching past the end of its wording is a
    stored fact nobody can cut back out of the source -- the same defect the
    quote trigger refuses for windows, at the grain a trigger over 1.3 million
    rows would be too expensive to police.
    """
    expected = {"spl_wording": wordings, "spl_label": labels,
                "spl_label_subject": subjects,
                "spl_entity_occurrence": occurrences,
                "spl_class_occurrence": class_occurrences}
    for table, written in expected.items():
        (stored,) = conn.execute(
            f"SELECT count(*) FROM drugref.{table} WHERE ingest_run = %s",
            (run_id,)).fetchone()
        if stored != written:
            raise ValueError(
                f"spl: {stored:,} row(s) stored in {table} for run {run_id}, "
                f"but {written:,} were written -- the projection does not hold "
                "what the summary would report")

    (past_end,) = conn.execute(
        "SELECT count(*) FROM drugref.spl_entity_occurrence o "
        "  JOIN drugref.spl_wording w "
        "    ON w.ingest_run = o.ingest_run AND w.source = o.source "
        "   AND w.text_key = o.text_key "
        " WHERE o.ingest_run = %s AND o.char_end > w.char_length",
        (run_id,)).fetchone()
    if past_end:
        raise ValueError(
            f"spl: {past_end:,} occurrence(s) end past their wording's length. "
            "The offsets and the stored char_length describe different strings "
            "-- the usual cause is matching the RAW section text while measuring "
            "the NORMALISED one.")


def read_pairs(conn: psycopg.Connection, run_id: int) -> tuple[int, int, int]:
    """`(pairs, novel_pairs, self_pairs)`, all read from the database.

    `novel` is measured against BOTH held pair relations -- `exact_ddi_pair`
    (MED-RT's moiety arm plus DrugCentral) and `ddi_candidate_pair` (the expanded
    class rules) -- which is the same pair of populations the mining measurement
    computed its 88.7% against. Quoting a novelty rate against one of them would
    be a different number wearing the same name. A reviewer's own confirmed pairs
    (source DRUGREF, #204) are left out: counted as held, each ruling would lower
    the figure the next ingest's floor is checked against.

    `self_pairs` counts what the view excludes: a label naming its own drug is a
    CORRECT reading of the source rather than a malformed row, so it is dropped
    in the read path and counted here -- db/049's rule, so the number cannot
    become nonzero unnoticed. It is an EVIDENCE-grain count, not a pair-grain
    one: the join yields a row per (subject row x occurrence row), so two
    subjects naming one drug across three wordings is six, not one. Named in the
    summary as "self-pair evidence rows excluded" for that reason.

    ⇒ `pairs` AND `novel` ARE DELIBERATELY UNSCOPED, AND THE PRECONDITION IS
    CHECKED RATHER THAN ASSUMED. `reconcile` above scopes every count and
    explains at length why, so the asymmetry needs its own reason: `spl_ddi_pair`
    GROUPs without `ingest_run`, so a scoped variant would have to re-derive the
    pair grain from `spl_ddi_evidence` -- a SECOND HOME for the definition of a
    pair, in the one place whose number the floors assert. Counting the published
    view is the point. What makes that safe is that `clear_source_spl` has
    emptied this source inside the same transaction, so every SPL row visible
    here is this run's -- and that is now verified instead of relied upon.
    """
    (foreign_labels,) = conn.execute(
        "SELECT count(*) FROM drugref.spl_label WHERE ingest_run <> %s",
        (run_id,)).fetchone()
    if foreign_labels:
        raise ValueError(
            f"spl: {foreign_labels:,} SPL label row(s) belong to a run other "
            f"than {run_id}. The pair counts below read the published view, "
            "which is not scoped to a run, and that is only correct because "
            "clear_source_spl emptied this source in this transaction. Another "
            "run's rows would silently inflate the pair and novelty figures the "
            "floors assert.")

    (pairs,) = conn.execute(
        "SELECT count(*) FROM drugref.spl_ddi_pair").fetchone()
    (novel,) = conn.execute(
        "SELECT count(*) FROM ("
        "  SELECT moiety_lo, moiety_hi FROM drugref.spl_ddi_pair "
        "  EXCEPT SELECT moiety_lo, moiety_hi FROM drugref.exact_ddi_pair "
        "          WHERE candidate_source <> 'DRUGREF' "
        "  EXCEPT SELECT least(subject_moiety, partner_moiety), "
        "                greatest(subject_moiety, partner_moiety) "
        "           FROM drugref.ddi_candidate_pair) novel").fetchone()
    (self_pairs,) = conn.execute(
        "SELECT count(*) FROM drugref.spl_label_subject s "
        "  JOIN drugref.spl_label l "
        "    ON l.ingest_run = s.ingest_run AND l.source = s.source "
        "   AND l.set_id = s.set_id AND l.version = s.version "
        "  JOIN drugref.spl_entity_occurrence o "
        "    ON o.ingest_run = l.ingest_run AND o.source = l.source "
        "   AND o.text_key = l.text_key "
        " WHERE s.ingest_run = %s AND s.moiety_uuid = o.moiety_uuid",
        (run_id,)).fetchone()
    return int(pairs), int(novel), int(self_pairs)


def check_floors(summary: SplSummary, *, pair_floor: int | None,
                  novel_floor: int | None, class_floor: int | None = None) -> None:
    """Refuse a run that published nothing, or less than the measured floor.

    db/050's pattern. **Every reconciliation above proves self-consistency and
    none proves the ingest published anything**: the all-zeros run satisfies all
    of them -- `stored (0) == written (0)` four times over -- while
    `clear_source_spl` has already deleted the previous release's rows.

    The five structural floors below are unconditional because none of them can
    legitimately be zero on any corpus that carried a section at all. The two
    MEASURED floors (pairs, novel pairs, class rows) are optional and assert
    `>=`, because the figures are floors
    rather than targets and a partial corpus has to be able to say so.
    """
    for label, value in (("labels", summary.labels),
                         ("wordings", summary.wordings),
                         ("resolved subjects", summary.resolved_labels),
                         ("entity occurrences", summary.occurrences),
                         ("candidate pairs", summary.pairs)):
        if value == 0:
            raise ValueError(
                f"spl: this ingest published 0 {label}. Every reconciliation "
                "passed, because an all-zeros run is perfectly self-consistent "
                "-- and the previous projection has already been cleared. "
                "Refusing to report success over an empty read.")
    if pair_floor is not None and summary.pairs < pair_floor:
        raise ValueError(
            f"spl: {summary.pairs:,} candidate pairs, below the measured floor "
            f"of {pair_floor:,}. The floor is a FLOOR -- more is fine, less "
            "means the matcher, the subject rule or the corpus changed.")
    if novel_floor is not None and summary.novel_pairs < novel_floor:
        raise ValueError(
            f"spl: {summary.novel_pairs:,} novel pairs, below the measured "
            f"floor of {novel_floor:,}.")
    # Class rows are NOT a structural floor: zero classes is legitimate on a
    # registry without MED-RT/MeSH. On the full corpus it is not.
    if class_floor is not None and summary.class_occurrences < class_floor:
        raise ValueError(
            f"spl: {summary.class_occurrences:,} class rows, below the measured "
            f"floor of {class_floor:,}. An empty class pass would close every "
            "SPLCLASS: question.")
