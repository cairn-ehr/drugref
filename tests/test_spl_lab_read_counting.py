"""The lab-effect ROLE reader: a COUNT of patients with a term is a claim (#342).

Pure. "The percent of patients with hyperkalemia was 18.6%" states how often the
effect was seen with the drug. Rule 8 read "patients with <term>" as a condition
the patient brings (`not_an_effect.precondition`), which took the reading out of
the read view: the harm direction. A counting noun before "of patients with" is
now a causal cue, like "incidence" (rule 7, which runs before rule 8).

Every sentence here is a corpus sentence (the 14 openFDA partitions, 2026-08-22)
unless its comment says otherwise; the measurement is in PROJECT-NOTES § "Lab
effects: counted patients".

In its own file because `test_spl_lab_read.py` is past the 500-line aim.
"""
import pytest

from drugref.ingest import spl_lab_read as r
from tests.test_spl_lab_read import DIRECTIONS as BASE_DIRECTIONS

DIRECTIONS = {**BASE_DIRECTIONS, "platelet_count_decreased": "low",
              "serum_creatinine_increased": "high"}


def _one(text):
    readings = r.read_wording(text, directions=DIRECTIONS)
    assert len(readings) == 1, readings
    return readings[0]


@pytest.mark.parametrize("text", [
    # irbesartan (18 readings)
    "In IDNT, the percent of patients with hyperkalemia (>6 mEq/L) was 18.6% in "
    "the irbesartan group versus 6.0% in the placebo group.",
    # 69 readings
    "Tables 5 to 7 show the number of patients with hypokalemia and clinically "
    "significant changes in renal and liver function tests in three randomized, "
    "comparative multicenter studies.",
    # tirofiban (10 readings), the term form #341 added
    "The percentage of patients with a decrease of platelets to < 90,000/mm 3 was "
    "1.5%, compared with 0.6% in the patients who received heparin alone.",
    # abciximab
    "Among patients treated with Abciximab plus low-dose heparin, the proportion "
    "of patients with any thrombocytopenia ranged from 2.5 to 3.0%.",
    # deferasirox (122 readings): "(%)" sits between the noun and "of", and the
    # cue reaches the term across the patients' own disease ("with NTDT")
    "The number (%) of patients with NTDT with increase in serum creatinine in "
    "Study 5 and Study 6 are presented in Table 4 below.",
    # a flattened table title (abciximab; shortened, because the full title opens
    # with "NON-CABG BLEEDING", a second reading)
    "Table 4 Number of Patients with Bleeds (%)",
])
def test_342_a_count_of_patients_with_the_term_is_a_claim(text):
    """HARM DIRECTION: read as a precondition, each of these left the read view."""
    reading = _one(text)
    assert (reading.role_read, reading.role_rule) == ("causes", "causes.verb")


def test_342_a_plural_counting_noun_is_a_cue_too():
    """The corpus's one plural (clopidogrel). "were similar" makes this a neutral
    report, not a claim of harm; `causes` is the SAFE misreading here, because the
    reading stays in the read view and no machine reading is ever confirmed."""
    first, second = r.read_wording(
        "In CURE, the numbers of patients with thrombocytopenia (19 clopidogrel "
        "bisulfate + aspirin vs. 24 placebo + aspirin) or neutropenia (3 vs. 3) "
        "were similar.", directions=DIRECTIONS)
    assert first.role_rule == second.role_rule == "causes.verb"


@pytest.mark.parametrize("text", [
    # "N% of patients with" is NOT a counting noun: the corpus holds true
    # preconditions under it (pacritinib, 2 readings; shortened here, because the
    # full sentence opens with "worsening thrombocytopenia", a second reading)
    "Dosing was reduced in 2% of patients with pre-existing severe "
    "thrombocytopenia (platelet count <50 x 10 9 /L).",
    # the words must be adjacent: a comma between "number of patients" and
    # "patients with" breaks the cue (written for the test)
    "Use with caution in a small number of patients, and in patients with "
    "hyperkalemia.",
])
def test_342_a_true_precondition_stays_a_precondition(text):
    assert _one(text).role_rule == "not_an_effect.precondition"


def test_342_a_negated_count_is_still_declined():
    """Rule 5 runs before rule 7, so the new cue cannot turn a negated report into
    a claim (written for the test)."""
    reading = _one("No difference was observed in the number of patients with "
                   "hyperkalemia.")
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "negated")


def test_342_without_is_not_with():
    """The trailing word boundary keeps "patients without <term>" out of the cue
    (written for the test)."""
    reading = _one("The number of patients without hyperkalemia was 50.")
    assert reading.role_rule != "causes.verb"


def test_342_known_limit_the_cue_reaches_the_whole_sentence():
    """KNOWN LIMIT, pinned: like every `_CAUSES` cue, rule 7 searches the whole
    sentence, so a subgroup term ("higher in patients with thrombocytopenia")
    reads as a claim too. The safe direction: the reading stays in the read view
    and is never confirmed by machine. Making cues term-local is a design change,
    not part of #342 (written for the test)."""
    readings = r.read_wording(
        "The percentage of patients with hyperkalemia was higher in patients "
        "with thrombocytopenia.", directions=DIRECTIONS)
    assert [x.role_rule for x in readings] == ["causes.verb", "causes.verb"]
