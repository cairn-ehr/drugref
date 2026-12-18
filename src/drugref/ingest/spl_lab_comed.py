# src/drugref/ingest/spl_lab_comed.py
"""Read the CO-MEDICATION of a lab-effect term (#294 step 3, #304).

PURE: no database, no I/O, standard library `re` plus the matcher's occurrence
types. `spl_lab_read.read_wording` runs the matcher once per wording and asks
`co_medication` for each term; it moved here from `spl_lab_read` (#304 item 1)
when the heading fallback took that module past the 500-line aim.

A co-medication is a drug or class the term's SENTENCE names after a
co-administration cue ("in patients receiving warfarin") or, when no cue names
one, in the sentence's heading before a colon ("Corticosteroids, ACTH: ...
hypokalemia"). It is machine-read evidence, never a fact.
"""
import collections
import re
from collections.abc import Iterable

from drugref.ingest import spl_match


def _rx(pattern: str) -> re.Pattern[str]:
    return re.compile(pattern, re.IGNORECASE)


#: Right after a drug name: the name is the head of a CLASS phrase ("angiotensin
#: II receptor antagonists"), which the class vocabulary may not hold (#304).
#: Or of a body SYSTEM: "renin-angiotensin-aldosterone system", with or without
#: "inhibitors" after it, is not the drug aldosterone (owner's ruling, #360).
_CLASS_HEAD = _rx(
    r"[\s-]+(?:system|receptors?|antagonists?|inhibitors?|blockers?|agonists?)\b")

#: The classes a label phrase reaches when it folds onto several: `(source,
#: class_name)` in `substance_class`. Owner's ruling (#356, 2026-12-17): "ACE
#: inhibitors", "MAOIs" and "PPIs" each match a MeSH, a MED-RT EPC and a MED-RT
#: MoA class, and the MeSH one is read. Its members include the non-US drugs
#: (moclobemide, cilazapril, zofenopril); MAOI [MoA] holds the amphetamines.
#: Four more on 2026-12-18 (#385), each ruled on its member lists (protease
#: inhibitors still has 10 known-wrong readings, PROJECT-NOTES § "Lab effects:
#: four more shared class phrases"). MeSH is
#: NOT the general answer: its "Protease Inhibitors" holds the ACE inhibitors, the
#: gliptins and apixaban, so that phrase reads the EPC class (the HIV drugs).
#: shortcut: classes by name, because the owner rules on member lists one class at
#: a time; add one only with its lists compared (the other ~250 sets are in #385).
PREFERRED_CLASSES = (
    ("MeSH", "Angiotensin-Converting Enzyme Inhibitors"),
    ("MeSH", "Monoamine Oxidase Inhibitors"),
    ("MeSH", "Proton Pump Inhibitors"),
    ("MeSH", "Calcineurin Inhibitors"),
    ("MED-RT", "Protease Inhibitor [EPC]"),
    ("MeSH", "Reverse Transcriptase Inhibitors"),
    ("MeSH", "Calcium Channel Blockers"),
)


def preferred_classes(
    rows: Iterable[tuple[str, str, str]],
) -> tuple[frozenset[str], list[tuple[str, str]]]:
    """The class_uuids of `PREFERRED_CLASSES` among `(class_uuid, source,
    class_name)` rows of `substance_class`, and the listed classes not found.

    The second value is why this is not a bare lookup: the list is keyed by
    NAME, so an upstream rename would silently turn "ACE inhibitors" back into
    an ambiguous span. The run prints what is missing."""
    found = {(source, name): str(uuid) for uuid, source, name in rows
             if (source, name) in PREFERRED_CLASSES}
    return (frozenset(found.values()),
            [key for key in PREFERRED_CLASSES if key not in found])

#: A co-administration cue: the drug or class named AFTER it is the co-medication.
CO_MED_CUE = _rx(
    r"\bin\s+patients\s+(?:receiving|taking|treated\s+with|on)\b"
    r"|\bpatients\s+on\b"
    r"|\b(?:co-?administ\w*|concomitant\w*|concurrent\w*)\s+(?:\w+\s+){0,2}?with\b"
    # "concomitant use of X and Y", "co-administration of X, including ..., with Y"
    # (#304): the subject is skipped as the label's own drug, the partner kept
    r"|\b(?:concomitant\w*|concurrent\w*|combined)\s+use\s+of\b"
    r"|\bco-?administration\s+of\b"
    r"|\bwhen\s+(?:given|used|administered|taken|combined)\s+with\b"
    r"|\bin\s+combination\s+with\b")

#: A sentence HEADING names a partner only when it is short and verb-free (#304
#: item 1), or is a partner list ending in ", and other drugs ..."
#: (`_OTHER_DRUGS_TAIL`). Measured on the 14 openFDA partitions: a longer colon
#: lead-in is mostly an adverse-reaction list naming the label's own drug ("Other
#: reactions reported with ...:"), and a lab-test heading names an analyte the
#: registry also holds as a drug ("Serum Potassium:", "Creatinine, Blood Urea
#: Nitrogen:").
_HEADING_MAX_WORDS = 6
#: A word limit for EACH comma-separated item of a partner list, which has no limit
#: as a whole: a longer item is most often a clause ("Patients in the trial took
#: warfarin, aspirin, and other drugs:"), not a name. Owner's ruling (#360,
#: 2026-12-17). An item that is WHOLLY a class name is exempt ("glucagon-like
#: peptide-1 receptor agonists", 6 words): a class name is no clause (owner's
#: ruling, #389). A class name holding a comma is still split, so that heading is
#: lost, never read wrong.
_LIST_ITEM_MAX_WORDS = 5
#: Stripped before counting: a section number ("7.3 ") and a section title glued
#: to the heading ("7 DRUG INTERACTIONS Drugs that Interfere with Hemostasis
#: (e.g., warfarin, ...):", PROJECT-NOTES § "Lab effects: long headings"). A
#: bullet needs no strip: it is no `\w` word, and before a number the sentence
#: already starts at the number.
_HEADING_LEAD = _rx(r"^\s*(?:\d+(?:\.\d+)*\s+)?(?:drug\s+interactions\s+)?")
#: The tail of a PARTNER LIST: ", and other drugs known to cause hyperkalemia"
#: (spironolactone, the sample row 48), ", or Other Drugs Affecting Coagulation".
#: A heading with this tail is a list of partners, so the tail is dropped before
#: the verb-word search and only each item is held to a word limit; no name is
#: read from the tail ("... and other drugs that interact with warfarin"). The
#: comma is required: "The known effects of indomethacin and other drugs of this
#: class ... include:" (45 readings) is no list. Up to 3 modifier words, hyphenated
#: ones too ("other QT-prolonging drugs").
_OTHER_DRUGS_TAIL = _rx(
    r",\s+(?:and|or)\s+other\s+(?:[\w-]+\s+){0,3}?"
    r"(?:drugs|agents|medications|medicines)\b")
#: Stripped before counting: a bracket, mostly an example list ("(e.g., NSAIDs,
#: Aspirin, Warfarin)"), whose names are still read.
_BRACKET = _rx(r"\([^()]*\)|\[[^\[\]]*\]")
#: A heading colon: any colon but one between digits (a ratio "1:1", a time "8:00").
_HEADING_COLON = _rx(r"(?<!\d):|:(?!\d)")
_NOT_A_HEADING = _rx(
    r"\b(?:may|can|are|is|were|was|be|been|have|has|had|includ\w*|report\w*"
    r"|occur\w*|observ\w*|following|identified|listed|associated|causes?|should"
    r"|treated|experience\w*|events?|reactions?"
    r"|serum|plasma|blood|urine|test\w*|levels?|electrolytes?|abnormalit\w*"
    r"|laboratory)\b")


#: The words right BEFORE the label's own class that make it a partner (#304):
#: spironolactone's "in combination with other diuretics" (42 readings), and
#: "concomitant use of diclofenac ... with other NSAIDs" (~500 label phrases).
#: Searched up to the class's start, so `$` anchors there; `\b` keeps "another" out.
#: Not after a patient cue: "in patients taking other NSAIDs" is the class taken
#: INSTEAD (56 adverse-reaction readings).
_OTHER = _rx(r"\b(?:any\s+)?other\s+$")
#: The cues that name patients, not a combination ("in patients receiving").
_PATIENT_CUE = _rx(r"(?:in\s+)?patients\b")


def _heading_end(heading: str, analyte: str | None = None,
                 class_names: frozenset[str] = frozenset()) -> int | None:
    """Where partner names may be read up to in the text before a sentence's
    first colon (its length, or where an `_OTHER_DRUGS_TAIL` starts), or None
    when it is no heading. It is one when it can name a partner:
    at most `_HEADING_MAX_WORDS` words outside a bracket, after any section
    number or glued "Drug Interactions" title, no bracket left open (the colon
    is inside it: "Warfarin (see 7.2: ..."), and none of `_NOT_A_HEADING`'s verb
    or lab words. The word list is searched in the WHOLE heading, brackets
    included: "(including warfarin)" rejects it, which loses a reading but never
    adds a wrong one. A partner list ending in ", and other drugs ..."
    (`_OTHER_DRUGS_TAIL`) is judged without its tail, and the word limit is
    `_LIST_ITEM_MAX_WORDS` for each comma-separated item instead, except an item
    that is wholly one of `class_names` (#389; see `_words`).

    A heading that is ONLY the term's `analyte` is none (#355): "Potassium:
    Hyperkalemia occurred in 2% of patients" heads lab findings, and the registry
    holds potassium as a drug. "Potassium supplements:" is still a heading."""
    if analyte and re.fullmatch(rf"\W*{re.escape(analyte)}\W*",
                                _HEADING_LEAD.sub("", heading), re.IGNORECASE):
        return None
    tail = _OTHER_DRUGS_TAIL.search(heading)
    if tail is not None:
        heading = heading[:tail.start()]
    bare = _BRACKET.sub(" ", _HEADING_LEAD.sub("", heading))
    items, limit = (([bare], _HEADING_MAX_WORDS) if tail is None
                    else (bare.split(","), _LIST_ITEM_MAX_WORDS))
    ok = (all(len(_words(item)) <= limit or " ".join(_words(item)) in class_names
              for item in items)
          and "(" not in bare and "[" not in bare
          and not _NOT_A_HEADING.search(heading))
    return len(heading) if ok else None


def _words(text: str) -> list[str]:
    """The lower-cased word-character runs of `text`: the unit the word limits
    count, and the form a list item is compared to a class name in (spaces,
    hyphens and case do not matter)."""
    return re.findall(r"\w+", text.lower())


def co_medication(text, scope, at, occurrences, class_occurrences, own_moieties,
                  term_spans, own_classes=frozenset(), *,
                  preferred_classes=frozenset(), analyte=None):
    """`(moiety_uuid, class_uuid, own_class_skipped)` for the term at `at`: its
    co-medication, and the display name of the label's own class that was skipped
    where it would otherwise have been read (else None; the run counts these).

    First, the first drug or class named after a cue: only the span between the
    first cue and the sentence end is searched, so the label's own drug named as
    the sentence's subject ("Lisinopril may cause ...") is never taken. If that
    finds none, the sentence's HEADING (#304 item 1): the text before its first
    colon (not one between digits), when that colon comes before the term and
    `_heading_end` accepts it ("Corticosteroids, ACTH: Intensified electrolyte
    depletion, particularly hypokalemia, may occur."). The cue wins, so a
    heading only fills a reading that had none. `own_classes` are the classes
    holding the label's own drugs, skipped as candidates (see `_first_named`),
    and `preferred_classes` settle a span several classes share. `analyte` is
    the name of the term's analyte: a heading holding nothing else names no
    partner (`_heading_end`).
    """
    s0, s1 = scope
    cue = CO_MED_CUE.search(text, s0, s1)
    skipped = None
    if cue is not None:
        *found, skipped = _first_named(
            text, cue.end(), s1, occurrences, class_occurrences, own_moieties,
            term_spans, own_classes, preferred_classes,
            other_is_partner=not _PATIENT_CUE.match(cue.group()))
        if found != [None, None]:
            return (*found, skipped)
    colon = _HEADING_COLON.search(text, s0, at)
    end = (None if colon is None else _heading_end(
        text[s0:colon.start()], analyte,
        # the class names the heading holds, as written there (#389)
        frozenset(" ".join(_words(text[o.char_start:o.char_end]))
                  for o in class_occurrences
                  if s0 <= o.char_start and o.char_end <= colon.start())))
    if end is None:
        return None, None, skipped
    moiety, klass, in_heading = _first_named(
        text, s0, s0 + end, occurrences, class_occurrences, own_moieties,
        term_spans, own_classes, preferred_classes, other_is_partner=True)
    return moiety, klass, skipped or in_heading


def _first_named(text, lo, hi, occurrences, class_occurrences, own_moieties,
                 term_spans, own_classes=frozenset(), preferred_classes=frozenset(),
                 other_is_partner=False):
    """`(moiety_uuid, class_uuid, own_class_skipped)` of the EARLIEST drug or
    class starting in `lo`..`hi`; `(None, None, ...)` when there is none.

    Skipped: an AMBIGUOUS name (the matcher's rule: ambiguity is unresolved,
    never "pick the first"), unless exactly one of the classes sharing the span
    is in `preferred_classes` (#356), which is then the class read; the label's
    own drug; a drug inside a lab term
    ("serum potassium" is the analyte); and a drug inside a class name
    ("angiotensin II receptor antagonist" is the class) or heading a class
    phrase. Drug or class, the earliest wins (#304: drugs-first took a drug
    named after the class the sentence led with). A class holding the label's
    own drug is skipped like that drug, but still hides the drugs inside it: on
    an NSAID label "patients treated with NSAIDs" is the label's own drug. Only
    "other" right before it (`_OTHER`), when `other_is_partner`, keeps it:
    "in combination with other diuretics" on spironolactone's label. A shared
    span is the label's own when ANY of its classes is: the drug may sit in the
    EPC class and not in the preferred one.
    `own_class_skipped` is the display name of the earliest skipped own class
    that came before what was read (or when nothing was): the skip changed it.
    """
    # span -> every class named there (one, unless the span is ambiguous)
    at_span = collections.defaultdict(set)
    for o in class_occurrences:
        if lo <= o.char_start < hi:
            at_span[o.char_start, o.char_end].add(o.class_uuid)
    in_span = [o for o in class_occurrences
               if lo <= o.char_start < hi and (
                   not o.ambiguous
                   or at_span[o.char_start, o.char_end] & preferred_classes
                   == {o.class_uuid})]
    classes, own = [], []
    for o in in_span:
        keep = not at_span[o.char_start, o.char_end] & own_classes or (
            other_is_partner and _OTHER.search(text, lo, o.char_start))
        (classes if keep else own).append(o)

    def inside(o, spans):
        return any(a <= o.char_start and o.char_end <= b for a, b in spans)

    # ALL classes in the span, own and ambiguous ones too: "potassium-sparing
    # diuretics" on amiloride's label is never the drug potassium, and "calcium
    # channel blockers", shared by two classes, never the drug calcium.
    class_spans = list(at_span)
    drugs = [o for o in occurrences
             if lo <= o.char_start < hi and not o.ambiguous
             and o.moiety_uuid not in own_moieties
             and not inside(o, term_spans) and not inside(o, class_spans)
             and not _CLASS_HEAD.match(text, o.char_end)]
    first = min(drugs + classes, key=lambda o: o.char_start, default=None)
    skip = min(own, key=lambda o: o.char_start, default=None)
    skipped = (skip.display if skip is not None
               and (first is None or skip.char_start < first.char_start) else None)
    if first is None:
        return None, None, skipped
    if isinstance(first, spl_match.ClassOccurrence):
        return None, first.class_uuid, skipped
    return first.moiety_uuid, None, skipped
