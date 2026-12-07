"""The lab-effect TERM reader (#294 step 3): which term a label names, and where.

Pure, except the one DB-gated pin that the Python vocabulary and `lab_effect_term`
(db/089) hold the same term set -- the "second home" pattern `spl_advice_level` uses.
Each term is pinned by a true positive and by the false positive its pattern was
written to refuse (the source evaluation's measured traps).
"""
import pytest

from drugref.ingest import spl_lab_terms as t


def _terms(text):
    return [(text[s:e], term) for s, e, term in t.find_terms(text)]


@pytest.mark.parametrize("text, term", [
    ("may cause hyperkalemia in some patients", "hyperkalemia"),
    ("Hyperkalaemia was reported", "hyperkalemia"),
    ("serum potassium levels may increase", "serum_potassium_increased"),
    ("elevations of serum potassium were seen", "serum_potassium_increased"),
    ("hypokalemia may develop", "hypokalemia"),
    ("decreased serum potassium", "serum_potassium_decreased"),
    ("hyponatremia has been reported", "hyponatremia"),
    ("SIADH may occur", "siadh"),
    ("syndrome of inappropriate antidiuretic hormone secretion", "siadh"),
    ("acute renal failure has been reported", "acute_kidney_injury"),
    ("acute kidney injury", "acute_kidney_injury"),
    ("increases in serum creatinine", "serum_creatinine_increased"),
    ("serum creatinine may rise", "serum_creatinine_increased"),
    ("risk of bleeding", "bleeding"),
    ("gastrointestinal hemorrhage", "bleeding"),
    # the bleeding-time refusal must not cross punctuation (#304 review)
    ("signs of bleeding. Time to onset was 3 days", "bleeding"),
    ("serious bleeding, time to onset 2 days", "bleeding"),
    # a refusal lookahead must not see into the next sentence either (#308)
    ("increased creatinine. Clearance of the drug is unchanged",
     "serum_creatinine_increased"),
    ("increased INR", "inr_increased"),
    ("prothrombin time was prolonged", "inr_increased"),
    ("neutropenia", "neutropenia"),
    ("agranulocytosis", "agranulocytosis"),
    ("thrombocytopenia", "thrombocytopenia"),
    ("platelet counts decreased", "platelet_count_decreased"),
    # direction first, without the word "count" (#341): the corpus's own shapes
    ("decreased platelets, somnambulism", "platelet_count_decreased"),
    ("Decrease in platelets", "platelet_count_decreased"),
    ("leukopenia, decreased blood platelets, pancytopenia", "platelet_count_decreased"),
    ("Low Platelets <50,000 cells/mm 3", "platelet_count_decreased"),
    ("a decrease of platelets to < 90,000/mm 3", "platelet_count_decreased"),
])
def test_each_term_is_found(text, term):
    assert term in [found for _, found in _terms(text)]


@pytest.mark.parametrize("text", [
    # a potassium SALT in a product name is not a measured analyte (survey trap)
    "losartan potassium tablets may increase the risk",
    # creatinine clearance is dosing text; creatinine kinase a misspelt muscle marker
    "reduce the dose when creatinine clearance is increased",
    # "creatinine phosphokinase" is the same misspelt muscle marker (CPK), found
    # in the #308 measurement
    "creatinine phosphokinase increased",
    # platelet aggregation is the antiplatelet mechanism, not a low count
    "inhibition of platelet aggregation decreased",
    # an INR mention with no direction is not an INR rise
    "check the INR weekly",
    # pseudohyperkalemia is an artefact, not hyperkalemia
    "pseudohyperkalemia",
    # INR is upper-case only: "inr" inside a word must not match
    "increased dinrs",
    # bleeding TIME is a platelet-function test, not bleeding (#304: 7 of the
    # step-3 sample's 20 non-effects)
    "prolongation of the template bleeding time",
    "when bleeding times are determined",
    # #341's new form is plural-only: the singular names the mechanism ...
    "Naproxen may decrease platelet aggregation",
    "a reduction in platelet inhibition",
    "reduced platelet activity",
    "decreased platelets aggregation",
    # ... and a list of directions names no single one
    "increased/decreased/abnormal platelets",
    "increased, decreased or abnormal platelets",
    # ONE LISTED CONNECTOR ("in", "of", "blood"), not a free word gap (0 corpus
    # readings in the sections read)
    "decrease in blood platelets",
    "decrease in the number of platelets",
    "may decrease the platelets",
    "decreased blood, platelets",
    # A DIRECTION WORD STARTS AT A WORD START: "low" inside "following", "slowly"
    # and "followed", "rise" inside "TRISENOX" (40 wrong readings of the corpus)
    "shown in the following table: Serum Potassium Data from trials",
    "infuse slowly and monitor serum potassium concentrations",
    "were followed with daily platelet counts",
    "During TRISENOX therapy, maintain potassium concentrations above 4 mEq/L",
    # ... and the same for every other stem (words written for the test)
    "careful appraisal of serum potassium",
    "unincreased serum potassium",
    "nonelevated serum creatinine",
    "nonprolonged prothrombin time",
    "undecreased platelet counts",
    "irreducible platelet counts",
    "undepleted serum potassium",
])
def test_known_false_positives_are_refused(text):
    assert _terms(text) == []


def test_spans_are_in_document_order_and_index_the_text():
    text = "Thrombocytopenia and later hyperkalemia."
    found = t.find_terms(text)
    assert [term for _, _, term in found] == ["thrombocytopenia", "hyperkalemia"]
    assert all(text[s:e] for s, e, _ in found)
    assert [s for s, _, _ in found] == sorted(s for s, _, _ in found)


def test_308_a_term_never_spans_a_sentence_end():
    """Terms are matched one SENTENCE at a time. Matched over the whole wording,
    "serum potassium measurements. Low" read as one term, and that match also
    swallowed the "Low" the real term in the second sentence starts with."""
    text = ("Patients should have baseline serum potassium measurements. "
            "Low potassium levels.")
    assert _terms(text) == [("Low potassium levels", "serum_potassium_decreased")]


def test_341_a_flattened_table_row_is_read_from_its_own_words():
    """Before #308 this row was found only by joining "platelets 41 4.0 Decreased"
    into the NEXT row; matched one sentence at a time it gave nothing."""
    assert _terms("Decreased platelets 41 4.0 Decreased hemoglobin 36 4.1") == [
        ("Decreased platelets", "platelet_count_decreased")]


@pytest.mark.parametrize("text, span", [
    # the direction word belongs to the item BEFORE the comma
    ("hemoglobin decreased, platelets decreased, glucose increased",
     "platelets decreased"),
    # "Increased or decreased: -Platelets" heads a list of both directions
    ("Increased or decreased: \u2013Platelets \u2013RBC", None),
])
def test_341_the_direction_first_form_joins_across_spaces_only(text, span):
    """Measured: across a comma the new form took the previous item's direction
    word and moved the span (one reading changed its role)."""
    assert _terms(text) == ([(span, "platelet_count_decreased")] if span else [])


def test_341_a_space_joined_postfix_row_keeps_its_own_direction_word():
    """Flattened table cells ("X decreased Y decreased ...", 14 corpus readings):
    the "decreased" before "Platelets" belongs to the item before, as across a
    comma. The older analyte-first form reads the row (its word gap runs on to the
    next item's direction word, as it always did)."""
    (span, term), = _terms(
        "Neutrophils decreased Platelets decreased Hemoglobin decreased")
    assert term == "platelet_count_decreased"
    assert span.startswith("Platelets decreased")


def test_341_a_prefix_row_before_an_increase_is_still_read():
    """The control (9 corpus readings): refusing ANY direction word after
    "platelets" would lose this row, so only a DOWN word is refused."""
    assert _terms("Decreased neutrophils/granulocytes Decreased platelets "
                  "Increased bilirubin 1.6 1.1") == [
        ("Decreased platelets", "platelet_count_decreased")]


def test_a_direction_word_inside_another_word_does_not_start_a_term():
    """ "crisis" holds "risi": the span used to start there. The reading is the
    same; its span now starts at the direction word."""
    assert _terms("hypertensive crisis, increased blood creatinine") == [
        ("increased blood creatinine", "serum_creatinine_increased")]


def test_344_a_lower_to_upper_case_join_is_a_word_start():
    """openFDA's own text glues a heading to its first word ("RenalElevations"):
    the glue is in the source field, not in our normalisation (#344). A capital
    right after a lower-case letter starts a word, so the 3 corpus readings come
    back."""
    assert _terms("Hepatic/RenalElevations of serum creatinine and BUN") == [
        ("Elevations of serum creatinine", "serum_creatinine_increased")]


@pytest.mark.parametrize(("text", "term"), [
    ("hepaticDecreased serum potassium", "serum_potassium_decreased"),  # _DOWN
    ("aProlonged INR", "inr_increased"),                                 # _PROLONG
])
def test_344_the_join_starts_every_direction_word(text, term):
    """`_DOWN` and `_PROLONG` share `_WORD_START` with `_UP`; each is pinned so a
    hand edit back to a bare `\\b` on one of them fails a test."""
    assert [t for _, t in _terms(text)] == [term]


@pytest.mark.parametrize("text", [
    "TRISENOX serum potassium",          # "RISE" after the capital "T"
    "THE FOLLOWING serum potassium",     # "LOW" after the capital "L"
])
def test_344_a_capital_after_a_capital_is_no_word_start(text):
    """The patterns are case-insensitive; the join rule must not be, or every
    all-capitals word would start a direction word anywhere inside it."""
    assert _terms(text) == []


@pytest.mark.parametrize("text", [
    "Potassium-sparing diuretics mayincrease serum potassium",
    "alkalinephosphataseincreased, blood creatinine",
])
def test_glued_text_with_no_case_mark_is_a_known_loss_of_the_word_start_rule(text):
    """HARM DIRECTION, accepted: these 3 corpus readings are true, but openFDA's
    text glues the direction word to the word before with no mark of a word start
    (#344). Reading mid-word again would bring back the 40 wrong ones of PR #343."""
    assert _terms(text) == []


@pytest.mark.parametrize("text", [
    "Discontinue fondaparinux sodium if the platelet count falls below 100,000/mm 3.",
    "Deferasirox is contraindicated in patients with platelet counts below 50 x 10 9 /L.",
    "Platelet counts below 100,000/uL occurred in 84 patients.",
])
def test_345_below_is_not_a_direction_word(text):
    """A DECISION, measured (#345, owner 2026-12-06): "below" would bring 346
    readings, 188 of them stopping rules and 69 contraindication or caution
    thresholds. Every one of the 247 labels with a new `causes` reading already
    reads platelets-low another way, so none would add a drug-level statement.
    The observed effects (86, like the third text) are a known, accepted loss."""
    assert _terms(text) == []


@pytest.mark.parametrize("text", [
    # The four corpus separators, each from a corpus wording (607 readings).
    "Table 4: Non-Hemorrhagic Treatment Emergent Adverse Events",
    "Non-bleeding adverse reactions reported in >=5% of rivaroxaban-treated patients",
    "Non -Bleeding Adverse Reactions",
    "patients reporting non- hemorrhagic adverse reactions",
    "patients with hematological malignancy or HIV and non-neutropenic patients",
    "Hematologic: non thrombocytopenic purpura, eosinophilia",
    # " - " is not in the corpus, but the regex admits it and `_NON_REACH` is sized for it
    "non - hemorrhagic events",
    # ... and every other condition-word term the same way (written for the test)
    "non-hyperkalemic patients",
    "non-hypokalemic, non-hyponatremic patients",
    "non-agranulocytotic fever",
    "non-acute renal failure",
])
def test_304_a_term_negated_by_non_is_refused(text):
    """ "non-hemorrhagic" names what is NOT bleeding (#304: a "Non-Hemorrhagic"
    table caption read `causes` in the tuned sample). `\\b` takes the hyphen for a
    word start, so the term matched inside its own negation."""
    assert _terms(text) == []


@pytest.mark.parametrize("text, found", [
    # a word BETWEEN "non" and the term: "non-major bleeding" IS bleeding
    ("clinically relevant non-major bleeding", [("bleeding", "bleeding")]),
    # only the negated item goes; its neighbour stays
    ("thrombocytopenic or non-thrombocytopenic purpura",
     [("thrombocytopenic", "thrombocytopenia")]),
    ("separated into hemorrhagic and non-hemorrhagic events",
     [("hemorrhagic", "bleeding")]),
    # "non" must start a word: the tail of "phenomenon" negates nothing
    ("Raynaud phenomenon hemorrhage", [("hemorrhage", "bleeding")]),
    # "none." before a sentence end is no "non" + separator. (The sentence-start
    # clip in `find_terms` is a guard no splitter rule can reach today: every rule
    # leaves a character the separator does not take between "non" and the term.)
    ("Grade 3 was seen in none. Bleeding occurred.", [("Bleeding", "bleeding")]),
])
def test_304_non_refuses_only_the_word_it_negates(text, found):
    assert _terms(text) == found


def test_308_an_abbreviation_dot_does_not_end_the_sentence():
    """The splitter's abbreviation list applies to terms too: "vs." ends nothing."""
    text = "An increase vs. Placebo in serum creatinine was seen."
    assert _terms(text) == [
        ("increase vs. Placebo in serum creatinine", "serum_creatinine_increased")]


def test_308_an_html_entity_does_not_end_the_sentence():
    """Table wordings keep raw entities, and the ";" of "&gt;" before a digit looked
    like a sentence end: 36 adverse-reaction table rows of the corpus lost this
    term, and with it the whole reading (PR #338 review)."""
    text = ("<table><tr><td>Serum creatinine (&gt; 33% increase from baseline and "
            "&gt; ULN)</td><td>12 (4.1)</td></tr></table>")
    assert _terms(text) == [
        ("creatinine (&gt; 33% increase", "serum_creatinine_increased")]


def test_the_sentences_are_split_once_per_wording(monkeypatch):
    """`find_terms` and `spl_lab_read.read_wording` both need the sentence starts
    of the wording in hand; the second asker gets the first one's answer."""
    from drugref.ingest import spl_lab_read
    calls = []
    real = t.scope_index
    monkeypatch.setattr(
        t, "scope_index", lambda text: calls.append(1) or real(text))
    readings = spl_lab_read.read_wording(
        "Hyperkalemia may occur. It was split once.",
        directions={"hyperkalemia": "high"})
    assert len(readings) == 1 and len(calls) == 1


def test_every_term_has_a_prefilter():
    assert set(t.TERM_KEYWORDS) == set(t.TERM_PATTERNS)


@pytest.mark.parametrize("term", sorted(t.TERM_PATTERNS))
def test_each_keyword_is_necessary(term):
    """A prefilter keyword the pattern does not require would drop real mentions
    silently. Strip every keyword out of a text that matches: it must stop matching."""
    samples = {
        "hyperkalemia": "Hyperkalemia",
        "serum_potassium_increased": "serum potassium increased",
        "hypokalemia": "hypokalaemic",
        "serum_potassium_decreased": "low serum potassium",
        "hyponatremia": "hyponatraemia",
        "siadh": "SIADH or syndrome of inappropriate anti-diuretic hormone",
        "acute_kidney_injury": "acute renal failure",
        "serum_creatinine_increased": "serum creatinine may rise",
        "bleeding": "bleeding haemorrhage",
        "inr_increased": "increased INR, prolonged prothrombin time, raised "
                         "international normalized ratio",
        "neutropenia": "neutropenia",
        "agranulocytosis": "agranulocytosis",
        "thrombocytopenia": "thrombocytopenia",
        "platelet_count_decreased": "platelet counts decreased"}
    text = samples[term]
    assert t.TERM_PATTERNS[term].search(text)
    stripped = text.lower()
    for keyword in t.TERM_KEYWORDS[term]:
        stripped = stripped.replace(keyword, " ")
    assert not t.TERM_PATTERNS[term].search(stripped)


def test_the_python_vocabulary_is_the_tables(conn):
    """The second home: a term the reader can produce and the table lacks would
    abort the ingest at its first row (the FK); one the table has and the reader
    never finds is a term no label can ever be read as."""
    table = {term for (term,) in conn.execute(
        "SELECT term_id FROM drugref.lab_effect_term")}
    assert set(t.TERM_PATTERNS) == table
