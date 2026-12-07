"""The lab-effect ROLE reader: a negation in ANOTHER bracket declines nothing (#304).

Pure. Rule 5 (`_NEGATED`) was searched over the whole sentence, so one hedge in
brackets -- "(not associated with NMS)", "(but not necessarily causally)", "(with
or without associated infection)" -- declined every term of a long list. A
negation inside a bracket that does not hold the term now says nothing about the
term; a negation outside every bracket, or inside the term's own bracket, still
declines it.

Every sentence here is a corpus sentence (the 14 openFDA partitions, 2026-08-22)
unless its comment says otherwise; the measurement is in PROJECT-NOTES § "Lab
effects: negation in another bracket".

In its own file because `test_spl_lab_read.py` is past the 500-line aim.
"""
import pytest

from drugref.ingest import spl_lab_read as r
from tests.test_spl_lab_read_counting import DIRECTIONS as BASE_DIRECTIONS

DIRECTIONS = {**BASE_DIRECTIONS, "agranulocytosis": "low", "siadh": "low"}

QUETIAPINE = (
    "Adverse Reactions in clinical trials with quetiapine and not listed elsewhere "
    "in the label: The following adverse reactions have also been reported with "
    "quetiapine: nightmares, hypersensitivity, and elevations in serum creatine "
    "phosphokinase (not associated with NMS), galactorrhea, bradycardia (which may "
    "occur at or near initiation of treatment and be associated with hypotension "
    "and/ or syncope) decreased platelets, somnambulism (and other related events), "
    "elevations in gamma-GT levels,hypothermia, dyspnea, eosinophilia, urinary "
    "retention, intestinal obstruction and priapism. ")
OLANZAPINE = (
    "Adverse reactions reported since market introduction that were temporally "
    "(but not necessarily causally) related to Olanzapine therapy include the "
    "following: allergic reaction (e.g., anaphylactoid reaction, angioedema, "
    "pruritus or urticaria), hepatitis, jaundice, neutropenia, pancreatitis, "
    "priapism. ")
MIRTAZAPINE = (
    "5.2 Agranulocytosis In premarketing clinical trials, 2 (1 with Sjögren’s "
    "Syndrome) out of 2796 patients treated with mirtazapine developed "
    "agranulocytosis [absolute neutrophil count (ANC) < 500/mm 3 with associated "
    "signs and symptoms, e.g., fever, infection, etc.] and a third patient "
    "developed severe neutropenia (ANC < 500/mm 3 without any associated "
    "symptoms). ")


def _read(text, term):
    found = [x for x in r.read_wording(text, directions=DIRECTIONS)
             if x.term_id == term]
    assert found, f"{term} not found"
    return found


@pytest.mark.parametrize("text, term", [
    (QUETIAPINE, "platelet_count_decreased"),
    (OLANZAPINE, "neutropenia"),           # shortened: the list's middle cut
    (MIRTAZAPINE, "neutropenia"),
    (MIRTAZAPINE, "agranulocytosis"),
    ("Hyperkalemia is more likely to occur in patients with renal impairment, "
     "diabetes (even without evidence of renal impairment), or elderly or severely "
     "ill patients. ", "hyperkalemia"),
    # square brackets are set aside like round ones (written for the test)
    ("Rash [not associated with NMS], neutropenia and fever were reported. ",
     "neutropenia"),
    # a closer pairs with the last opener of either kind (written for the test)
    ("Rash (not associated with NMS], neutropenia and fever were reported. ",
     "neutropenia"),
    # the term in an outer bracket, the negation in an inner one beside it: the
    # inner pair is recorded too (written for the test)
    ("Rash was seen (neutropenia, fever [not associated with NMS]). ", "neutropenia"),
])
def test_304_a_negation_in_another_bracket_declines_nothing(text, term):
    assert all(x.not_read_reason != "negated" for x in _read(text, term))
    assert all(x.role_read == "causes" for x in _read(text, term))


@pytest.mark.parametrize("text", [
    # outside every bracket (written for the test)
    "No cases of neutropenia (with fever) were reported. ",
    # inside the term's own bracket (written for the test)
    "Liver injury was seen (no cases of neutropenia were reported). ",
    # the term in a bracket, the negation outside it: the bracket is part of the
    # term's clause (written for the test)
    "No cases (including neutropenia) were reported. ",
    # the term in an inner bracket, the negation in the outer one around it
    # (written for the test)
    "Liver injury was seen [not associated with sepsis (or neutropenia)]. ",
    # the term's own bracket in a LATER sentence: the term's offset is counted from
    # its own sentence, not from the start of the wording (written for the test)
    "Liver injury was seen in many patients during the first month of therapy. "
    "Rash was seen (neutropenia was not reported). ",
    # a set-aside match must not swallow the real negation after it: each match is
    # tried from its own negation word (written for the test)
    "Rash (not serious) without evidence of neutropenia was seen. ",
    # a closer with no opener ("1)") makes no pair and raises nothing (written for
    # the test)
    "1) No cases of neutropenia were reported. ",
    # the negation word outside every bracket, its cue after one: only where the
    # negation WORD sits counts (written for the test)
    "Neutropenia was not (to our knowledge) reported. ",
])
def test_304_a_negation_that_reaches_the_term_still_declines(text):
    (reading,) = _read(text, "neutropenia")
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "negated")


def test_304_setting_a_bracket_aside_invents_no_negation():
    """Blanking the bracket was measured first and declined 6 corpus readings of this
    sentence (it recurs across labels): with the bracket gone, "without hemodynamic
    compromise. ... The results" came within `_NEGATED`'s three-word reach. The rule
    now only removes declines."""
    text = ("GUSTO moderate bleeding was defined as bleeding requiring transfusion of "
            "whole blood or packed red blood cells without hemodynamic compromise. "
            "(GUSTO: Global Utilization of Streptokinase and Tissue Plasminogen "
            "Activator for Occluded Arteries.) The results for the bleeding endpoints "
            "in the post-MI or PAD patients without a history of stroke or TIA are "
            "shown in Table 1. ")
    assert all(x.not_read_reason != "negated" for x in _read(text, "bleeding"))


def test_304_an_unclosed_bracket_hides_no_negation():
    """Only a CLOSED bracket is set aside: "(" with no ")" in the sentence keeps the
    old whole-sentence reach, the safe direction (written for the test)."""
    (reading,) = _read("Rash (not associated with fever, neutropenia. ",
                       "neutropenia")
    assert reading.not_read_reason == "negated"
