"""The lab-effect CO-MEDICATION reader: a partner named in a heading (#304 item 1).

Pure. Drug-interaction sections lead a paragraph with the partner and a colon:
"Corticosteroids, ACTH: Intensified electrolyte depletion, particularly
hypokalemia, may occur." There is no co-administration cue, so the reader found
no co-medication. Now, when no cue names one, the drugs and classes in the text
before the sentence's first colon are read the same way as the text after a cue.
The cue still wins, so the heading only ever fills a reading that had none.

Only a SHORT, verb-free heading counts (`spl_lab_comed._is_heading`): measured on
the corpus, a long colon lead-in is mostly an adverse-reaction list naming the
label's own drug ("Voluntary reports of adverse reactions temporally associated
with fluoxetine ...:"), and a lab-test heading names an analyte the registry also
holds as a drug ("Serum Potassium:").

Every sentence here is shortened from a row of the tuning round's precision
sample (`--seed 304`) unless its comment says otherwise; the measurement is in
PROJECT-NOTES § "Lab effects: a co-medication in a heading".

In its own file because `test_spl_lab_read.py` is past the 500-line aim.
"""
import pytest

from drugref.ingest import spl_lab_read as r
from drugref.ingest import spl_match
from tests.test_spl_lab_read import DIRECTIONS

WARFARIN, LISINOPRIL, ASPIRIN, ANGIOTENSIN, POTASSIUM = (
    "u-warfarin", "u-lisinopril", "u-aspirin", "u-angiotensin-ii", "u-potassium")
CORTICOSTEROID, LMWH = "c-corticosteroid", "c-lmwh"
VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_MOIETY, key=name, display=name,
                    moiety_uuid=uuid)
    for name, uuid in (("warfarin", WARFARIN), ("lisinopril", LISINOPRIL),
                       ("aspirin", ASPIRIN), ("angiotensin II", ANGIOTENSIN),
                       ("potassium", POTASSIUM))])
CLASS_VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_CLASS, key=key, display=key, class_uuid=uuid)
    for key, uuid in (("corticosteroids", CORTICOSTEROID),
                      ("low molecular weight heparin", LMWH))])


def _co(text, own=frozenset()):
    """The co-medication (drug or class) of the wording's LAST reading (the
    spironolactone heading names "hyperkalemia" too)."""
    reading = r.read_wording(text, directions=DIRECTIONS, vocab=VOCAB,
                             class_vocab=CLASS_VOCAB, own_moieties=own)[-1]
    return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid


@pytest.mark.parametrize("text, expected", [
    # spironolactone: a class heading, no cue at all
    ("Corticosteroids, ACTH: Intensified electrolyte depletion, particularly "
     "hypokalemia, may occur.", CORTICOSTEROID),
    # fluoxetine: the earliest name in the heading wins; the bracket's words do
    # not count toward the length bound
    ("Drugs that Interfere with Hemostasis (e.g., NSAIDs, Aspirin, Warfarin): May "
     "potentiate the risk of bleeding (7.6)", ASPIRIN),
    # argatroban: a bullet and a cue with no partner after it ("Concomitant use
    # results in") fall back to the heading
    ("• Warfarin: Concomitant use results in increased prolongation of PT and "
     "INR. ( 7.2 )", WARFARIN),
    # constructed: a section number does not count toward the bound, and
    # "angiotensin II" before "antagonists" is a class phrase, not the drug
    # (5 words without "7.3", 7 with it)
    ("7.3 Angiotensin II receptor antagonists, corticosteroids: Monitor for "
     "hypokalemia.", CORTICOSTEROID),
])
def test_a_partner_named_in_a_heading_is_the_co_medication(text, expected):
    assert _co(text) == expected


def test_a_cued_partner_beats_the_heading():
    """Constructed: the heading fills only a reading the cue left empty."""
    assert _co("Warfarin: Hyperkalemia may occur in patients receiving "
               "lisinopril.") == LISINOPRIL


def test_the_labels_own_drug_in_a_heading_is_no_co_medication():
    """Constructed: a W&P heading names the label's own drug."""
    assert _co("Lisinopril: Hyperkalemia may occur.", frozenset({LISINOPRIL})) is None


@pytest.mark.parametrize("text", [
    # spironolactone (the sample row): 13 words outside the bracket, past the bound
    "Angiotensin II antagonists, aldosterone blockers, heparin, low molecular "
    "weight heparin, and other drugs known to cause hyperkalemia: Concomitant "
    "administration may lead to severe hyperkalemia.",
    # constructed: a verb-free heading past the bound (8 words)
    "Warfarin, heparin, clopidogrel, ticlopidine, dipyridamole, or prasugrel: "
    "Monitor for bleeding.",
    # an adverse-reaction lead-in naming the label's drug: a verb word
    "Other reactions reported with warfarin: bleeding.",
    # a lab-test heading names the analyte, not a partner (glued section titles,
    # as "Clinical Laboratory Test Findings Serum Potassium:" in the corpus)
    "Clinical Laboratory Test Findings Potassium: Hyperkalemia occurred in 2% of "
    "patients.",
])
def test_a_long_verbal_or_lab_heading_is_no_heading(text):
    assert _co(text) is None


@pytest.mark.parametrize("text", [
    # constructed: a colon AFTER the term heads nothing before it
    "Hyperkalemia may occur with these: warfarin.",
    # constructed: a heading in the sentence before is not this sentence's
    "Warfarin: see below. Hyperkalemia may occur.",
    # constructed: an uncued name between the heading and the term is the
    # sentence's subject, not a partner (only the heading is read)
    "Pregnancy: Warfarin may cause bleeding.",
])
def test_only_the_sentences_own_heading_is_read(text):
    assert _co(text) is None


def test_a_table_reads_no_heading_co_medication():
    """No co-medication is read from a table (#304), heading or not."""
    assert _co("<table><tr><td>Warfarin: bleeding</td><td>5</td></tr></table>") is None
