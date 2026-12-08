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
            # #307: exactly the declined readings say why, in a closed vocabulary
            assert (reading.role_read == "not_read") == (
                reading.not_read_reason in r.NOT_READ_REASONS)
            assert (reading.not_read_reason is None) == (
                reading.role_read != "not_read")


@pytest.mark.parametrize("text, reason", [
    ("Hyperkalemia.", "no_rule"),
    ("Geriatric patients may be at greater risk (see WARNINGS: Renal Toxicity and "
     "Hyperkalemia).", "cross_reference"),
    ("CTC Grades: neutropenia (Grade 3 greater than 0.5).", "definition"),
    ("<table><tr><td>Bleeding</td><td>0.0</td><td>0 (0%)</td></tr></table>",
     "zero_row"),
    ("No cases of neutropenia were reported.", "negated"),
    ("An increase in hemorrhagic adrenal glands was observed in female rats.",
     "animal"),
    ("Hypokalemia may result from diuretic therapy, diarrhea, and other causes.",
     "other_cause"),
])
def test_307_a_not_read_reading_names_the_rule_that_declined_it(text, reason):
    """`role_rule` stays NULL for `not_read` (db/091's CHECK); the reason travels
    beside it so a run can count which decline rule produced its `not_read` rows."""
    reading = _one(text)
    assert (reading.role_read, reading.role_rule, reading.not_read_reason) == (
        "not_read", None, reason)


def test_307_the_reason_vocabulary_is_exactly_what_the_reader_returns():
    """`NOT_READ_REASONS` is read by no code, so this test is its only pin: it
    holds every reason the parametrised test above fires, and no other."""
    marks = test_307_a_not_read_reading_names_the_rule_that_declined_it.pytestmark
    fired = {reason for _, reason in marks[0].args[1]}
    assert fired == set(r.NOT_READ_REASONS)
    assert len(r.NOT_READ_REASONS) == len(set(r.NOT_READ_REASONS))


def test_307_negation_is_counted_before_the_animal_rule():
    assert _one("No bleeding was observed in rats.").not_read_reason == "negated"


@pytest.mark.parametrize("text", [
    # the issue's sentence: "patients with ... treated with lisinopril had" is a claim
    "Patients with a history of renal impairment treated with lisinopril had "
    "hyperkalemia.",
    # the "history of" alternative of rule 8 (a gap too long for rule 6)
    "Those with a history of gout given the drug had hyperkalemia.",
    # rule 6: the term within two words of "history of" (PR #338 review)
    "Patients with a history of gout had hyperkalemia.",
    "Those with a history of stroke suffered bleeding.",
    # round 1's outcome verbs, through the "patients with" cue (round 2's are in
    # `test_340_*` below)
    "Patients with renal impairment showed hyperkalemia.",
    "Patients with renal impairment has hyperkalemia.",
    "Patients with renal impairment exhibited hyperkalemia.",
    "Patients with renal impairment suffered hyperkalemia.",
    # the other cues of rule 8
    "Patients having renal impairment had hyperkalemia.",
    "Patients who have had a transplant showed hyperkalemia.",
    "In the presence of renal impairment the subject had hyperkalemia.",
    "Patients with underlying nephropathy had hyperkalemia.",
    "Patients with pre-existing disease had hyperkalemia.",
    "Subjects on baseline diuretics showed hyperkalemia.",
    "Those corrected early had hyperkalemia.",
])
def test_308_a_precondition_does_not_reach_across_an_outcome_verb(text):
    """HARM DIRECTION: read as a precondition, the reading left the read view. The
    reader does not claim `causes` either (no causal cue): it declines."""
    reading = _one(text)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


@pytest.mark.parametrize("text", [
    # POSITIVE CONTROLS: the same cues still reach across words that are no
    # outcome verb, so the refusals above are the verb's doing, not a dead gap.
    "Use with caution in patients with severe renal impairment or hyperkalemia.",
    "Use with caution in patients with a history of renal impairment and "
    "hyperkalemia.",
    "Use with caution in the presence of renal impairment and hyperkalemia.",
    "Use with caution in underlying renal hyperkalemia.",
    # "has" inside a word is not the verb
    "Use with caution in patients with Hashimoto thyroiditis or hyperkalemia.",
    # "who have had" is the cue itself (a history), not an outcome verb
    "Do not use in patients who have had hyperkalemia.",
    # so is a bare "who have": the "have" of the cue is not in the gap (#340)
    "Do not use in patients who have hyperkalemia.",
    # "are" inside a word is not the verb
    "Use with caution in patients with rare bleeding disorders.",
])
def test_308_a_precondition_still_reaches_across_other_words(text):
    assert _one(text).role_rule == "not_an_effect.precondition"


@pytest.mark.parametrize("text", [
    # the issue's five sentences
    "Patients with renal impairment treated with lisinopril have hyperkalemia.",
    "Patients with renal impairment demonstrated hyperkalemia.",
    "Patients with renal impairment presented with hyperkalemia.",
    "Patients with renal impairment were found to have hyperkalemia.",
    "Patients with renal impairment sustained bleeding.",
    # the corpus's own (12 readings, potassium labels): the modal starts the
    # predicate, so what follows is said ABOUT these patients, not brought by them
    "Patients with cardiac disease may be more susceptible to the effects of "
    "hyperkalemia.",
])
def test_340_a_precondition_does_not_reach_across_a_predicate(text):
    """HARM DIRECTION, as #308: read as a precondition the reading left the view."""
    reading = _one(text)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


@pytest.mark.parametrize("text", [
    "Patients with a history of ulcers have bleeding.",
    "Patients with a history of gout demonstrated hyperkalemia.",
    "Patients with a history of gout presented hyperkalemia.",
    "Patients with a history of stroke sustained bleeding.",
    "Patients with a history of gout are hyperkalemic.",
    "Patients with a history of ulcers may bleed.",
])
def test_340_a_history_does_not_reach_across_a_predicate(text):
    """Rule 6 (the term within two words of "history of") stops at each new verb
    too; the tests above all go through rule 8's "patients with"."""
    reading = _one(text)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


def test_340_the_first_listed_adverse_reaction_is_a_claim():
    """The corpus case (3 readings): "... in patients with <disease> ARE <term>, ..."
    hid the first item of an adverse-reaction list; the rest sat behind a comma."""
    first, second = r.read_wording(
        "6 ADVERSE REACTIONS The most common adverse reactions in patients with "
        "multiple myeloma are thrombocytopenia, fatigue and neutropenia.",
        directions=DIRECTIONS)
    assert first.role_rule == second.role_rule == "causes.adverse_reactions_section"


@pytest.mark.parametrize("text", [
    # "who have sustained" is a history, like "who have had" (39 corpus readings)
    "Avoid systemic hypotension when administering the drug to patients who have "
    "sustained an acute cerebral infarction or hemorrhage.",
    # "is" stays out of the list: 4 corpus readings, every one a true precondition
    "Use with extreme caution in patients with disease states in which there is "
    "increased danger of hemorrhage.",
    # so do "treated", "should" and "received" (1 corpus reading each, a true
    # precondition; these three sentences are written for the test)
    "Use with caution in patients with renal impairment treated with diuretics or "
    "hypokalemia.",
    "Use with caution in patients with conditions that should exclude hyperkalemia.",
    "Use with caution in patients with renal transplants who received heparin or "
    "bleeding disorders.",
])
def test_340_measured_true_preconditions_stay_preconditions(text):
    assert _one(text).role_rule == "not_an_effect.precondition"


@pytest.mark.parametrize("text", [
    "Use with caution in patients with diabetes who have hyperkalemia.",
    "Use with caution in patients with diabetes who are prone to hyperkalemia.",
    "In patients with hepatic disease who may have thrombocytopenia, dose carefully.",
])
def test_340_a_condition_in_a_relative_clause_is_declined_not_hidden(text):
    """The cost of "have", "are" and "may" in the list, in the SAFE direction (0
    corpus readings: the 15 that moved are all claims): a true precondition named
    in a "who have / who are / who may" clause after another condition reads
    `not_read`. Only "who have" right after "patients" is part of the cue."""
    reading = _one(text)
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


def test_308_a_history_named_after_another_condition_is_declined_not_hidden():
    """A cost of the outcome-verb stop, in the SAFE direction: "who have had" far
    from "patients" is a history, but its outcome verb ("have", since #340) stops
    the reach. The reading stays in the read view as `not_read`."""
    reading = _one("Avoid in patients with renal failure who have had hyperkalemia.")
    assert (reading.role_read, reading.not_read_reason) == ("not_read", "no_rule")


def test_308_an_outcome_under_the_adverse_reactions_heading_is_a_claim():
    """The corpus case (abciximab): rule 8 declines the second "bleeding", so the
    adverse-reactions heading reads it as `causes`."""
    first, second = r.read_wording(
        "6 ADVERSE REACTIONS Patients with major bleeding had bleeding at the "
        "arterial access site.", directions=DIRECTIONS)
    assert first.role_rule == "not_an_effect.precondition"
    assert second.role_rule == "causes.adverse_reactions_section"


def test_308_a_term_across_an_html_entity_keeps_its_table_reading():
    """The term and its scope come from the SAME sentence starts, so the scope
    holds the span (db/091's `scope_contains_span` CHECK) across "&gt; 33"."""
    [reading] = r.read_wording(
        "<table><tr><td>Serum creatinine (&gt; 33% increase from baseline)</td>"
        "<td>12 (4.1)</td></tr></table>",
        directions={"serum_creatinine_increased": "high"})
    assert reading.role_rule == "causes.adverse_reactions_table"
    assert reading.scope_start <= reading.char_start
    assert reading.char_end <= reading.scope_end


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


def test_a_class_holding_the_labels_own_drug_is_never_its_co_medication():
    """#304: on an NSAID label, "Concomitant use of NSAIDs and warfarin" names the
    label's OWN class first; the partner is warfarin. Without the label's classes
    the earliest name, the class, is read (the reader cannot know it is its own)."""
    text = "Concomitant use of NSAIDs and warfarin may increase the risk of bleeding."
    own = _one(text, vocab=VOCAB, class_vocab=CLASS_VOCAB,
               own_classes=frozenset({NSAID}))
    assert (own.co_medication_moiety_uuid, own.co_medication_class_uuid) == (
        WARFARIN, None)
    other = _one(text, vocab=VOCAB, class_vocab=CLASS_VOCAB)
    assert (other.co_medication_moiety_uuid, other.co_medication_class_uuid) == (
        None, NSAID)


def test_other_members_of_the_labels_own_class_right_after_the_cue_are_a_partner():
    """#304: spironolactone's "administered in combination with other diuretics"
    names a partner of the label's own class (42 readings; skipping it made the
    reader take "water" further on). "Other" must directly follow a COMBINATION
    cue, not a patient cue."""
    def co(text):
        reading = _one(text, vocab=VOCAB, class_vocab=CLASS_VOCAB,
                       own_classes=frozenset({NSAID}))
        return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid
    assert co("Bleeding may occur when used in combination with other NSAIDs.") == NSAID
    assert co("Bleeding may occur in patients receiving NSAIDs.") is None
    # A patient cue: "adverse experiences reported in patients taking other NSAIDs"
    # on an NSAID label is the class taken INSTEAD, not with it (56 readings).
    assert co("Bleeding was reported in patients taking other NSAIDs.") is None
    # "another" is not "other" (`\b`), after a combination cue too.
    assert co("Bleeding may occur in combination with another of the NSAIDs.") is None


IBUPROFEN = "u-ibuprofen"
VOCAB_IBU = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_MOIETY, key=name, display=name,
                    moiety_uuid=uuid)
    for name, uuid in (("warfarin", WARFARIN), ("ibuprofen", IBUPROFEN))])


@pytest.mark.parametrize("text, expected", [
    # The own drug sits between the cue and "other" (~500 such label phrases:
    # "concomitant use of diclofenac potassium tablets with other NSAIDs").
    ("Bleeding may occur with concomitant use of ibuprofen and other NSAIDs.", NSAID),
    ("Bleeding may occur with concomitant use of ibuprofen tablets with other NSAIDs.",
     NSAID),
    ("Bleeding may occur when used with any other NSAIDs.", NSAID),
    # A heading names partners: "Other NSAIDs:" in an NSAID label's interactions.
    ("Other NSAIDs: bleeding may occur.", NSAID),
    # The earliest name still wins.
    ("Bleeding may occur in combination with warfarin or other NSAIDs.", WARFARIN),
])
def test_other_right_before_the_labels_own_class_is_a_partner(text, expected):
    """#304 review: "other" counts where it STANDS -- right before the class --
    not only right after the cue, which lost every phrase naming the own drug
    first."""
    reading = _one(text, vocab=VOCAB_IBU, class_vocab=CLASS_VOCAB,
                   own_moieties=frozenset({IBUPROFEN}), own_classes=frozenset({NSAID}))
    assert (reading.co_medication_moiety_uuid
            or reading.co_medication_class_uuid) == expected


def test_the_labels_own_class_still_hides_the_drugs_inside_it():
    """#304 review: skipped as the label's own, a class span still covers its
    words. On amiloride's label "potassium-sparing diuretics" is not the drug
    potassium (a false hyperkalemia-with-potassium statement)."""
    psd = "c-psd"
    classes = spl_match.build_vocabulary([spl_match.Entry(
        kind=spl_match.KIND_CLASS, key="potassium-sparing diuretics",
        display="potassium-sparing diuretics", class_uuid=psd)])

    def co(text):
        reading = _one(text, vocab=VOCAB_304, class_vocab=classes,
                       own_classes=frozenset({psd}))
        return reading.co_medication_moiety_uuid or reading.co_medication_class_uuid
    assert co("Hyperkalemia may occur in patients receiving potassium-sparing "
              "diuretics.") is None
    assert co("Hyperkalemia may occur in patients receiving potassium-sparing "
              "diuretics or warfarin.") == WARFARIN


@pytest.mark.parametrize("text, skipped", [
    # The own class was all the sentence named.
    ("Bleeding may occur in patients receiving NSAIDs.", "NSAIDs"),
    # It came first, so warfarin was read only because it was skipped.
    ("Concomitant use of NSAIDs and warfarin may increase the risk of bleeding.",
     "NSAIDs"),
    # Warfarin comes first: the skip changed nothing.
    ("Bleeding may occur in patients receiving warfarin or NSAIDs.", None),
    # "other": read, not skipped.
    ("Bleeding may occur in combination with other NSAIDs.", None),
])
def test_a_reading_says_which_own_class_it_skipped(text, skipped):
    """#304 review: an own-class skip changes what is read, so the reading says
    so (by the class's display name) and the run counts it -- otherwise a wrongly
    excluded class leaves no trace."""
    reading = _one(text, vocab=VOCAB, class_vocab=CLASS_VOCAB,
                   own_classes=frozenset({NSAID}))
    assert reading.own_class_skipped == skipped
    assert _one(text, vocab=VOCAB, class_vocab=CLASS_VOCAB).own_class_skipped is None


def test_the_labels_own_class_is_skipped_in_a_heading_too():
    """The heading fallback reads names the same way as a cue does."""
    reading = _one("NSAIDs: Bleeding may occur.", vocab=VOCAB, class_vocab=CLASS_VOCAB,
                   own_classes=frozenset({NSAID}))
    assert reading.co_medication_class_uuid is None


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
    ("Obtain baseline potassium determinations; hyperkalemia may occur.",
     "monitoring", "monitoring.instruction"),
    ("Daptomycin causes a false prolongation of prothrombin time.",
     "interferes", "interferes.assay"),
    ("Prolonged INR values depend on the thromboplastin reagent used.",
     "interferes", "interferes.assay"),
])
def test_304_role_rules(text, role, rule):
    reading = r.read_wording(text, directions={**DIRECTIONS,
                                               "serum_potassium_decreased": "low"})[0]
    assert (reading.role_read, reading.role_rule) == (role, rule)


def test_304_the_ketorolac_sentence_reads_both_terms_as_preconditions():
    readings = r.read_wording(
        "Ketorolac is contraindicated in patients with hemorrhagic diathesis and "
        "those at high risk of bleeding.", directions=DIRECTIONS)
    assert [(x.term_id, x.role_read) for x in readings] == [
        ("bleeding", "not_an_effect"), ("bleeding", "not_an_effect")]


def test_304_a_history_wording_does_not_swallow_a_later_effect():
    """The history rule must not reach across a causal verb: the bleeding here
    follows a causal verb inside the history gap, so it is a claim, and hiding it
    would hide a real effect."""
    readings = r.read_wording(
        "Patients with a history of ulcers may develop bleeding.",
        directions=DIRECTIONS)
    assert [x.role_read for x in readings] == ["causes"]


@pytest.mark.parametrize("text", [
    # a reason clause after "contraindicated in ..." states the drug's own effect
    "Potassium chloride is contraindicated in patients receiving potassium-sparing "
    "diuretics, since administration of potassium may produce severe hyperkalemia.",
    "Lisinopril is contraindicated in patients receiving aliskiren because of the "
    "risk of hyperkalemia.",
    "Use is contraindicated in patients with diabetes because hyperkalemia may occur.",
    "Contraindicated in pregnancy: fetal hemorrhage has been reported.",
    # a history far before the term, or a claim inside the gap
    "Patients with a history of renal disease are at greater risk for hyperkalemia "
    "with this drug.",
    "Among patients with a history of atrial fibrillation major bleeding occurred "
    "in 3%.",
    "In patients with a history of stroke treated with the drug intracranial "
    "hemorrhage was reported.",
])
def test_304_a_precondition_rule_does_not_hide_a_stated_effect(text):
    assert [x.role_read for x in r.read_wording(text, directions=DIRECTIONS)] == [
        "causes"]


@pytest.mark.parametrize("text, role", [
    # an animal word or a reagent in ANOTHER clause says nothing about this term
    ("Hyperkalemia was reported in patients receiving drug X; in rats, no effect "
     "on fertility was seen.", "causes"),
    ("Neutropenia was reported with this drug; reagents used in the study were "
     "standard.", "causes"),
    # "resulting from <the drug's> overdose" is the drug's own effect
    ("Fatal bleeding resulting from overdose of this drug has been reported.",
     "causes"),
    # "change from baseline" reports a result, it does not instruct to measure
    ("A change from baseline in neutrophil measurements: neutropenia was reported.",
     "causes"),
])
def test_304_clause_bound_rules(text, role):
    assert [x.role_read for x in r.read_wording(text, directions=DIRECTIONS)] == [
        role]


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


@pytest.mark.parametrize("text", [
    # rule 0 beats a causal verb, and beats the table rule (a caption in a table)
    "Hyperkalemia (see WARNINGS: Hyperkalemia) has been reported.",
    "<table><tr><td>CTC Grades: neutropenia</td></tr></table>",
])
def test_304_cross_references_and_definitions_beat_effect_rules(text):
    roles = [x.role_read for x in r.read_wording(text, directions=DIRECTIONS)]
    assert roles[-1] == "not_read"


@pytest.mark.parametrize("row, role", [
    ("<td>Bleeding</td><td>0.0</td><td>0 (0%)</td>", "not_read"),
    ("<th>Bleeding</th><td>0</td><td>0</td>", "not_read"),
    ("<th>Bleeding</th><td>5</td><td>0</td>", "causes"),
    # a header-only row (no values) is not a zero row
    ("<td>Bleeding</td>", "causes"),
    ("<td>Bleeding</td><td>0</td><td>-</td>", "causes"),
])
def test_304_zero_row_edges(row, role):
    text = f"<table><tr>{row}</tr></table>"
    assert [x.role_read for x in r.read_wording(text, directions=DIRECTIONS)] == [
        role]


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
    # drug name followed by "receptor"/"antagonist"/... is still a class phrase.
    # (The case above reads NSAIDs only because this test vocabulary has that key;
    # the real class vocabulary lacks it, and the real run reads null there.)
    ("Co-administration of COX-2 inhibitors with angiotensin II receptor blockers "
     "or warfarin may result in acute renal failure.", frozenset(), WARFARIN),
    # irbesartan: "potassium" inside the lab term is the analyte, not a drug
    ("Coadministration with other drugs that raise serum potassium levels may result "
     "in hyperkalemia.", frozenset(), None),
    # a comma then a class word is a list, not a class phrase: warfarin is kept
    ("Bleeding may occur with concomitant use with warfarin, inhibitors of platelet "
     "function, or lisinopril.", frozenset(), WARFARIN),
])
def test_304_co_medication(text, own, expected):
    assert _co(text, own) == expected


def test_304_a_table_reads_no_co_medication():
    """pembrolizumab, selpercatinib: a drug named in a table is another table's
    regimen or the subject itself more often than a partner (5 of 11 wrong, 1
    right)."""
    text = ("<table><tr><td>in combination with warfarin</td></tr><tr>"
            "<td>Neutropenia</td><td>50</td></tr></table>")
    assert _co(text) is None
