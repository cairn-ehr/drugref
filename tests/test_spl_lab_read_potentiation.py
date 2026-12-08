"""The lab-effect ROLE reader: "potentiate" is a causal cue (#304).

Pure. "Simvastatin may potentiate the effect of coumarin anticoagulants and
increase the INR" names an effect the drug has (with a co-medication), and so does
"diuretics may potentiate hypokalemia" in a beta-agonist's label: the label's own
drug causes the hypokalaemia, which the partner makes worse. The reader had no
cue for the verb, so it declined both (`not_read`, `no_rule`). "potentiat..." is
now a causal cue (rule 7), except in "potentiated BY", which never counts: there
the term mostly follows "by" and potentiates the drug's action, so the sentence is
declined (`no_rule`). Nor does an active "potentiate" after the term in its
clause: there the term is the verb's SUBJECT and potentiates something else
(#352).

Every sentence here is a corpus sentence (the 14 openFDA partitions, 2026-08-22)
unless its comment says otherwise; the measurements are in PROJECT-NOTES § "Lab
effects: potentiation is a causal cue" and § "Lab effects: a term that
potentiates".

In its own file because `test_spl_lab_read.py` is past the 500-line aim.
"""
import pytest

from drugref.ingest import spl_lab_read as r
from tests.test_spl_lab_read import DIRECTIONS


@pytest.mark.parametrize("text", [
    # simvastatin (24 readings)
    "Clinical Impact: Simvastatin may potentiate the effect of coumarin "
    "anticoagulants and increase the INR.",
    # fenofibrate (58 readings)
    "5.6 Coumarin Anticoagulants Caution should be exercised when coumarin "
    "anticoagulants are given in conjunction with fenofibrate because of the "
    "potentiation of coumarin-type anticoagulant effects in prolonging the "
    "International Normalized Ratio.",
    # a beta-agonist's label (26 readings)
    "Xanthine derivatives, steroids, diuretics, or non-potassium sparing diuretics "
    "may potentiate hypokalemia or ECG changes.",
    # an SSRI's label (152 readings)
    "Although these studies focused on upper gastrointestinal bleeding, there is "
    "reason to believe that bleeding at other sites may be similarly potentiated.",
])
def test_304_potentiation_is_a_causal_cue(text):
    readings = r.read_wording(text, directions=DIRECTIONS)
    assert readings
    assert {(x.role_read, x.role_rule) for x in readings} == {
        ("causes", "causes.verb")}


def test_304_potentiated_by_the_term_is_no_effect():
    # mecamylamine (3 readings): hemorrhage potentiates the DRUG's action, so the
    # sentence says nothing the drug does to bleeding. Still declined.
    (reading,) = r.read_wording(
        "The action of Mecamylamine HCl may be potentiated by excessive heat, "
        "fever, infection, hemorrhage, pregnancy, anesthesia, surgery.",
        directions=DIRECTIONS)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


ORITAVANCIN = (
    "5.5 Potential Risk of Bleeding with Concomitant Use of Warfarin ORBACTIV has "
    "been shown to artificially prolong prothrombin time (PT) and international "
    "normalized ratio (INR) for up to 12 hours, making the monitoring of the "
    "anticoagulation effect of warfarin unreliable up to 12 hours after a dose.")


def test_304_artificially_before_the_term_is_assay_interference():
    # oritavancin (6 readings): the drug prolongs the TEST, not the clotting,
    # without saying "false". The heading's "Risk of Bleeding" is a real risk
    # (warfarin's monitoring is unreliable), far from the cue: it keeps its reading.
    bleeding, inr = r.read_wording(ORITAVANCIN, directions=DIRECTIONS)
    assert (inr.term_id, inr.role_read, inr.role_rule) == (
        "inr_increased", "interferes", "interferes.assay")
    assert (bleeding.term_id, bleeding.role_read) == ("bleeding", "monitoring")


@pytest.mark.parametrize("denial", [
    "does not",               # dalbavancin (8 readings), the corpus form
    # made up (PR #351 review): the same denial spelled any other way
    "does not  ",             # two spaces
    "does not\n",             # a line break
    "doesn't",
    "never",
    "does not appear to",
])
def test_304_not_artificially_is_no_interference(denial):
    # The label says the drug does NOT interfere, so rule 2 must not read it.
    (reading,) = r.read_wording(
        f"Dalbavancin at therapeutic concentrations {denial} artificially prolong "
        "prothrombin time (PT) or activated partial thromboplastin time (aPTT).",
        directions=DIRECTIONS)
    assert reading.role_read != "interferes"


def test_304_artificially_reaches_only_the_term_right_after_it():
    # made up (PR #351 review): a term LATER in the sentence than the cue is
    # not what the drug changes in the test, so the cue does not reach it.
    inr, bleeding = r.read_wording(
        "Drug X has been shown to artificially prolong prothrombin time (PT), and "
        "patients on warfarin may develop bleeding.", directions=DIRECTIONS)
    assert (inr.term_id, inr.role_read) == ("inr_increased", "interferes")
    assert (bleeding.term_id, bleeding.role_read, bleeding.role_rule) == (
        "bleeding", "causes", "causes.verb")


@pytest.mark.parametrize("verb", ["believe", "expect", "suspect"])
def test_304_no_reason_to_believe_declines_the_sentence(verb):
    # an SSRI label's variant (16 readings, all "believe"; owner ruling
    # 2026-12-07): the label says it has NO reason to believe the effect, so the
    # reader declines every term of the sentence rather than read the bleeding it
    # names. "expect" and "suspect" are made up: the same disowning.
    readings = r.read_wording(
        "Although these studies focused on upper gastrointestinal bleeding, there "
        f"is no reason to {verb} that bleeding at other sites may be similarly "
        "potentiated.", directions=DIRECTIONS)
    assert len(readings) == 2
    assert {(x.role_read, x.not_read_reason) for x in readings} == {
        ("not_read", "negated")}


def test_304_a_not_elsewhere_does_not_disown_reason_to_believe():
    # made up (PR #351 review): the "not" of another clause is not the label
    # disowning the claim. Only "NO reason to believe" declines.
    (reading,) = r.read_wording(
        "Although not studied, there is reason to believe that bleeding may be "
        "potentiated.", directions=DIRECTIONS)
    assert (reading.role_read, reading.role_rule) == ("causes", "causes.verb")


@pytest.mark.parametrize("text", [
    # Written for the test: the term is taken as the SUBJECT of an active
    # "potentiate", a condition the patient brings, not the drug's effect.
    # #352's two sentences:
    "Hypokalemia may potentiate the effects of neuromuscular blocking agents.",
    "Hyperkalemia may potentiate the effect of the drug.",
    # the other active forms, "potentiates" and "potentiating":
    "Hypokalemia, which potentiates the effects of the drug, should be avoided.",
    "Hypokalemia is a risk factor, potentiating the effects of digoxin.",
    # not the text's first sentence: `_causal` takes offsets in the SENTENCE
    "Use with care in renal impairment. Hypokalemia may potentiate the effects "
    "of neuromuscular blocking agents.",
])
def test_352_a_term_that_potentiates_is_no_effect(text):
    (reading,) = r.read_wording(text, directions=DIRECTIONS)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


@pytest.mark.parametrize("text", [
    # written for the test: another causal cue in the sentence still counts
    "Drug X causes hypokalemia, which may potentiate the effects of digoxin.",
    # written for the test: "potentiate" in ANOTHER clause, after a ";"
    "Hypokalemia is common; diuretics may potentiate it.",
])
def test_352_only_the_potentiate_cue_after_the_term_is_refused(text):
    (reading,) = r.read_wording(text, directions=DIRECTIONS)
    assert (reading.role_read, reading.role_rule) == ("causes", "causes.verb")
