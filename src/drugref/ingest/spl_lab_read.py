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
that leaves the read view, so it fires only on tight precondition patterns. It
loses to every effect rule in the same sentence, except that "contraindicated in
..." or "history of ..." just before the term beats a causal verb (rule 6, #304),
and only when no reason clause ("because ...") sits in between. A negated report
("no cases of neutropenia were reported") reads `not_read`, which stays in the
read view: the reader does not claim the opposite, it declines to read.

**A `not_read` SAYS WHY** (#307): `Reading.not_read_reason` names the decline rule
(`NOT_READ_REASONS`). It is counted per run and NOT stored: db/091's CHECK keeps
`role_rule` NULL on a `not_read` row.

**PRECEDENCE** (first that fires wins), each rule named in `role_rule`, or in
`not_read_reason` when it declines:

0. a cross-reference title or a definition just before the term -- `not_read`;
1. `causes.adverse_reactions_table`  -- the wording is an HTML table (only the
   adverse-reactions table is read as a table), unless the term's row reports
   only zeros (`not_read`);
2. `interferes.assay`                -- false-positive / assay-interference wording
   in the term's clause, or "artificially" right before the term, unless denied
   ("does not artificially prolong", #304);
3. `more_dangerous.*`                -- the term is a risk factor for toxicity,
   arrhythmia or QT trouble with this drug (digoxin and hypokalaemia);
4. `monitoring.instruction`          -- the sentence instructs to monitor;
5. negation, an animal finding, or the term's own other cause ("may result
   from diuretic therapy") -- `not_read` (blocks every rule below it). A
   negation inside a closed bracket that does not hold the term ("(not
   associated with NMS)") is set aside (#304, `_negated`);
6. `not_an_effect.precondition`      -- "contraindicated in ..." or "history of ..."
   before the term: these beat a causal verb;
7. `causes.verb`                     -- a causal or reporting verb ("may
   potentiate hypokalemia", #304), or a count of patients with the term ("the
   percent of patients with hyperkalemia was 18.6%", #342);
8. `not_an_effect.precondition`      -- any other precondition the patient brings.
   Neither this rule nor rule 6's "history of" reaches the term across an outcome
   verb or a predicate start ("had", "showed", "may", "are"): that sentence is a
   claim (#308, #340);
9. `causes.adverse_reactions_section` -- the wording opens with the AE heading.

**THE SCOPE IS THE SENTENCE** (`spl_advice_scope`'s splitter, shared with the DDI
reader; `spl_lab_terms.sentence_starts` is this reader's one call to it). The
section a wording sits in is NOT an input: a reading is stored per wording
(`spl_lab_effect_occurrence` is keyed on `text_key`), and one wording may in
principle sit in two sections.

The rules are a first seed, written against the source evaluation's survey and
tuned by the precision sample (design spec 9); expect them to change.
"""
import re
from collections.abc import Mapping
from dataclasses import dataclass

from drugref.ingest import spl_lab_terms, spl_match
from drugref.ingest.spl_advice_scope import span_from

#: The `role_read` vocabulary. db/091's CHECK on `spl_lab_effect_occurrence` is its
#: second home; `test_spl_lab_schema` admits each value.
ROLES = ("causes", "more_dangerous", "monitoring", "interferes", "not_read",
         "not_an_effect")
#: Why a reading is `not_read` (#307), in precedence order: rule 0 (two reasons),
#: the zero table row, rule 5 (three reasons), and "no rule fired".
NOT_READ_REASONS = ("cross_reference", "definition", "zero_row", "negated",
                    "animal", "other_cause", "no_rule")
SCOPE_SENTENCE = "sentence"


def _rx(pattern: str) -> re.Pattern[str]:
    return re.compile(pattern, re.IGNORECASE)


_TABLE = _rx(r"^\s*<table")
_AE_HEADING = _rx(r"^\s*(?:\d+(?:\.\d+)*\.?\s*)?adverse\s+reactions\b")
_INTERFERES = _rx(
    r"\bfalse(?:ly)?[\s-]+(?:positive|negative|elevat\w*|increas\w*|decreas\w*|"
    r"low\w*|high\w*|reading\w*|prolong\w*)"
    r"|\binterfer\w*\s+with\s+(?:\w+\s+){0,4}?(?:assays?|tests?|measurements?|"
    r"determinations?|methods?)\b"
    # a result that depends on the laboratory's REAGENT is about the assay (#304)
    r"|\bspurious\w*|\bassay\s+interference|\breagents?\b")
#: Right before the term: the drug changes the TEST, not the patient ("has been
#: shown to artificially prolong prothrombin time", #304). Only directly before:
#: a risk named elsewhere in the sentence is real ("Risk of Bleeding ... warfarin
#: monitoring unreliable"). "does not artificially prolong" is no claim at all.
_ARTIFICIALLY = _rx(r"\bartificially\s+$")
#: ... so a denial within two words before "artificially" refuses the cue: "does
#: not / doesn't / never / does not appear to artificially prolong" (dalbavancin).
#: Rule 2 runs before the negation rule (5), so the guard has to sit here.
_NOT_ARTIFICIALLY = _rx(r"(?:\b(?:not|never)|n't)(?:\W+\w+){0,2}?\W+artificially\s+$")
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
    # "well monitored studies" describes a trial, not an instruction (#304)
    r"(?<!well )(?<!well-)\bmonitor\w*"
    r"|\bperiodic\s+(?:determination|measurement|monitoring|assessment)s?"
    r"|\bshould\s+be\s+(?:measured|checked|determined|monitored)"
    r"|\b(?:measure|check|obtain)\s+(?:\w+\s+){0,4}?(?:levels?|counts?|"
    r"concentrations?|electrolytes)\b"
    r"|\bobserv\w*\s+closely\s+for|\bclosely\s+observ\w*"
    r"|\balert\s+for\s+(?:the\s+)?signs"
    # "change from baseline in ... measurements" reports a result, not an order
    r"|(?<!from )\bbaseline\s+(?:[\w-]+\s+){0,5}?(?:measurements?|determinations?)\b")
#: Wordings that name a term without claiming anything about the drug (#304).
#: Each reads `not_read` -- declining, which keeps the reading in the read view.
#: Before the term: a cross-reference title "(see WARNINGS: ... Hyperkalemia)",
#: or a definition "defined as bleeding that ..." / "CTC Grades: neutropenia".
_CROSS_REF = _rx(r"[(\[]\s*see\b[^()\[\]]*$")
_DEFINITION = _rx(r"(?:\bdefined\s+as|\bgrades?\s*:)\s*(?:[\w-]+\s+){0,3}$")
#: In the term's clause: an animal finding.
_ANIMAL = _rx(r"\b(?:rats?|mice|mouse|dogs?|rabbits?|monkeys?|hamsters?|animals?)\b")
#: After the term: the term has another cause ("Hypokalemia may result from ...").
#: Modal or present forms only: "bleeding resulting from <this drug> overdose" is
#: the drug's own effect.
_OTHER_CAUSE = _rx(r"^\W*(?:\w+\W+){0,2}?(?:(?:may|can|could|might)\s+(?:result|arise)"
                   r"|results|arises)\s+from\b")
#: One table cell value meaning "no events": 0, 0%, 0.0, 0 (0), 0 (0%).
_ZERO = re.compile(r"0(?:\.0+)?\s*%?(?:\s*\(\s*0(?:\.0+)?\s*%?\s*\))?")
_TAG = re.compile(r"<[^>]*>")
_CELL_END = re.compile(r"</t[dh]>", re.IGNORECASE)
#: Before the term: a contraindication or a history names a condition the patient
#: brings, even when a causal verb follows ("... at high risk of bleeding"). A
#: REASON clause in between ("because ...", "since ... may produce", "...: fetal
#: hemorrhage has been reported") states the drug's effect, so it stops the reach.
_CONTRAINDICATED = _rx(
    r"\bcontraindicated\s+(?:for\s+use\s+)?in\b"
    r"(?:(?!\b(?:because|since|due\s+to|as\s+(?:it|this|they)|which|so\s+that)\b)"
    r"[^.;:]){0,150}$")
#: An OUTCOME VERB between a precondition cue and the term makes the term a claim
#: about the drug: "patients with renal impairment treated with lisinopril HAD
#: hyperkalemia". Reading that as a precondition hid it (#308), so rules 6
#: (history) and 8 stop at one. "may" and "are" start the predicate the same way
#: ("patients with cardiac disease MAY be more susceptible to the effects of
#: hyperkalemia"; "adverse reactions in patients with myeloma ARE
#: thrombocytopenia, ...").
#: A MEASURED list, not every finite verb (#340, 8,306 precondition readings of
#: the corpus): "may" moved 12 and "are" 3, every one a claim; "have",
#: "demonstrated" and "presented" moved none. "sustained" ALONE moved 39 true
#: preconditions: it is safe only because "who have sustained" is part of the
#: cue (`_PRECONDITION_BEFORE`). Kept OUT because every reading they move is a
#: true precondition: "is" (4: "disease states in which there is increased danger
#: of hemorrhage"), "should", "treated", "received". Measure a new verb before
#: adding it.
#: The cost, in the safe direction: a precondition in a relative clause after
#: another condition ("patients with diabetes WHO HAVE / WHO ARE prone to / WHO
#: MAY HAVE hyperkalemia") is declined (`not_read`), not hidden. 0 corpus readings.
_OUTCOME_VERB = (r"(?:had|has|have|showed|exhibited|suffered|demonstrated|presented"
                 r"|sustained|are|may)\b")
_OUTCOME = _rx(r"\b" + _OUTCOME_VERB)
#: The term must follow "history of" within two words ("history of upper GI
#: bleeding"); a longer gap is a new clause whose subject the history only
#: qualifies ("history of atrial fibrillation major bleeding occurred").
_HISTORY = _rx(r"\bhistory\s+of\s+((?:[\w-]+\s+){0,2})$")
_NEGATED = _rx(
    r"\b(?:no|not|without|never)\b(?:\W+\w+){0,3}?\W+(?:caus\w*|induc\w*|produc\w*|"
    r"result\w*|lead\w*|associat\w*|report\w*|occur\w*|observ\w*|develop\w*|seen|"
    r"cases?|episodes?|evidence)\b"
    # "there is no reason to believe that bleeding ... may be similarly
    # potentiated" disowns the claim (#304, owner ruling 2026-12-07). Only "NO
    # reason": "Although not studied, there is reason to believe ..." claims it.
    r"|\bno\s+reason\s+to\s+(?:believe|expect|suspect)\b")
#: A COUNT of patients with the term is a report about the drug: "the percent of
#: patients with hyperkalemia was 18.6% in the irbesartan group versus 6.0% in
#: the placebo group". It is a causal cue like "incidence", so rule 7 reads it
#: before rule 8 can take "patients with <term>" for a condition the patient
#: brings, which hid the reading (#342).
#: MEASURED on the 8,301 precondition readings of the corpus: 229 moved, 228 of
#: them claims and one a neutral report ("the numbers of patients with
#: thrombocytopenia ... were similar"). "(%)" may sit between the noun and "of"
#: ("Number (%) of Patients with Increases in Serum Creatinine", 122 readings).
#: Kept OUT: a figure ("in 2% of patients with pre-existing severe
#: thrombocytopenia" is a true precondition). Measure a new noun before adding it.
_COUNTED_PATIENTS = (r"(?:numbers?|percent|percentages?|proportions?)"
                     r"(?:\s*\(%\))?\s+of\s+patients\s+with")
#: The ACTIVE forms of "potentiate". After the term in its own clause, the term
#: is taken as the verb's subject: "Hypokalemia may potentiate the effects of
#: neuromuscular blocking agents" names a condition the patient brings (#352).
#: Not "potentiated": "has potentiated" (active) cannot be told from "may be
#: potentiated" (passive, keeps the cue) without the auxiliary; no corpus reading.
_ACTIVE_POTENTIATE = _rx(r"potentiat(?:es?|ing)")
_CAUSES = _rx(
    r"\b(?:caus\w*|induc\w*|produc\w*|result\w*\s+in|lead\w*\s+to|led\s+to"
    r"|associated\s+with|report\w*|occur\w*|observ\w*|develop\w*|seen|experienc\w*"
    r"|incidence|risk\s+(?:of|for)|cases?\s+of|episodes?\s+of"
    # "may potentiate hypokalemia" (#304). Never "potentiated BY", wherever the
    # term is: mostly the term follows "by" and potentiates the DRUG ("action
    # ... may be potentiated by fever, hemorrhage"), which says nothing the drug
    # does. A term potentiated by something else loses the cue too (declined, the
    # safe side). `_causal` sets this cue aside for a term that potentiates (#352)
    r"|potentiat\w*(?!\s+by\b)"
    r"|" + _COUNTED_PATIENTS +
    r"|(?:may|can|could|will)\s+(?:increase|decrease|elevate|lower|reduce|raise))\b")
#: Before the term, with no comma or semicolon between: a condition the patient has.
#: No cue reaches across an outcome verb (`_OUTCOME_VERB`): `_NO_OUTCOME` is one
#: character of a gap and `_NO_OUTCOME_WORD` one word of it, each refused where
#: such a verb starts. "who have had" and "who have sustained" are part of the cue
#: (a history: "patients who have sustained an acute cerebral infarction or
#: hemorrhage", 39 corpus readings), so their verb is not in the gap.
_NO_OUTCOME = r"(?:(?!\b" + _OUTCOME_VERB + r")[^,;:()])"
_NO_OUTCOME_WORD = r"(?:(?!" + _OUTCOME_VERB + r")\w+\s+)"
_PRECONDITION_BEFORE = _rx(
    r"(?:\bpatients\s+(?:with|who\s+have(?:\s+(?:had|sustained))?|having)\s+"
    + _NO_OUTCOME + r"{0,60}"
    r"|\b(?:history|presence)\s+of\s+" + _NO_OUTCOME + r"{0,40}"
    r"|\b(?:pre-?existing|underlying|baseline|uncorrected)\s+" + _NO_OUTCOME_WORD
    + r"{0,2}"
    r"|\bcorrect(?:ed|ing)?\s+(?:any\s+)?" + _NO_OUTCOME_WORD + r"{0,3})$")
_PRECONDITION_AFTER = _rx(r"^\W*(?:\w+\W+){0,4}?(?:should|must)\s+be\s+corrected")
#: A co-administration cue: the drug or class named AFTER it is the co-medication.
#: Right after a drug name: the name is the head of a CLASS phrase ("angiotensin
#: II receptor antagonists"), which the class vocabulary may not hold (#304).
_CLASS_HEAD = _rx(
    r"[\s-]+(?:receptors?|antagonists?|inhibitors?|blockers?|agonists?)\b")
_CO_MED_CUE = _rx(
    r"\bin\s+patients\s+(?:receiving|taking|treated\s+with|on)\b"
    r"|\bpatients\s+on\b"
    r"|\b(?:co-?administ\w*|concomitant\w*|concurrent\w*)\s+(?:\w+\s+){0,2}?with\b"
    # "concomitant use of X and Y", "co-administration of X, including ..., with Y"
    # (#304): the subject is skipped as the label's own drug, the partner kept
    r"|\b(?:concomitant\w*|concurrent\w*|combined)\s+use\s+of\b"
    r"|\bco-?administration\s+of\b"
    r"|\bwhen\s+(?:given|used|administered|taken|combined)\s+with\b"
    r"|\bin\s+combination\s+with\b")


@dataclass(frozen=True, kw_only=True)
class Reading:
    """One `spl_lab_effect_occurrence` row, minus run, source and text_key, plus
    `not_read_reason`, which is not stored."""

    char_start: int
    char_end: int
    term_id: str
    direction_read: str
    role_read: str
    role_rule: str | None
    #: One of `NOT_READ_REASONS` when `role_read` is `not_read`, else None. Not a
    #: column: the orchestrator counts it (`LabSummary.not_read_by_reason`).
    not_read_reason: str | None
    co_medication_moiety_uuid: str | None
    co_medication_class_uuid: str | None
    scope: str
    scope_start: int
    scope_end: int


def read_role(text: str, scope: tuple[int, int],
              span: tuple[int, int]) -> tuple[str, str]:
    """`(role_read, why)` for the term at `span` in the sentence `scope`.

    `why` is the `role_rule` that fired or, for `not_read`, the reason it declined
    (one of `NOT_READ_REASONS`); `read_wording` files it under the right field.
    """
    (s0, s1), (start, end) = scope, span
    sentence, before, after = text[s0:s1], text[s0:start], text[end:s1]
    # The term's CLAUSE: the splitter keeps ";" inside a sentence, and an animal or
    # a reagent in another clause says nothing about this term.
    clause = before.rsplit(";", 1)[-1] + text[start:end] + after.split(";", 1)[0]
    if _CROSS_REF.search(before):
        return "not_read", "cross_reference"
    if _DEFINITION.search(before):
        return "not_read", "definition"
    if _TABLE.search(text):
        if _zero_row(text, end):
            return "not_read", "zero_row"
        return "causes", "causes.adverse_reactions_table"
    if _INTERFERES.search(clause) or (
            _ARTIFICIALLY.search(before) and not _NOT_ARTIFICIALLY.search(before)):
        return "interferes", "interferes.assay"
    if _TOXICITY.search(sentence):
        if _PREDISPOSES.search(after):
            return "more_dangerous", "more_dangerous.term_predisposes"
        if _RISK_FACTOR.search(before):
            return "more_dangerous", "more_dangerous.risk_factor"
    if _MONITOR.search(sentence):
        return "monitoring", "monitoring.instruction"
    if _negated(sentence, start - s0):
        return "not_read", "negated"
    if _ANIMAL.search(clause):
        return "not_read", "animal"
    if _OTHER_CAUSE.search(after):
        return "not_read", "other_cause"
    history = _HISTORY.search(before)
    # A causal or outcome verb INSIDE the history gap ("history of ulcers may
    # develop bleeding", "history of gout had hyperkalemia") makes the term a
    # claim again, so the gap must hold none.
    if _CONTRAINDICATED.search(before) or (
            history and not _CAUSES.search(history.group(1))
            and not _OUTCOME.search(history.group(1))):
        return "not_an_effect", "not_an_effect.precondition"
    if _causal(sentence, start - s0, end - s0):
        return "causes", "causes.verb"
    if _PRECONDITION_BEFORE.search(before) or _PRECONDITION_AFTER.search(after):
        return "not_an_effect", "not_an_effect.precondition"
    if _AE_HEADING.search(text):
        return "causes", "causes.adverse_reactions_section"
    return "not_read", "no_rule"


#: Where a `_NEGATED` match can start: its negation word.
_NEGATION_WORD = _rx(r"\b(?:no|not|without|never)\b")


def _closed_brackets(sentence: str) -> list[tuple[int, int]]:
    """`(open, close)` offsets of every CLOSED round or square bracket, nested ones
    included. A closer pairs with the last open bracket of either kind; an opener
    left unclosed, or a closer with no opener, makes no pair."""
    pairs, opened = [], []
    for i, ch in enumerate(sentence):
        if ch in "([":
            opened.append(i)
        elif ch in ")]" and opened:
            pairs.append((opened.pop(), i))
    return pairs


def _negated(sentence: str, at: int) -> bool:
    """Rule 5: a negation in `sentence` reaches the term at offset `at`.

    A match whose negation word sits inside a closed bracket that does NOT hold the
    term is set aside (#304): "creatine phosphokinase (not associated with NMS),
    ..., decreased platelets" or "temporally (but not necessarily causally)
    related" is about that item or that hedge, not about the term. A negation
    outside every bracket, or in a bracket around the term, still declines it.
    Each candidate is tried from its own negation word, so a set-aside match
    cannot swallow a real one after it; and the text is not changed, so this
    only ever REMOVES declines, never invents one (blanking the bracket was
    measured first and let "without ... compromise. (GUSTO: ...) The results"
    reach across the gap). An unclosed bracket sets nothing aside: the old
    whole-sentence reach, the safe direction.
    """
    others = [(a, b) for a, b in _closed_brackets(sentence) if not a <= at <= b]
    return any(
        _NEGATED.match(sentence, word.start())
        and not any(a < word.start() < b for a, b in others)
        for word in _NEGATION_WORD.finditer(sentence))


def _causal(sentence: str, start: int, end: int) -> bool:
    """Rule 7: a `_CAUSES` cue in `sentence` (the term at `start`..`end`).

    Every cue counts, except an active "potentiate" AFTER the term in the term's
    clause (no ";" between): there the term is the verb's subject, so it
    potentiates something else (#352). Only that cue is set aside: "Drug X
    causes hypokalemia, which may potentiate ..." still reads by "causes". A
    term before a PASSIVE form ("bleeding ... may be similarly potentiated") or
    after the verb ("diuretics may potentiate hypokalemia") keeps the cue.
    """
    return any(
        not (_ACTIVE_POTENTIATE.fullmatch(cue.group()) and cue.start() >= end
             and ";" not in sentence[end:cue.start()])
        for cue in _CAUSES.finditer(sentence))


def _zero_row(text: str, end: int) -> bool:
    """True when the table row holding the term at `end` reports only zeros.

    The cells AFTER the term's own cell (a `<td>` or a `<th>`), up to the row end,
    tags stripped: a row "Bleeding in a critical organ | 0 | 0 | (blank)" says the
    effect was NOT seen in any arm (#304, dabigatran). A row with no values at all
    is not zero.
    """
    row_end = text.find("</tr>", end)
    row = text[end:row_end if row_end >= 0 else len(text)]
    values = [v for v in (_TAG.sub(" ", c).strip() for c in _CELL_END.split(row)[1:])
              if v]
    return bool(values) and all(_ZERO.fullmatch(v) for v in values)


def _co_medication(text, scope, occurrences, class_occurrences, own_moieties,
                   term_spans):
    """`(moiety_uuid, class_uuid)` of the first drug or class named after a cue.

    Only the span between the first cue and the sentence end is searched, so the
    label's own drug named as the sentence's subject ("Lisinopril may cause ...")
    is never taken. Skipped, in that span: an AMBIGUOUS name (the matcher's rule:
    ambiguity is unresolved, never "pick the first"); the label's own drug; a
    drug inside a lab term ("serum potassium" is the analyte); and a drug inside
    a class name ("angiotensin II receptor antagonist" is the class). Of what is
    left the EARLIEST wins, drug or class (#304: drugs-first took a drug named
    after the class the sentence led with).
    """
    s0, s1 = scope
    cue = _CO_MED_CUE.search(text, s0, s1)
    if cue is None:
        return None, None
    after = cue.end()
    classes = [o for o in class_occurrences
               if after <= o.char_start < s1 and not o.ambiguous]

    def inside(o, spans):
        return any(a <= o.char_start and o.char_end <= b for a, b in spans)

    class_spans = [(c.char_start, c.char_end) for c in classes]
    drugs = [o for o in occurrences
             if after <= o.char_start < s1 and not o.ambiguous
             and o.moiety_uuid not in own_moieties
             and not inside(o, term_spans) and not inside(o, class_spans)
             and not _CLASS_HEAD.match(text, o.char_end)]
    first = min(drugs + classes, key=lambda o: o.char_start, default=None)
    if first is None:
        return None, None
    if isinstance(first, spl_match.ClassOccurrence):
        return None, first.class_uuid
    return first.moiety_uuid, None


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
    starts = spl_lab_terms.sentence_starts(text)    # the ones the terms came from
    term_spans = [(start, end) for start, end, _ in terms]
    drugs: tuple[spl_match.Occurrence, ...] = ()
    classes: tuple[spl_match.ClassOccurrence, ...] = ()
    # No co-medication is read from a TABLE (#304): a drug named in one is another
    # table's regimen or the subject itself more often than a partner (5 of 11
    # wrong, 1 right).
    if (vocab is not None and _CO_MED_CUE.search(text)
            and not _TABLE.search(text)):
        drugs = spl_match.moiety_occurrences(spl_match.find_matches(text, vocab))
        if class_vocab is not None:
            classes = spl_match.class_occurrences(
                spl_match.find_matches(text, class_vocab))
    readings = []
    for start, end, term in terms:
        scope = span_from(starts, len(text), start)
        role, why = read_role(text, scope, (start, end))
        declined = role == "not_read"
        moiety, klass = _co_medication(text, scope, drugs, classes, own_moieties,
                                       term_spans)
        readings.append(Reading(
            char_start=start, char_end=end, term_id=term,
            direction_read=directions[term], role_read=role,
            role_rule=None if declined else why,
            not_read_reason=why if declined else None,
            co_medication_moiety_uuid=moiety, co_medication_class_uuid=klass,
            # `find_terms` matches inside one sentence, so the scope holds the term.
            scope=SCOPE_SENTENCE, scope_start=scope[0], scope_end=scope[1]))
    return readings
