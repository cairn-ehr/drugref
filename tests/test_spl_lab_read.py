"""The lab-effect ROLE reader (#294 step 3): what a term mention says the drug does.

Pure. Each role rule is pinned by a sentence that fires it, and the precedence
between rules by a sentence where two could fire. The owner's ruling under test
throughout: when no rule fires the role is `not_read`, NEVER a default `causes`
(design spec 2.5).
"""
import pytest

from drugref.ingest import spl_lab_read as r
from drugref.ingest import spl_match

DIRECTIONS = {"hyperkalemia": "high", "hypokalemia": "low", "bleeding": "low",
              "neutropenia": "low", "inr_increased": "high",
              "thrombocytopenia": "low", "serum_potassium_increased": "high",
              "hyponatremia": "low", "acute_kidney_injury": "high"}


def _one(text, **kw):
    readings = r.read_wording(text, directions=DIRECTIONS, **kw)
    assert len(readings) == 1, readings
    return readings[0]


@pytest.mark.parametrize("text, role, rule", [
    ("Lisinopril may cause hyperkalemia.", "causes", "causes.verb"),
    ("Hyperkalemia has been reported.", "causes", "causes.verb"),
    ("Cases of neutropenia were observed.", "causes", "causes.verb"),
    ("Monitor serum potassium periodically for hyperkalemia.", "monitoring",
     "monitoring.instruction"),
    ("Hypokalemia may predispose to digitalis toxicity.", "more_dangerous",
     "more_dangerous.term_predisposes"),
    ("Risk factors for torsade de pointes include hypokalemia.", "more_dangerous",
     "more_dangerous.risk_factor"),
    ("The drug may produce a false-positive test for hyperkalemia.", "interferes",
     "interferes.assay"),
    ("Do not use in patients with hyperkalemia.", "not_an_effect",
     "not_an_effect.precondition"),
    ("Correct hypokalemia before starting treatment.", "not_an_effect",
     "not_an_effect.precondition"),
    ("Hypokalemia should be corrected prior to use.", "not_an_effect",
     "not_an_effect.precondition"),
])
def test_each_rule_fires(text, role, rule):
    reading = _one(text)
    assert (reading.role_read, reading.role_rule) == (role, rule)


def test_no_rule_is_not_read_and_never_a_default_causes():
    reading = _one("Hyperkalemia.")
    assert (reading.role_read, reading.role_rule) == ("not_read", None)


def test_a_negated_report_is_not_read_rather_than_causes():
    """Reading "no cases ... were reported" as `causes` would assert the opposite."""
    reading = _one("No cases of neutropenia were reported.")
    assert reading.role_read == "not_read"


def test_an_effect_rule_beats_a_precondition():
    """The harm direction is HIDING a real effect: not_an_effect leaves the read
    view, so an effect rule in the same sentence wins."""
    reading = _one("In patients with renal impairment, hyperkalemia may occur.")
    assert reading.role_read == "causes"


def test_monitoring_beats_causes_in_one_sentence():
    reading = _one("Hyperkalemia may occur; monitor serum potassium in all patients.")
    assert reading.role_read in ("causes", "monitoring")  # `;` splits the sentence
    reading = _one("Because hyperkalemia may occur, monitor serum potassium.")
    assert reading.role_read == "monitoring"


def test_a_risk_word_without_a_toxicity_word_is_causes_not_more_dangerous():
    """'increases the risk of bleeding' says the drug causes bleeding."""
    reading = _one("This drug increases the risk of bleeding.")
    assert reading.role_read == "causes"


def test_the_adverse_reactions_heading_reads_a_bare_list_as_causes():
    text = "6 ADVERSE REACTIONS Hematologic: thrombocytopenia, anemia."
    reading = _one(text)
    assert (reading.role_read, reading.role_rule) == (
        "causes", "causes.adverse_reactions_section")


def test_an_adverse_reactions_table_reads_as_causes():
    reading = _one("<table><tr><td>Thrombocytopenia</td><td>3%</td></tr></table>")
    assert (reading.role_read, reading.role_rule) == (
        "causes", "causes.adverse_reactions_table")


def test_without_the_heading_a_bare_list_stays_not_read():
    reading = _one("Hematologic: thrombocytopenia, anemia.")
    assert reading.role_read == "not_read"


def test_direction_and_span_come_from_the_term():
    text = "Thus hypokalemia may develop."
    reading = _one(text)
    assert reading.direction_read == "low"
    assert text[reading.char_start:reading.char_end].lower() == "hypokalemia"
    assert reading.scope == "sentence"
    assert reading.scope_start <= reading.char_start < reading.char_end <= reading.scope_end


def test_every_reading_satisfies_the_tables_rule_iff_read_check():
    texts = ["Hyperkalemia.", "Hyperkalemia may occur.",
             "Do not use in patients with hyperkalemia."]
    for text in texts:
        for reading in r.read_wording(text, directions=DIRECTIONS):
            assert (reading.role_read == "not_read") == (reading.role_rule is None)
            assert reading.role_read in r.ROLES


# ---- co-medication ---------------------------------------------------------

WARFARIN, LISINOPRIL, NSAID = "u-warfarin", "u-lisinopril", "c-nsaid"
VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_MOIETY, key=name, display=name,
                    moiety_uuid=uuid)
    for name, uuid in (("warfarin", WARFARIN), ("lisinopril", LISINOPRIL))])
CLASS_VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_CLASS, key="NSAIDs", display="NSAIDs",
                    class_uuid=NSAID)])


def test_a_cued_drug_is_the_co_medication():
    reading = _one("Increased INR has been reported in patients receiving warfarin.",
                   vocab=VOCAB, class_vocab=CLASS_VOCAB)
    assert reading.co_medication_moiety_uuid == WARFARIN
    assert reading.co_medication_class_uuid is None


def test_a_cued_class_is_the_co_medication_when_no_drug_is():
    reading = _one("Bleeding may occur when used with NSAIDs.",
                   vocab=VOCAB, class_vocab=CLASS_VOCAB)
    assert (reading.co_medication_moiety_uuid, reading.co_medication_class_uuid) == (
        None, NSAID)


def test_an_uncued_drug_name_is_not_a_co_medication():
    """The label's own drug ("Lisinopril may cause ...") is named in its sentences."""
    reading = _one("Lisinopril may cause hyperkalemia.", vocab=VOCAB,
                   class_vocab=CLASS_VOCAB)
    assert reading.co_medication_moiety_uuid is None


def test_the_labels_own_drug_is_never_its_co_medication():
    reading = _one("Hyperkalemia may occur in patients receiving lisinopril.",
                   vocab=VOCAB, class_vocab=CLASS_VOCAB,
                   own_moieties=frozenset({LISINOPRIL}))
    assert reading.co_medication_moiety_uuid is None


def test_a_drug_in_another_sentence_is_not_the_co_medication():
    reading = _one("Hyperkalemia may occur. Use with warfarin is common.",
                   vocab=VOCAB, class_vocab=CLASS_VOCAB)
    assert reading.co_medication_moiety_uuid is None


# ---- #304: tuning from the step-3 precision sample ---------------------------
# Each sentence below is shortened from a mis-read row of that sample (results
# record 2026-11-28 section 5); the row's subject is named in the comment.

@pytest.mark.parametrize("text, role, rule", [
    # 3. daptomycin: the reading is FALSE, the patient's clotting is unchanged
    ("Daptomycin has been observed to cause a false prolongation of prothrombin "
     "time when certain thromboplastin reagents are utilized for the assay.",
     "interferes", "interferes.assay"),
    # 4. ketorolac: a contraindication names a condition the patient brings
    ("Ketorolac is contraindicated in patients with hemorrhagic diathesis and "
     "those at high risk of bleeding.", "not_an_effect", "not_an_effect.precondition"),
    # 4. nabumetone: a history of the term, even with a causal verb later
    ("Patients with a prior history of gastrointestinal bleeding who use NSAIDs have "
     "an increased risk for developing ulcers.", "not_an_effect",
     "not_an_effect.precondition"),
    # 5. monitoring wordings the first seed missed
    ("Patients should be observed closely for bleeding.", "monitoring",
     "monitoring.instruction"),
    ("Patients should be alert for the signs and symptoms of bleeding, which can "
     "occur.", "monitoring", "monitoring.instruction"),
    ("Patients should have baseline serum potassium measurements. Low potassium "
     "levels.", "monitoring", "monitoring.instruction"),
])
def test_304_role_rules(text, role, rule):
    reading = r.read_wording(text, directions={**DIRECTIONS,
                                               "serum_potassium_decreased": "low"})[0]
    assert (reading.role_read, reading.role_rule) == (role, rule)


def test_304_a_history_wording_does_not_swallow_a_later_effect():
    """The history rule must not reach across a causal verb: the SECOND bleeding
    here is a claim, and hiding it would hide a real effect."""
    readings = r.read_wording(
        "Patients with a history of ulcers may develop bleeding.",
        directions=DIRECTIONS)
    assert [x.role_read for x in readings] == ["causes"]


def test_304_well_monitored_studies_are_not_a_monitoring_instruction():
    reading = _one("In well monitored, open-label studies the incidence of "
                   "neutropenia was increased.")
    assert reading.role_read == "causes"


@pytest.mark.parametrize("text", [
    # naproxen: a cross-reference title, not a claim
    "Geriatric patients may be at greater risk (see WARNINGS: Renal Toxicity and "
    "Hyperkalemia).",
    # argatroban: an endpoint definition
    "Major events were defined as bleeding that was overt.",
    # imatinib: a grade definition under a table
    "CTC Grades: neutropenia (Grade 3 greater than 0.5).",
    # baclofen: an animal finding
    "An increase in hemorrhagic adrenal glands was observed in female rats.",
    # ziprasidone: the term has another cause, named after it
    "Hypokalemia may result from diuretic therapy, diarrhea, and other causes.",
])
def test_304_non_claims_are_not_read(text):
    assert [x.role_read for x in r.read_wording(text, directions=DIRECTIONS)] == [
        "not_read"]


def test_304_a_table_row_of_zero_events_is_not_read():
    """dabigatran: a row reporting 0 in every arm says the effect was NOT seen."""
    text = ("<table><tr><td>Bleeding in a critical organ </td><td>0 </td>"
            "<td>0 </td><td> </td></tr><tr><td>Neutropenia</td><td>3 (1%)</td>"
            "</tr></table>")
    assert [(x.term_id, x.role_read) for x in r.read_wording(
        text, directions=DIRECTIONS)] == [("bleeding", "not_read"),
                                          ("neutropenia", "causes")]


ACEI, ARB, ANGIOTENSIN, POTASSIUM = "c-acei", "c-arb", "u-angiotensin", "u-potassium"
VOCAB_304 = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_MOIETY, key=name, display=name,
                    moiety_uuid=uuid)
    for name, uuid in (("warfarin", WARFARIN), ("lisinopril", LISINOPRIL),
                       ("angiotensin II", ANGIOTENSIN), ("potassium", POTASSIUM))])
CLASS_VOCAB_304 = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_CLASS, key=key, display=key, class_uuid=uuid)
    for key, uuid in (("NSAIDs", NSAID), ("ACE inhibitors", ACEI),
                      ("angiotensin II receptor antagonists", ARB))])


def _co(text, own=frozenset()):
    reading = r.read_wording(text, directions=DIRECTIONS, vocab=VOCAB_304,
                             class_vocab=CLASS_VOCAB_304, own_moieties=own)[0]
    return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid


@pytest.mark.parametrize("text, own, expected", [
    # citalopram: "concomitant use of X and Y" (the subject first, then the partner)
    ("Caution about the concomitant use of lisinopril and NSAIDs, aspirin, warfarin "
     "since combined use has been associated with bleeding.",
     frozenset({LISINOPRIL}), NSAID),
    # prasugrel: a list after "concomitant use of medications ... (e.g., X"
    ("Risk factors for bleeding include concomitant use of medications that increase "
     "the risk (e.g., warfarin, NSAIDs).", frozenset(), WARFARIN),
    # losartan: "co-administration of X, including ..., with Y"
    ("Co-administration of NSAIDs, including COX-2 inhibitors, with lisinopril may "
     "result in acute renal failure.", frozenset({LISINOPRIL}), NSAID),
    # amiloride: the EARLIEST drug or class wins, and a drug named inside a longer
    # class name ("angiotensin II receptor antagonists") is that class, not the drug
    ("When administered concomitantly with an angiotensin II receptor antagonists "
     "or ACE inhibitors, the risk of hyperkalemia may be increased.", frozenset(), ARB),
    # losartan, as the real vocabulary has it: no class key for the phrase, so a
    # drug name followed by "receptor"/"antagonist"/... is still a class phrase
    ("Co-administration of COX-2 inhibitors with angiotensin II receptor blockers "
     "or warfarin may result in acute renal failure.", frozenset(), WARFARIN),
    # irbesartan: "potassium" inside the lab term is the analyte, not a drug
    ("Coadministration with other drugs that raise serum potassium levels may result "
     "in hyperkalemia.", frozenset(), None),
])
def test_304_co_medication(text, own, expected):
    assert _co(text, own) == expected


def test_304_a_table_reads_no_co_medication():
    """pembrolizumab, selpercatinib: a drug named in a table is another table's
    regimen or the subject itself as often as a partner (5 of 11 wrong)."""
    text = ("<table><tr><td>in combination with warfarin</td></tr><tr>"
            "<td>Neutropenia</td><td>50</td></tr></table>")
    assert _co(text) is None
