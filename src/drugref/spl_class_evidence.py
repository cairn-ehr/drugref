"""Class-mention evidence for SPL labels: the vocabulary, and one row per mention.

The class twin of the moiety pass. Pure except `load_class_entries` (one read-only
query) and `read_official_name_rows` (one file read); the writer lives in `spl_evidence`
and the orchestrator owns the transaction.

Everything produced here is MACHINE-READ and NOT CONFIRMED: the advice level is a
phrase reader's guess about one scope (a sentence, a heading block or a table
row), never an assertion (see db/066).

This is its own module, not part of `spl_evidence`, because that file is at its
size budget and this logic is not about writing rows.
"""
from __future__ import annotations

import csv
import pathlib
import re
from dataclasses import dataclass
from typing import Collection, Iterable, NamedTuple, Sequence

import psycopg

from drugref.ingest import spl_advice, spl_advice_scope, spl_match
from drugref.ingest.spl_class_vocab import (
    alias_entries, class_match_keys, is_matchable, unused_exclusions)


@dataclass(frozen=True, kw_only=True)
class ClassOccurrenceRow:
    """One `spl_class_occurrence` row, less the run and source the writer stamps.

    **FIELD ORDER IS db/066's COLUMN ORDER** after `(ingest_run, source)`: the
    writer derives its COPY column list from these field names, so a renamed or
    reordered field is a column mismatch, not a silent transposition.
    """

    text_key: str
    char_start: int
    char_end: int
    class_uuid: str
    match_ambiguous: bool
    match_form: str
    advice_level: str
    advice_mixed: bool
    advice_rule: str | None
    advice_scope: str
    scope_start: int
    scope_end: int


class EvidenceCounts(NamedTuple):
    """What `_write_evidence` wrote, by NAME (nine ints by position invite swaps)."""

    occurrences: int
    wordings_with_a_moiety: int
    quotes: int
    quoted_chars: int
    class_occurrences: int
    wordings_with_a_class: int
    moiety_spans_inside_class_spans: int
    #: Class matches dropped because the span held a sentence boundary (R17).
    #: No default (nor below): db/072 stores it, so a forgotten one must not be 0.
    class_spans_dropped_at_a_boundary: int
    #: Class matches dropped because the class word qualifies a non-drug head (R19/P2).
    class_spans_dropped_on_a_non_drug_head: int
    #: Class matches dropped because 'non-' precedes them (#214; db/077).
    class_spans_dropped_after_non: int

    def class_drop_fields(self) -> dict[str, int]:
        """The three drop counts as `SplSummary` keyword arguments (same names)."""
        return {"class_spans_dropped_at_a_boundary":
                self.class_spans_dropped_at_a_boundary,
                "class_spans_dropped_on_a_non_drug_head":
                self.class_spans_dropped_on_a_non_drug_head,
                "class_spans_dropped_after_non":
                self.class_spans_dropped_after_non}


def split_shadowed_keys(
    entries: Sequence[spl_match.Entry], moiety_names: Iterable[str],
) -> tuple[list[spl_match.Entry], list[str]]:
    """Drop class keys that fold equal to a registry moiety display name.

    'Calcium [EPC]' keyed as 'Calcium' marks every mention of the DRUG calcium,
    which the moiety pass already owns (R16). Returns `(kept, dropped key texts)`
    so the caller can report what it removed.
    """
    names = {spl_match.fold(n) for n in moiety_names}
    kept, dropped = [], []
    for entry in entries:
        if spl_match.fold(entry.key) in names:
            dropped.append(entry.key)
        else:
            kept.append(entry)
    return kept, dropped


#: The UNII_Names columns `official_name_rows` reads; a file without them (UNII_Records
#: sits right beside it) is refused rather than read as "no names".
_NAMES_COLUMNS = ("Name", "TYPE", "UNII")
#: UNII_Names' TYPE for an OFFICIAL name (USAN, INN, BAN ...). Only this type: the
#: common-name type 'cn' would also drop the real class word 'sulfonamide'.
OFFICIAL_NAME_TYPE = "of"


def official_name_rows(lines: Iterable[str],
                       held_uniis: Collection[str]) -> list[tuple[str, str]]:
    """(name, UNII) for the official names (TYPE 'of') of UNIIs the registry holds.

    Two readers: R19/P1 below wants the names alone (`spl_run` takes the set of
    the first column); the drug
    pass (`spl_official_names`, #213) wants each name's UNII, to adopt it as a
    match key for that UNII's moiety. Pure: `lines` is the file's text, header first.
    """
    # QUOTE_NONE, as ingest/unii.py: the file has no quoting convention, so a
    # leading '"' would otherwise swallow every following row into one field.
    reader = csv.DictReader(lines, delimiter="\t", quoting=csv.QUOTE_NONE)
    missing = [c for c in _NAMES_COLUMNS if c not in (reader.fieldnames or ())]
    if missing:
        raise ValueError(
            f"UNII names file lacks column(s) {missing} (has {reader.fieldnames}): "
            "is this UNII_Records rather than UNII_Names?")
    return [(row["Name"], row["UNII"]) for row in reader
            if row["TYPE"] == OFFICIAL_NAME_TYPE and row["UNII"] in held_uniis]


def read_official_name_rows(path: str | pathlib.Path,
                            held_uniis: Collection[str]) -> list[tuple[str, str]]:
    """`official_name_rows` over a UNII_Names_*.txt file (streamed, never held whole).

    Read ONCE per ingest and handed to both passes. Read strictly (as
    ingest/unii.py reads the same release): a decoding error raises rather than
    becoming names that silently match nothing. A file with the right columns
    that yields NO official name for a non-empty registry raises too, because
    R19/P1 and #213 would then be skipped with no warning at all.
    """
    with open(path, encoding="utf-8", newline="") as f:
        rows = official_name_rows(f, held_uniis)
    if held_uniis and not rows:
        raise ValueError(
            f"{path}: 0 official names (TYPE {OFFICIAL_NAME_TYPE!r}) for the "
            f"{len(held_uniis):,} UNIIs the registry holds -- has the release "
            "changed its TYPE codes or UNII format?")
    return rows


class ClassKeyCounts(NamedTuple):
    """What became of the derived class keys, by NAME, for the run's summary."""

    kept: int
    shadowed_by_moieties: list[str]
    shadowed_by_official_names: list[str]
    #: True when no UNII names file was given, so R19/P1 never ran: said out loud
    #: in `__str__` because the ingest's progress line is the only place it shows.
    official_names_skipped: bool = False
    #: Named class exclusions no class row carries (#248; `unused_exclusions`).
    exclusions_unused: tuple[str, ...] = ()
    #: `CLASS_ALIASES` whose spelled-out phrase matches no class (#304). Warned,
    #: not stored: a test registry holds few classes, a real one should hold all.
    aliases_unmatched: tuple[str, ...] = ()

    def summary_fields(self) -> dict[str, int | None]:
        """The three counts as `SplSummary` keyword arguments (same names).

        The official-name one is None when R19/P1 was skipped: "not measured",
        stored NULL by db/072 -- a 0 would read as "measured, nothing dropped".
        """
        return {"class_keys_shadowed_by_moieties": len(self.shadowed_by_moieties),
                "class_keys_shadowed_by_official_names":
                None if self.official_names_skipped
                else len(self.shadowed_by_official_names),
                "class_exclusions_unused": len(self.exclusions_unused)}

    def __str__(self) -> str:
        return (f"{self.kept:,} class match keys "
                f"({len(self.shadowed_by_moieties):,} dropped as moiety names: "
                f"{sorted(self.shadowed_by_moieties)[:12]}; "
                f"{len(self.shadowed_by_official_names):,} as UNII official names: "
                f"{sorted(self.shadowed_by_official_names)[:12]})"
                + (" -- WARNING: no UNII names file (--unii-names), so class keys "
                   "equal to a UNII official name were NOT dropped (R19/P1 skipped)"
                   if self.official_names_skipped else "")
                + (f" -- WARNING: class exclusion(s) matching no class -- renamed, "
                   f"mistyped, or its source (MED-RT/MeSH) not ingested (#248): "
                   f"{list(self.exclusions_unused)}"
                   if self.exclusions_unused else "")
                + (f" -- WARNING: class alias(es) whose spelled-out class matches no "
                   f"class -- renamed, or its source not ingested (#304): "
                   f"{list(self.aliases_unmatched)}"
                   if self.aliases_unmatched else ""))


def drop_shadowed_class_keys(
    entries: Sequence[spl_match.Entry], *, moiety_names: Iterable[str],
    official_names: Iterable[str],
) -> tuple[list[spl_match.Entry], ClassKeyCounts]:
    """R16(b) then R19/P1, per KEY: a plural that is not itself a name survives.

    The two are counted apart because they fail differently: a moiety-name key is a
    mention the moiety pass already owns; an official-name key is a drug name
    whether or not the moiety pass adopted it (#213 drops shadowed, ambiguous and
    excluded official names; R19/P1 still drops every one). Why: 'Acetaminophen
    [EPC]' keyed as 'Acetaminophen' marks every mention of the DRUG paracetamol,
    which R16(b)'s display-name check cannot see.
    """
    kept, by_moiety = split_shadowed_keys(entries, moiety_names)
    kept, by_official = split_shadowed_keys(kept, official_names)
    return kept, ClassKeyCounts(len(kept), by_moiety, by_official)


def class_vocabulary_for_run(
    conn: psycopg.Connection, moiety_names: Iterable[str],
    official: Iterable[str] | None,
) -> tuple[spl_match.Vocabulary, ClassKeyCounts]:
    """The class vocabulary an ingest run matches with, and what was dropped.

    One call, so `spl_run` (at its size budget) stays a thin hook. `official` is
    the run's official names (the name column of `read_official_name_rows`);
    None means no UNII names file, which skips P1 (the CLI requires the file;
    the count then says 0 and the returned counts carry `official_names_skipped`,
    whose `str` warns). The vocabulary also holds the `CLASS_ALIASES` keys (#304),
    counted in `kept`; an alias reaching no class is named in `aliases_unmatched`.
    """
    moiety_names, official_names = list(moiety_names), list(official or ())
    kept, counts = drop_shadowed_class_keys(
        load_class_entries(conn), moiety_names=moiety_names,
        official_names=official_names)
    # #304: the aliases ("NSAIDs") reach the classes their spelled-out phrase
    # matches among the KEPT keys, so a shadowed key is never reached this way;
    # and the alias keys themselves pass the same two drops ("NSAID" as a drug).
    aliases, unmatched = alias_entries(kept)
    aliases, alias_counts = drop_shadowed_class_keys(
        aliases, moiety_names=moiety_names, official_names=official_names)
    skipped = official is None
    unused = unused_exclusions(conn.execute(
        "SELECT source, concept_type, class_name FROM drugref.substance_class"))
    return class_vocabulary(kept + aliases), counts._replace(
        kept=counts.kept + alias_counts.kept,
        shadowed_by_moieties=(counts.shadowed_by_moieties
                              + alias_counts.shadowed_by_moieties),
        shadowed_by_official_names=(counts.shadowed_by_official_names
                                    + alias_counts.shadowed_by_official_names),
        official_names_skipped=skipped, exclusions_unused=unused,
        aliases_unmatched=unmatched)


def load_class_entries(conn: psycopg.Connection) -> list[spl_match.Entry]:
    """One class entry per derived match key, for every class labels may name.

    MED-RT's PK, APC and PE axes (bar `KEPT_PE_CLASSES`), allergy groups and
    the named `EXCLUDED_CLASSES` are skipped (`is_matchable`); FDA-CYP, also
    'PK', is kept.
    `display` is the stored `class_name`, so the vocabulary says what it matched.
    """
    entries = []
    for class_uuid, source, class_name, concept_type in conn.execute(
            "SELECT class_uuid, source, class_name, concept_type "
            "FROM drugref.substance_class ORDER BY class_uuid"):
        if not is_matchable(source, concept_type, class_name):
            continue
        for key, form in class_match_keys(class_name, source):
            entries.append(spl_match.Entry(
                kind=spl_match.KIND_CLASS, key=key, display=class_name,
                class_uuid=str(class_uuid), form=form))
    return entries


def class_vocabulary(entries: Sequence[spl_match.Entry]) -> spl_match.Vocabulary:
    """Class entries only, with NO suppression terms.

    The shipped suppression list was derived for moieties ('lead to' is a verb);
    applying it here would silently eat class phrases it was never measured on.
    """
    return spl_match.build_vocabulary(
        e for e in entries if e.kind == spl_match.KIND_CLASS)


#: R19/P2: the class word is an ADJECTIVE when the next word (past at most one short
#: parenthetical, '(drying)') is one of these heads -- 'the anticoagulant effect of
#: warfarin' is about warfarin, 'insulin secretagogue' is another class. Measured on
#: run 11: 0 genuine mentions among 70 hand-checked drops. 'activity'/'properties'
#: are deliberately absent ('drugs with anticholinergic activity' is a real group,
#: and dropping it would under-warn), and so is a bare 'dose' ('the PPI dose should
#: not exceed ...' is advice ABOUT the class); only 'dose(s) of' is a descriptor.
_NON_DRUG_HEAD = re.compile(
    r"\s*(?:\([^()]{1,40}\)\s*)?"
    r"(?:effects?|actions?|side[\s-]+effects?|secretagogues?|doses?\s+of)\b",
    re.IGNORECASE)


def followed_by_non_drug_head(text: str, char_end: int) -> bool:
    """True when the class span ending at `char_end` qualifies a non-drug head."""
    return _NON_DRUG_HEAD.match(text, char_end) is not None


#: #214: 'non-' (or 'non ') right before the class words names the COMPLEMENT group:
#: 'non-depolarizing neuromuscular blockers' are atracurium and vecuronium, not
#: succinylcholine. 577 run-17 spans, all of that shape (15/15 in a seeded sample).
#: Dropped, not re-attributed: turning "non-X" into a statement about the complement
#: group needs a parent class to subtract from, which is its own issue.
#: The lookbehind keeps 'anon-' out; 'nonsteroidal' (one word) never ends in a space
#: or hyphen, so it cannot match either. Typeset dashes (U+2010-2015, minus U+2212,
#: soft hyphen U+00AD) count as hyphens: the tokeniser splits on them just the same.
_NON_PREFIX = re.compile(r"(?<![A-Za-z])non[\s\-\u2010-\u2015\u2212\u00ad]+\Z",
                         re.IGNORECASE)


def preceded_by_non(text: str, char_start: int) -> bool:
    """True when the class span starting at `char_start` follows 'non-' / 'non '."""
    return _NON_PREFIX.search(text, max(0, char_start - 8), char_start) is not None


def class_rows_for_wording(text_key: str, text: str,
                           vocab: spl_match.Vocabulary) -> list[ClassOccurrenceRow]:
    """Match classes in one wording, then read the advice around each mention."""
    return _rows_and_drops(text_key, text, vocab)[0]


def _rows_and_drops(text_key: str, text: str, vocab: spl_match.Vocabulary,
                    ) -> tuple[list[ClassOccurrenceRow], int, int, int]:
    """Rows, then the matches dropped at a sentence boundary, on a non-drug head,
    and after 'non-' (#214: the complement group, not the class).

    A match whose span crosses a boundary is a false mention (the tokeniser ignores
    punctuation); it is dropped and COUNTED -- the design's sentence-splitter signal.
    A match on a non-drug head (R19/P2) is an adjective, not a mention: also counted.
    """
    rows = []
    boundary = heads = nons = 0
    index = None  # #216: the wording's scope index, computed at its first mention
    for occ in spl_match.class_occurrences(spl_match.find_matches(text, vocab)):
        if spl_advice_scope.span_crosses_sentence_boundary(
                text, occ.char_start, occ.char_end):
            boundary += 1
            continue
        if followed_by_non_drug_head(text, occ.char_end):
            heads += 1
            continue
        if preceded_by_non(text, occ.char_start):
            nons += 1
            continue
        index = index or spl_advice_scope.scope_index(text)
        reading = spl_advice.read_advice(
            text, occ.char_start, occ.char_end, index=index)
        rows.append(ClassOccurrenceRow(
            text_key=text_key, char_start=occ.char_start, char_end=occ.char_end,
            class_uuid=occ.class_uuid, match_ambiguous=occ.ambiguous,
            match_form=occ.form, advice_level=reading.level,
            advice_mixed=reading.mixed, advice_rule=reading.rule_id,
            advice_scope=reading.scope, scope_start=reading.scope_start,
            scope_end=reading.scope_end))
    return rows, boundary, heads, nons


def moiety_spans_inside_class_spans(moiety_spans: Iterable[tuple[int, int]],
                                    class_spans: Iterable[tuple[int, int]]) -> int:
    """How many moiety spans of ONE wording lie wholly inside some class span.

    Measures the overlap the separate class pass exists to keep out of the moiety
    pass ("rifampin" inside "rifampin inducers"). Spans are `(char_start,
    char_end)` of the same wording; a moiety counts once however many class spans
    cover it. Equal, nested and shared-start spans count; a PARTIAL overlap and a
    span merely touching a class span's edge do not. The quadratic scan is fine:
    a wording holds a handful of class spans.
    """
    classes = list(class_spans)
    return sum(1 for start, end in moiety_spans
               if any(c_start <= start and end <= c_end for c_start, c_end in classes))


class ClassPass(NamedTuple):
    """One wording's class pass, by NAME: four ints by position invite swaps."""

    rows: list[ClassOccurrenceRow]
    moiety_spans_inside: int
    boundary_drops: int
    head_drops: int
    non_drops: int


def class_pass_for_wording(
    text_key: str, text: str, vocab: spl_match.Vocabulary,
    moiety_spans: Sequence[tuple[int, int]],
) -> ClassPass:
    """Class rows, moiety spans inside a class span, boundary, head and 'non-' drops.

    Kept here so `spl_run` (at its size budget) makes ONE call per wording.
    `moiety_spans` are that wording's moiety occurrences from the moiety pass.
    """
    rows, boundary, heads, nons = _rows_and_drops(text_key, text, vocab)
    inside = moiety_spans_inside_class_spans(
        moiety_spans, [(r.char_start, r.char_end) for r in rows])
    return ClassPass(rows, inside, boundary, heads, nons)
