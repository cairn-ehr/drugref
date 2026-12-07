# src/drugref/ingest/spl_lab_terms.py
"""Find the lab-effect TERMS a label section names (#294 step 3).

PURE: no database, no I/O, standard library `re` plus the shared sentence splitter.

A term is one way a label names an effect on a laboratory value: a condition
("hyperkalemia") or test wording ("serum potassium increased"). `lab_effect_term`
(db/089) maps each `term_id` to drugref's analyte and a direction; this module
holds the PHRASE PATTERNS that find them. The two must hold the same term set,
and `test_the_python_vocabulary_is_the_tables` pins that (the "second home"
pattern of `spl_advice_level`).

**A TERM IS A MENTION, NOT A STATEMENT.** "Do not use in patients with
hyperkalemia" names the term without saying the drug causes it. Deciding what a
mention says is `spl_lab_read`'s job; this module only finds where it is.

The patterns start from the source evaluation's survey (`tools/lab_effect_survey`)
and keep its measured refusals: a potassium SALT in a product name is not the
analyte, "creatinine clearance" is dosing text, "platelet aggregation" is the
antiplatelet mechanism. Changes from the survey: INR now needs a direction word
(a bare "check the INR" is monitoring advice with no effect in it), the pathway
term "bleeding" is a term like any other (`via_pathway` in the table) but never
"bleeding time", "creatinine phosphokinase" is refused, a direction word
must start at a word start ("following" is not "low"; "RenalElevations" glues
two words, and the capital starts one), and a term that "non" negates is no
mention ("Non-Hemorrhagic Adverse Reactions", #304).

**A TERM NEVER SPANS A SENTENCE END** (#308): `find_terms` matches one sentence at
a time, so neither a word-gap join nor a refusal lookahead can reach into the next.
"""
import functools
import re

from drugref.ingest.spl_advice_scope import scope_index

#: Potassium as a MEASURED analyte: "serum/plasma/blood potassium" or "potassium
#: level(s)/concentration(s)". A bare "potassium" would match the salt in a product
#: name ("losartan potassium tablets") and count every potassium salt.
_SERUM_K = (r"(?:(?:serum|plasma|blood)\W+potassium"
            r"|potassium\W+(?:level|concentration)s?)")
#: Serum creatinine, but never "creatinine clearance" (dosing) or "creatinine
#: kinase" / "creatinine phosphokinase" (a misspelt muscle enzyme, CK).
_CREATININE = r"creatinine(?!\W+(?:clearance|kinase|phosphokinase))"
#: INR named three ways. "INR" itself is upper-case only (inline flag), so it can
#: never match inside a lower-case word.
_INR = r"(?:(?-i:\bINR\b)|international\W+normali[sz]ed\W+ratio|prothrombin\W+time)"
#: A direction word STARTS AT A WORD START: without it "low" matched inside
#: "following" and "slowly", and "rise" inside "TRISENOX" (40 wrong readings of the
#: corpus, 21 of them a `causes` for "the following table: Serum Potassium Data").
#: A word start is `\b`, or a capital right after a lower-case letter (#344):
#: openFDA's own text glues a heading to its first word ("RenalElevations of serum
#: creatinine"). The join is case-SENSITIVE (`(?-i:`), so no letter inside an
#: all-capitals word ("TRISENOX") starts one.
_WORD_START = r"(?:\b|(?-i:(?<=[a-z])(?=[A-Z])))"
_UP = rf"{_WORD_START}(?:increas|elevat|rais|ris[ei])"
_DOWN = rf"{_WORD_START}(?:decreas|low|reduc|deplet)"
_PROLONG = rf"{_WORD_START}prolong"
#: Up to N words between the analyte and its direction word.
_GAP = r"(?:\w+\W+){{0,{n}}}"

#: term_id -> pattern. Case-insensitive. ONE HOME for the phrases; the table is the
#: other home for the term set (pinned by test).
TERM_PATTERNS: dict[str, re.Pattern[str]] = {
    term: re.compile(pattern, re.IGNORECASE)
    for term, pattern in {
        # \b first: "pseudohyperkalemia" is an artefact, not hyperkalemia.
        "hyperkalemia": r"\bhyperkala?emi(?:a|c)",
        "serum_potassium_increased":
            rf"{_SERUM_K}\W+{_GAP.format(n=4)}{_UP}\w*"
            rf"|{_UP}\w*\W+{_GAP.format(n=2)}{_SERUM_K}",
        "hypokalemia": r"\bhypokala?emi(?:a|c)",
        "serum_potassium_decreased":
            rf"{_SERUM_K}\W+{_GAP.format(n=4)}{_DOWN}\w*"
            rf"|{_DOWN}\w*\W+{_GAP.format(n=2)}{_SERUM_K}",
        "hyponatremia": r"\bhyponatra?emi(?:a|c)",
        "siadh": r"(?-i:\bSIADH\b)"
                 r"|syndrome\W+of\W+inappropriate\W+(?:secretion\W+of\W+)?"
                 r"anti-?diuretic\W+hormone",
        "acute_kidney_injury":
            r"\bacute\W+(?:kidney\W+injury|renal\W+(?:failure|injury))",
        "serum_creatinine_increased":
            rf"{_CREATININE}\W+{_GAP.format(n=6)}{_UP}\w*"
            rf"|{_UP}\w*\W+{_GAP.format(n=6)}{_CREATININE}",
        # "bleeding time(s)" is a platelet-function test, not bleeding (#304). The
        # possessive `\w*+` stops "bleedin" from backtracking past the refusal;
        # `[\s-]+`, not `\W+`, so "bleeding. Time to onset" is still bleeding.
        "bleeding": r"\bbleed\w*+(?![\s-]+times?\b)|\bha?emorrhag\w*",
        "inr_increased":
            rf"{_INR}\W+{_GAP.format(n=4)}(?:{_UP}|{_PROLONG})\w*"
            rf"|(?:{_UP}|{_PROLONG})\w*\W+{_GAP.format(n=3)}{_INR}",
        "neutropenia": r"\bneutropeni\w*",
        "agranulocytosis": r"\bagranulocyto\w*",
        "thrombocytopenia": r"\bthrombocytopeni\w*",
        # "platelet aggregation" is the antiplatelet mechanism, not a count.
        # The last form is direction-first without "count" (#341: "decreased
        # platelets", "decrease in platelets", "decreased blood platelets", "low
        # platelets"). PLURAL ONLY: in the corpus the singular after a direction
        # word names the mechanism ("decrease platelet aggregation / inhibition /
        # activity / adhesiveness"). No free word gap: "increased/decreased/abnormal
        # platelets" names no single direction. SPACES ONLY between its words, and
        # NO DOWN WORD RIGHT AFTER: in a list of "X decreased" items the direction
        # word before "platelets" belongs to the item before ("hemoglobin
        # decreased, platelets decreased"; "Neutrophils decreased Platelets
        # decreased", 14 corpus readings).
        # shortcut: "X decreased Platelets increased" would read as a decrease (0
        # in the corpus). Refusing an UP word after too loses 9 true "Decreased
        # platelets Increased bilirubin" rows; measure before changing it.
        # "below" is NOT a direction word (#345, decided): "platelet count falls
        # below 100,000" is mostly a stopping rule or a contraindication threshold.
        "platelet_count_decreased":
            rf"\bplatelets?(?!\W+aggregat)\W+{_GAP.format(n=3)}{_DOWN}\w*"
            rf"|{_DOWN}\w*\W+{_GAP.format(n=2)}platelet\W+counts?"
            rf"|{_DOWN}\w*\s+(?:(?:in|of|blood)\s+)?platelets\b(?!\W+aggregat)"
            rf"(?!\s+{_DOWN})",
    }.items()
}


#: term_id -> lower-case substrings, ONE OF WHICH EVERY MATCH OF THE TERM CONTAINS.
#: A prefilter only: a wording holding none of them cannot match, so its regex is
#: never run. Measured on partition 1: the regexes cost 63 of 83 s without it,
#: because Python's `re` tries every position of 168M characters per term.
#: A keyword that is NOT necessary would silently drop real mentions, so each is a
#: literal the pattern itself requires (pinned by `test_each_keyword_is_necessary`).
TERM_KEYWORDS: dict[str, tuple[str, ...]] = {
    "hyperkalemia": ("hyperkal",),
    "serum_potassium_increased": ("potassium",),
    "hypokalemia": ("hypokal",),
    "serum_potassium_decreased": ("potassium",),
    "hyponatremia": ("hyponatr",),
    "siadh": ("siadh", "diuretic"),
    "acute_kidney_injury": ("acute",),
    "serum_creatinine_increased": ("creatinine",),
    "bleeding": ("bleed", "emorrhag"),
    "inr_increased": ("inr", "normali", "prothrombin"),
    "neutropenia": ("neutropeni",),
    "agranulocytosis": ("agranulocyt",),
    "thrombocytopenia": ("thrombocytopeni",),
    "platelet_count_decreased": ("platelet",),
}


#: "non" right before a term negates it: "Non-Hemorrhagic Adverse Reactions",
#: "non-bleeding adverse events", "non-neutropenic patients", "non thrombocytopenic
#: purpura" (#304). `\b` takes the hyphen for a word start, so every term pattern
#: matched inside its own negation. MEASURED on the corpus: 607 readings, every one
#: a non-mention (445 "non-hemorrhagic", 78 "non-bleeding", 71 "non-neutropenic",
#: 13 "non-thrombocytopenic"); 538 of them read `causes`. The separators are one
#: whitespace, or a hyphen with at most one whitespace either side: that covers the
#: four the corpus holds ("-", " ", " -", "- ") and " - ". A word between
#: ("non-major bleeding") is not refused: that IS bleeding.
_NEGATED_BY_NON = re.compile(r"\bnon(?:\s?-\s?|\s)$", re.IGNORECASE)
#: How far back `_NEGATED_BY_NON` looks: "non" plus its longest separator.
_NON_REACH = len("non - ")


@functools.lru_cache(maxsize=1)
def sentence_starts(text: str) -> tuple[int, ...]:
    """The lab reader's sentence starts for one wording, sorted, first one 0.

    THE ONE HOME of the lab reader's sentences: `find_terms` matches inside them
    and `spl_lab_read.read_wording` takes each term's scope from them, so a scope
    always holds its term. An HTML entity's ";" ends no sentence ("Serum
    creatinine (&gt; 33% increase" is one table cell; the splitter's rule for
    every reader since #339). Cached for the wording in hand, because both callers
    ask about the same text in turn.
    """
    return tuple(scope_index(text)[1])


def find_terms(text: str) -> list[tuple[int, int, str]]:
    """Every `(char_start, char_end, term_id)` in `text`, in document order.

    One term's matches never overlap each other (`finditer`), but two DIFFERENT
    terms may cover overlapping text ("hyperkalemia" inside a sentence that also
    reads as "serum potassium increased"): each is its own mention, and
    `spl_lab_effect_occurrence`'s key includes `term_id` for exactly that.
    Offsets index `text` as given -- the caller passes the NORMALISED wording.

    Each pattern is run inside ONE SENTENCE at a time (`sentence_starts`, the
    same sentences `spl_lab_read` reads a role from). `finditer`'s `endpos` makes
    the sentence end the end of the text for the pattern, so "serum potassium
    measurements. Low potassium levels." is not one `serum_potassium_decreased`
    over "serum potassium measurements. Low" (#308).

    A match that "non" negates is dropped (`_NEGATED_BY_NON`). The look back is
    clipped at the sentence start to keep the rule above; no splitter rule today
    can put a sentence start between "non" and its separator, so the clip is a
    guard, not a tested path.
    """
    lower = text.lower()
    live = [(term, pattern) for term, pattern in TERM_PATTERNS.items()
            if any(k in lower for k in TERM_KEYWORDS[term])]
    if not live:
        return []           # most wordings: no sentence split is paid for
    starts = sentence_starts(text)
    sentences = list(zip(starts, [*starts[1:], len(text)]))
    return sorted((m.start(), m.end(), term)
                  for term, pattern in live
                  for s0, s1 in sentences
                  for m in pattern.finditer(text, s0, s1)
                  if not _NEGATED_BY_NON.search(
                      text, max(s0, m.start() - _NON_REACH), m.start()))
