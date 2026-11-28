# src/drugref/ingest/spl_lab_read.py
"""Read what a label says about each lab-effect term it names (#294 step 3).

PURE: no database, no I/O, standard library `re` plus the shipped matcher.

For every term `spl_lab_terms` finds, this module reads, from the SENTENCE around
it, three things (design spec 6.4):

* the **role**: `causes`, `more_dangerous`, `monitoring`, `interferes`, or
  `not_an_effect` (a precondition: "do not use in patients with hyperkalemia");
* the **direction**: the term's own (every seeded term carries one in its wording;
  no scope override is needed yet);
* a **co-medication**: a drug or class the same sentence names after a
  co-administration cue ("in patients receiving warfarin").

**A READING IS MACHINE-READ EVIDENCE, NEVER A FACT.** Every row it produces is
`confirmed = false` in every view; only a curator's `curated_lab_effect` confirms.

**WHEN NO RULE FIRES THE ROLE IS `not_read`, NEVER A DEFAULT `causes`** (owner
ruling 2026-11-27, design spec 2.5). The two adverse-reactions rules are not a
default: they fire on positive evidence that the wording IS that section's list
("6 ADVERSE REACTIONS ..." or its HTML table), where a listed term means "was
reported with this drug" by the section's own definition.

**THE HARM DIRECTION IS HIDING A REAL EFFECT.** `not_an_effect` is the one reading
that leaves the read view, so it fires only on tight precondition patterns and
LOSES to every effect rule in the same sentence. A negated report ("no cases of
neutropenia were reported") reads `not_read`, which stays in the read view: the
reader does not claim the opposite, it declines to read.

**PRECEDENCE** (first that fires wins), each rule named in `role_rule`:

1. `causes.adverse_reactions_table`  -- the wording is an HTML table (only the
   adverse-reactions table is read as a table);
2. `interferes.assay`                -- false-positive / assay-interference wording;
3. `more_dangerous.*`                -- the term is a risk factor for toxicity,
   arrhythmia or QT trouble with this drug (digoxin and hypokalaemia);
4. `monitoring.instruction`          -- the sentence instructs to monitor;
5. negation                           -- `not_read` (blocks `causes` only);
6. `causes.verb`                     -- a causal or reporting verb;
7. `not_an_effect.precondition`      -- a precondition the patient brings;
8. `causes.adverse_reactions_section` -- the wording opens with the AE heading.

**THE SCOPE IS THE SENTENCE** (`spl_advice_scope`'s splitter, shared with the DDI
reader). The section a wording sits in is NOT an input: a reading is stored per
wording (`spl_lab_effect_occurrence` is keyed on `text_key`), and one wording may
in principle sit in two sections.

The rules are a first seed, written against the source evaluation's survey and
tuned by the precision sample (design spec 9); expect them to change.
"""
import re
from collections.abc import Mapping
from dataclasses import dataclass

from drugref.ingest import spl_lab_terms, spl_match
from drugref.ingest.spl_advice_scope import scope_index, span_from

#: The `role_read` vocabulary. db/091's CHECK on `spl_lab_effect_occurrence` is its
#: second home; `test_spl_lab_schema` admits each value.
ROLES = ("causes", "more_dangerous", "monitoring", "interferes", "not_read",
         "not_an_effect")
SCOPE_SENTENCE = "sentence"


def _rx(pattern: str) -> re.Pattern[str]:
    return re.compile(pattern, re.IGNORECASE)


_TABLE = _rx(r"^\s*<table")
_AE_HEADING = _rx(r"^\s*(?:\d+(?:\.\d+)*\.?\s*)?adverse\s+reactions\b")
_INTERFERES = _rx(
    r"\bfalse(?:ly)?[\s-]+(?:positive|negative|elevat\w*|increas\w*|decreas\w*|"
    r"low\w*|high\w*|reading\w*)"
    r"|\binterfer\w*\s+with\s+(?:\w+\s+){0,4}?(?:assays?|tests?|measurements?|"
    r"determinations?|methods?)\b"
    r"|\bspurious\w*|\bassay\s+interference")
#: A toxicity / rhythm word: more_dangerous needs one in the sentence, or "this
#: increases the risk of bleeding" (the drug causes bleeding) would read as a
#: risk factor.
_TOXICITY = _rx(r"\btoxicit\w*|\barrhythmi\w*|\bproarrhythm\w*|\btorsade\w*"
                r"|(?-i:\bQTc?\b)|\bdigitalis\b")
#: After the term: the term predisposes / sensitises / potentiates.
_PREDISPOSES = _rx(
    r"^[^.;]{0,40}?\b(?:predispos\w*|sensiti[sz]\w*|potentiat\w*|enhanc\w*"
    r"|increas\w*\s+the\s+(?:risk|likelihood|incidence|severity)\s+of)")
#: Before the term: it is named as a risk factor for the toxicity.
_RISK_FACTOR = _rx(
    r"\b(?:risk\s+factors?|in\s+the\s+presence\s+of|predispos\w*|potentiated\s+by"
    r"|increased\s+by|enhanced\s+by|aggravated\s+by|in\s+patients\s+with)"
    r"[^.;]{0,60}$")
_MONITOR = _rx(
    r"\bmonitor\w*|\bperiodic\s+(?:determination|measurement|monitoring|assessment)s?"
    r"|\bshould\s+be\s+(?:measured|checked|determined|monitored)"
    r"|\b(?:measure|check|obtain)\s+(?:\w+\s+){0,4}?(?:levels?|counts?|"
    r"concentrations?|electrolytes)\b")
_NEGATED = _rx(
    r"\b(?:no|not|without|never)\b(?:\W+\w+){0,3}?\W+(?:caus\w*|induc\w*|produc\w*|"
    r"result\w*|lead\w*|associat\w*|report\w*|occur\w*|observ\w*|develop\w*|seen|"
    r"cases?|episodes?|evidence)\b")
_CAUSES = _rx(
    r"\b(?:caus\w*|induc\w*|produc\w*|result\w*\s+in|lead\w*\s+to|led\s+to"
    r"|associated\s+with|report\w*|occur\w*|observ\w*|develop\w*|seen|experienc\w*"
    r"|incidence|risk\s+of|cases?\s+of|episodes?\s+of"
    r"|(?:may|can|could|will)\s+(?:increase|decrease|elevate|lower|reduce|raise))\b")
#: Before the term, with no comma or semicolon between: a condition the patient has.
_PRECONDITION_BEFORE = _rx(
    r"(?:\bpatients\s+(?:with|who\s+have|having)\s+[^,;:()]{0,60}"
    r"|\b(?:history|presence)\s+of\s+[^,;:()]{0,40}"
    r"|\b(?:pre-?existing|underlying|baseline|uncorrected)\s+(?:\w+\s+){0,2}"
    r"|\bcorrect(?:ed|ing)?\s+(?:any\s+)?(?:\w+\s+){0,3})$")
_PRECONDITION_AFTER = _rx(r"^\W*(?:\w+\W+){0,4}?(?:should|must)\s+be\s+corrected")
#: A co-administration cue: the drug or class named AFTER it is the co-medication.
_CO_MED_CUE = _rx(
    r"\bin\s+patients\s+(?:receiving|taking|treated\s+with|on)\b"
    r"|\bpatients\s+on\b"
    r"|\b(?:co-?administ\w*|concomitant\w*|concurrent\w*)\s+(?:\w+\s+){0,2}?with\b"
    r"|\bwhen\s+(?:given|used|administered|taken|combined)\s+with\b"
    r"|\bin\s+combination\s+with\b")


@dataclass(frozen=True, kw_only=True)
class Reading:
    """One `spl_lab_effect_occurrence` row, minus run, source and text_key."""

    char_start: int
    char_end: int
    term_id: str
    direction_read: str
    role_read: str
    role_rule: str | None
    co_medication_moiety_uuid: str | None
    co_medication_class_uuid: str | None
    scope: str
    scope_start: int
    scope_end: int


def read_role(text: str, scope: tuple[int, int],
              span: tuple[int, int]) -> tuple[str, str | None]:
    """`(role_read, role_rule)` for the term at `span` in the sentence `scope`."""
    (s0, s1), (start, end) = scope, span
    sentence, before, after = text[s0:s1], text[s0:start], text[end:s1]
    if _TABLE.search(text):
        return "causes", "causes.adverse_reactions_table"
    if _INTERFERES.search(sentence):
        return "interferes", "interferes.assay"
    if _TOXICITY.search(sentence):
        if _PREDISPOSES.search(after):
            return "more_dangerous", "more_dangerous.term_predisposes"
        if _RISK_FACTOR.search(before):
            return "more_dangerous", "more_dangerous.risk_factor"
    if _MONITOR.search(sentence):
        return "monitoring", "monitoring.instruction"
    if _NEGATED.search(sentence):
        return "not_read", None
    if _CAUSES.search(sentence):
        return "causes", "causes.verb"
    if _PRECONDITION_BEFORE.search(before) or _PRECONDITION_AFTER.search(after):
        return "not_an_effect", "not_an_effect.precondition"
    if _AE_HEADING.search(text):
        return "causes", "causes.adverse_reactions_section"
    return "not_read", None


def _co_medication(text, scope, occurrences, class_occurrences, own_moieties):
    """`(moiety_uuid, class_uuid)` of the first drug, else class, named after a cue.

    Only the span between the first cue and the sentence end is searched, so the
    label's own drug named as the sentence's subject ("Lisinopril may cause ...")
    is never taken. An AMBIGUOUS span is skipped (the matcher's rule: ambiguity
    is unresolved, never "pick the first"), and so is the label's own drug.
    """
    s0, s1 = scope
    cue = _CO_MED_CUE.search(text, s0, s1)
    if cue is None:
        return None, None
    after = cue.end()
    for o in occurrences:
        if (after <= o.char_start < s1 and not o.ambiguous
                and o.moiety_uuid not in own_moieties):
            return o.moiety_uuid, None
    for o in class_occurrences:
        if after <= o.char_start < s1 and not o.ambiguous:
            return None, o.class_uuid
    return None, None


def read_wording(
    text: str, *, directions: Mapping[str, str],
    vocab: spl_match.Vocabulary | None = None,
    class_vocab: spl_match.Vocabulary | None = None,
    own_moieties: frozenset[str] = frozenset(),
) -> list[Reading]:
    """Every term reading in one NORMALISED wording, in document order.

    `directions` is `term_id -> direction`, read by the orchestrator from
    `lab_effect_term` (db/089) so the direction has one home. `vocab` /
    `class_vocab` find co-medications; without them none is read. `own_moieties`
    are the subject drugs of the labels carrying this wording: never their own
    co-medication. The matcher runs at most once per wording, and only when a
    term was found, because most wordings name none.
    """
    terms = spl_lab_terms.find_terms(text)
    if not terms:
        return []
    _, starts = scope_index(text)
    drugs = classes = ()
    if vocab is not None and _CO_MED_CUE.search(text):
        drugs = spl_match.moiety_occurrences(spl_match.find_matches(text, vocab))
        if class_vocab is not None:
            classes = spl_match.class_occurrences(
                spl_match.find_matches(text, class_vocab))
    readings = []
    for start, end, term in terms:
        scope = span_from(starts, len(text), start)
        role, rule = read_role(text, scope, (start, end))
        moiety, klass = _co_medication(text, scope, drugs, classes, own_moieties)
        readings.append(Reading(
            char_start=start, char_end=end, term_id=term,
            direction_read=directions[term], role_read=role, role_rule=rule,
            co_medication_moiety_uuid=moiety, co_medication_class_uuid=klass,
            scope=SCOPE_SENTENCE, scope_start=scope[0],
            # A term can run past a sentence start the splitter placed inside it.
            scope_end=max(scope[1], end)))
    return readings
