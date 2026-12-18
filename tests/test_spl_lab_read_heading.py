"""The lab-effect CO-MEDICATION reader: a partner named in a heading (#304 item 1).

Pure. Drug-interaction sections lead a paragraph with the partner and a colon:
"Corticosteroids, ACTH: Intensified electrolyte depletion, particularly
hypokalemia, may occur." There is no co-administration cue, so the reader found
no co-medication. Now, when no cue names one, the drugs and classes in the text
before the sentence's first colon are read the same way as the text after a cue.
The cue still wins, so the heading only ever fills a reading that had none.

Only a SHORT, verb-free heading counts (`spl_lab_comed._heading_end`), or a
partner list ending in ", and other drugs ...": measured on the corpus, a long
colon lead-in is mostly an adverse-reaction list naming the label's own drug
("Voluntary reports of adverse reactions temporally associated with fluoxetine
...:"), and a lab-test heading names an analyte the registry also holds as a drug
("Serum Potassium:").

A sentence is shortened from a row of the tuning round's precision sample
(`--seed 304`), or from a corpus heading of the measurement, or constructed, as
its comment says; the measurement is in PROJECT-NOTES § "Lab effects: a
co-medication in a heading".

In its own file because `test_spl_lab_read.py` is past the 500-line aim.
"""
import pytest

from drugref.ingest import spl_lab_read as r
from drugref.ingest import spl_match
from tests.test_spl_lab_read import DIRECTIONS

WARFARIN, LISINOPRIL, ASPIRIN, ANGIOTENSIN, POTASSIUM, ALDOSTERONE = (
    "u-warfarin", "u-lisinopril", "u-aspirin", "u-angiotensin-ii", "u-potassium",
    "u-aldosterone")
CORTICOSTEROID, LMWH, GLP1 = "c-corticosteroid", "c-lmwh", "c-glp1"
VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_MOIETY, key=name, display=name,
                    moiety_uuid=uuid)
    for name, uuid in (("warfarin", WARFARIN), ("lisinopril", LISINOPRIL),
                       ("aspirin", ASPIRIN), ("angiotensin II", ANGIOTENSIN),
                       ("potassium", POTASSIUM), ("aldosterone", ALDOSTERONE))])
CLASS_VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_CLASS, key=key, display=key, class_uuid=uuid)
    for key, uuid in (("corticosteroids", CORTICOSTEROID),
                      ("low molecular weight heparin", LMWH),
                      ("glucagon-like peptide-1 receptor agonists", GLP1))])


#: `term_id -> ` its analyte's name (#355), as the run reads it from `lab_analyte`.
ANALYTES = {"hyperkalemia": "potassium", "hypokalemia": "potassium",
            "bleeding": "haemoglobin"}


def _co(text, own=frozenset()):
    """The co-medication (drug or class) of the wording's LAST reading (the
    spironolactone heading names "hyperkalemia" too)."""
    reading = r.read_wording(text, directions=DIRECTIONS, vocab=VOCAB,
                             class_vocab=CLASS_VOCAB, own_moieties=own,
                             analytes=ANALYTES)[-1]
    return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid


@pytest.mark.parametrize("text, expected", [
    # spironolactone: a class heading, no cue at all
    ("Corticosteroids, ACTH: Intensified electrolyte depletion, particularly "
     "hypokalemia, may occur.", CORTICOSTEROID),
    # fluoxetine: the earliest name in the heading wins; the bracket's words do
    # not count toward the length bound
    ("Drugs that Interfere with Hemostasis (e.g., NSAIDs, Aspirin, Warfarin): May "
     "potentiate the risk of bleeding (7.6)", ASPIRIN),
    # constructed on the corpus's commonest heading ("Warfarin", argatroban's
    # wording): the bullet is no word, and "Concomitant use results in" is no
    # cue (neither "of" nor "with" follows)
    ("• Warfarin: Concomitant use results in increased prolongation of PT and "
     "INR. ( 7.2 )", WARFARIN),
    # constructed: a section number does not count toward the bound, and
    # "angiotensin II" before "receptor" heads a class phrase, not the drug
    # (5 words without "7.3", 7 with it)
    ("7.3 Angiotensin II receptor antagonists, corticosteroids: Monitor for "
     "hypokalemia.", CORTICOSTEROID),
    # constructed: before a bullet's section number the sentence starts at the
    # number, which is stripped (7 words with "7.3", 5 without)
    ("• 7.3 Warfarin, heparin, aspirin, clopidogrel, prasugrel: Monitor for "
     "bleeding.", WARFARIN),
    # constructed: a ratio colon is skipped and the search goes on to the
    # heading colon after it
    ("Dose ratio 1:1, aspirin: Hyperkalemia.", ASPIRIN),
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
    # constructed: a verb-free heading one word past the bound (7 words)
    "Warfarin, heparin, clopidogrel, ticlopidine, dipyridamole, or prasugrel: "
    "Monitor for bleeding.",
    # constructed after the unbounded cut's adverse-reaction lead-ins, naming
    # the label's drug: a verb word
    "Other reactions reported with warfarin: bleeding.",
    # a lab-test heading names the analyte, not a partner (glued section titles,
    # as "Clinical Laboratory Test Findings Serum Potassium:" in the corpus)
    "Clinical Laboratory Test Findings Potassium: Hyperkalemia occurred in 2% of "
    "patients.",
    # constructed: the word list is searched inside brackets too ("including")
    "Warfarin (including aspirin): Hyperkalemia.",
])
def test_a_long_verbal_or_lab_heading_is_no_heading(text):
    assert _co(text) is None


@pytest.mark.parametrize("text", [
    # constructed: a colon AFTER the term (also rejected by "may")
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
    """Constructed: no co-medication is read from a table (#304), heading or not."""
    assert _co("<table><tr><td>Warfarin: bleeding</td><td>5</td></tr></table>") is None


def test_a_cue_naming_no_partner_falls_back_to_the_heading():
    """Constructed: a cue is found but nothing after it is a drug or class, so
    the heading is read (a cue that names nobody must not block it)."""
    assert _co("Warfarin: Hyperkalemia may occur in patients receiving other "
               "drugs.") == WARFARIN


def test_a_six_word_heading_is_a_heading():
    """Constructed: the bound sits exactly at 6 words (the 7-word list of
    `test_a_long_verbal_or_lab_heading_is_no_heading` is the other side of it)."""
    assert _co("Warfarin, heparin, clopidogrel, ticlopidine, aspirin, prasugrel: "
               "Monitor for bleeding.") == WARFARIN


@pytest.mark.parametrize("text", [
    # constructed: a colon AFTER the term ends a verb-free lead-in but heads
    # nothing (only the colon's position rejects it)
    "Hyperkalemia with warfarin: see section 7.",
    # constructed: a ratio or clock colon is no heading colon
    "Warfarin 1:1 dosing, hyperkalemia may occur.",
    "Patients given warfarin at 8:00 am developed hyperkalemia.",
    # constructed: a heading with a bracket left open (the colon is inside it)
    # is no heading
    "Warfarin (see 7.2: Anticoagulants) and hyperkalemia.",
    # a corpus lab-test heading of the measurement ("Serum Potassium:"), the
    # analyte
    "Serum Potassium: Hyperkalemia occurred in 2% of patients.",
])
def test_a_colon_that_heads_nothing_reads_no_partner(text):
    assert _co(text) is None


def test_an_ambiguous_name_in_a_heading_is_skipped():
    """Constructed: a name two drugs (or two classes) share is unresolved, so the
    next name is the partner, never "pick the first" (the matcher's rule)."""
    vocab = spl_match.build_vocabulary([
        spl_match.Entry(kind=spl_match.KIND_MOIETY, key=key, display=key,
                        moiety_uuid=uuid)
        for key, uuid in (("heparin", "u-h1"), ("heparin", "u-h2"),
                          ("warfarin", WARFARIN))])
    classes = spl_match.build_vocabulary([
        spl_match.Entry(kind=spl_match.KIND_CLASS, key=key, display=key,
                        class_uuid=uuid)
        for key, uuid in (("anticoagulants", "c-a1"), ("anticoagulants", "c-a2"),
                          ("corticosteroids", CORTICOSTEROID))])

    def co(text):
        reading = r.read_wording(text, directions=DIRECTIONS, vocab=vocab,
                                 class_vocab=classes)[-1]
        return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid

    assert co("Heparin, warfarin: Monitor for bleeding.") == WARFARIN
    assert co("Anticoagulants, corticosteroids: Monitor for bleeding.") == CORTICOSTEROID


@pytest.mark.parametrize("text, expected", [
    # spironolactone (the sample row 48): a partner list ending in ", and other
    # drugs known to cause ...". The tail is dropped, so neither its verb word
    # ("cause") nor the list's 10 words reject it. "Angiotensin II" heads a
    # class phrase and "aldosterone" one ("blockers"), so LMWH is the earliest.
    ("Angiotensin II antagonists, aldosterone blockers, heparin, low molecular "
     "weight heparin, and other drugs known to cause hyperkalemia: Concomitant "
     "administration may lead to severe hyperkalemia.", LMWH),
    # a corpus heading of the measurement: ", or other ... drugs" (9 words)
    ("NSAIDs, Aspirin, or Other Drugs Affecting Coagulation or Bleeding: "
     "Hyperkalemia.", ASPIRIN),
])
def test_a_partner_list_ending_in_other_drugs_is_a_heading(text, expected):
    assert _co(text) == expected


@pytest.mark.parametrize("text", [
    # constructed after the corpus's "The known effects of indomethacin and other
    # drugs of this class on the human fetus ... include:" (45 readings in the
    # measurement): no comma before "and other", so it is no list's tail
    "Effects of warfarin and other drugs of this class on the fetus: "
    "hypokalemia.",
    # constructed: the verb words are still searched in the list before the tail
    "Warfarin was given, and other drugs known to cause bleeding: Hyperkalemia.",
    # the issue's sentence (#360 item 1, owner's ruling 2026-12-17): no verb word is
    # listed for "took", but a list item of 6 words is a clause, not a name
    "Patients in the trial took warfarin, aspirin, and other drugs: Hyperkalemia.",
    # constructed: the clause may be any item, not only the first
    "Warfarin, patients in the trial took aspirin, and other drugs: Hyperkalemia.",
])
def test_an_other_drugs_tail_without_a_list_is_no_heading(text):
    assert _co(text) is None


@pytest.mark.parametrize("text, expected", [
    # celecoxib (corpus): the section title is glued to the heading, which is 5
    # words without it and 7 with "DRUG INTERACTIONS"
    ("7 DRUG INTERACTIONS Drugs that Interfere with Hemostasis (e.g., warfarin, "
     "aspirin, SSRIs/SNRIs): Monitor patients for bleeding.", WARFARIN),
    # benazepril/hydrochlorothiazide (corpus): no section number
    ("Drug Interactions Potassium Supplements and Potassium-Sparing Diuretics: "
     "Hyperkalemia may result.", POTASSIUM),
])
def test_a_glued_drug_interactions_title_does_not_count(text, expected):
    assert _co(text) == expected


def test_a_drug_interactions_title_is_stripped_only_at_the_start():
    """Constructed: in the middle of a lead-in its words count (8 words; 6 if
    they were stripped anywhere)."""
    assert _co("Notes on drug interactions warfarin aspirin heparin clopidogrel: "
               "hyperkalemia.") is None


def test_a_drug_before_system_and_a_class_head_is_no_partner():
    """Corpus (6 readings read the drug aldosterone): "Renin-angiotensin-
    aldosterone system inhibitors" names a class, so "aldosterone" is skipped
    as the head of a class phrase even with "system" between."""
    assert _co("Renin-angiotensin-aldosterone system inhibitors: Monitor for "
               "hyperkalemia (7.2)") is None


def test_a_name_in_the_other_drugs_tail_is_no_partner():
    """Constructed (PR #359 review): the tail is not searched for verb words, so
    no name is read from it either; here it describes the other drugs. The
    label's own drug is the only name before the tail."""
    assert _co("Lisinopril, and other drugs that interact with warfarin: "
               "Hyperkalemia.", own=frozenset({LISINOPRIL})) is None


def test_a_five_word_list_item_is_still_a_name():
    """Constructed: a 5-word class phrase ("serotonin and norepinephrine reuptake
    inhibitors") stays inside the item cap (#360 item 1), and a bracket in an item is
    not counted."""
    assert _co("Serotonin and norepinephrine reuptake inhibitors (e.g., duloxetine, "
               "venlafaxine), warfarin, and other drugs: Hyperkalemia.") == WARFARIN


def test_389_a_list_item_that_is_a_class_name_is_exempt_from_the_cap():
    """The issue's heading (owner's ruling 2026-12-18): "glucagon-like peptide-1
    receptor agonists" is 6 words, as hyphens split, but the whole item is a class
    name, so it is no clause and the heading is read."""
    assert _co("Glucagon-like peptide-1 receptor agonists, warfarin, and other drugs: "
               "Hyperkalemia.") == GLP1


def test_389_a_class_name_inside_a_longer_item_is_still_capped():
    """Constructed: only an item that is a class name WHOLE is exempt; with a word
    before it the item is a clause again (7 words)."""
    assert _co("Patients taking glucagon-like peptide-1 receptor agonists, warfarin, "
               "and other drugs: Hyperkalemia.") is None


#: Constructed: 7 words, one past the bound, so only a tail lets it in.
_SEVEN = "Warfarin, heparin, clopidogrel, ticlopidine, dipyridamole, prasugrel, "


@pytest.mark.parametrize("tail", [
    "and other serotonergic drugs",
    # a hyphenated modifier ("QT-prolonging", "potassium-sparing")
    "and other QT-prolonging drugs",
    "and other anticoagulant or antiplatelet drugs",
    "and other agents",
    "or other medications",
    "and other medicines",
    # a line break inside the tail does not hide it
    "and other drugs known to\ncause bleeding",
])
def test_an_other_drugs_tail_takes_modifiers_and_other_nouns(tail):
    assert _co(_SEVEN + tail + ": Hyperkalemia.") == WARFARIN


@pytest.mark.parametrize("text", [
    # #355, the issue's sentence: the heading names the term's own ANALYTE, so
    # the reading said "hyperkalemia with potassium"
    "Potassium: Hyperkalemia occurred in 2% of patients.",
    # constructed: a bullet and a section number are no words of the heading
    "• 7.3 Potassium: Hypokalemia.",
])
def test_355_a_heading_that_is_only_the_terms_analyte_is_no_partner(text):
    assert _co(text) is None


@pytest.mark.parametrize("text", [
    # the correct partner on ACE-inhibitor, ARB and spironolactone labels: the
    # heading holds more than the analyte's name (owner's ruling: option B)
    "Potassium supplements: Hyperkalemia may result.",
    # constructed: potassium is not the analyte of "bleeding"
    "Potassium: Bleeding.",
])
def test_355_any_other_heading_naming_the_analyte_keeps_its_partner(text):
    assert _co(text) == POTASSIUM


def test_355_without_the_analytes_the_heading_is_read_as_before():
    """Constructed: `analytes` is optional, as the vocabularies are."""
    reading = r.read_wording(
        "Potassium: Hyperkalemia occurred in 2% of patients.",
        directions=DIRECTIONS, vocab=VOCAB, class_vocab=CLASS_VOCAB)[-1]
    assert reading.co_medication_moiety_uuid == POTASSIUM


def test_360_a_drug_before_system_alone_is_no_partner():
    """Owner's ruling (#360 item 2): "Renin-angiotensin-aldosterone system:" is
    a body system, not the drug aldosterone, with or without a class head
    after "system". Constructed; the second sentence is the cue path."""
    assert _co("Renin-angiotensin-aldosterone system: Monitor for hyperkalemia "
               "(7.2)") is None
    assert _co("Hyperkalemia may occur in patients receiving drugs acting on the "
               "renin-angiotensin-aldosterone system or warfarin.") == WARFARIN
