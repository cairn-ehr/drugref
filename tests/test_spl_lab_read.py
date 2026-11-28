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
              "hyponatremia": "low"}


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
