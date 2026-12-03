# tests/test_lab_effect_survey.py
"""The pure parts of `tools/lab_effect_survey.py` (issue #294's source survey).

The real run reads 14 openFDA partitions (~9 GB uncompressed) and cannot run
here; what is pinned is the grading rule every published figure rests on (which
label section counts as the STRONGEST statement of an effect), what each effect
pattern does and does not match, and the per-substance aggregation, run over a
one-partition zip built in `tmp_path`.
"""
import json
import zipfile

import pytest

from tools.lab_effect_survey import (
    EFFECTS,
    label_subject,
    load_subjects,
    main,
    single_substance,
    skip_reason,
    strongest_section,
    subjects_from_rows,
    survey,
)


def _label(**sections):
    """An openFDA record carries each section as a LIST of strings."""
    return {key: [text] for key, text in sections.items()}


def test_the_boxed_warning_outranks_the_adverse_reaction_list():
    record = _label(
        adverse_reactions="Hyperkalemia occurred in 2% of patients.",
        boxed_warning="Fatal hyperkalemia has been reported.",
    )
    assert strongest_section(record, EFFECTS["potassium high"]) == "boxed_warning"


def test_a_label_that_never_names_the_effect_has_no_section():
    record = _label(adverse_reactions="Headache, dizziness.")
    assert strongest_section(record, EFFECTS["potassium high"]) is None


def test_the_interference_section_is_not_a_physiological_grade():
    """A false laboratory reading is the fourth role (ReportTriage#36), so the
    section that states it must never be read as the drug CAUSING the change."""
    record = _label(drug_and_or_laboratory_test_interactions=(
        "May cause falsely elevated serum potassium on some analysers."))
    assert strongest_section(record, EFFECTS["potassium high"]) is None


def test_hyponatraemia_is_matched_through_siadh_too():
    record = _label(warnings_and_cautions="Cases of SIADH have been reported.")
    assert strongest_section(record, EFFECTS["sodium low"]) == "warnings_and_cautions"


def test_single_substance_reads_openfdas_substance_list():
    assert single_substance({"openfda": {"substance_name": ["SPIRONOLACTONE"]}}) == "spironolactone"
    assert single_substance({"openfda": {"substance_name": ["A", "B"]}}) is None
    assert single_substance({}) is None


# --- each fixed pattern: one true positive and the false positive it now rejects


def _mentions(effect: str, text: str) -> bool:
    return strongest_section(_label(warnings=text), EFFECTS[effect]) is not None


def test_a_potassium_salt_in_the_product_name_is_not_a_potassium_effect():
    """Losartan potassium and diclofenac potassium are test-set drugs: matching
    the salt word would grade them on their own name, not on an effect."""
    assert not _mentions("potassium high", "Losartan potassium tablets may increase the risk.")
    assert not _mentions("potassium low", "Losartan potassium lowers blood pressure.")


def test_potassium_is_read_in_both_word_orders():
    assert _mentions("potassium high", "Serum potassium may be elevated.")
    assert _mentions("potassium high", "May cause an increase in serum potassium.")
    assert _mentions("potassium low", "Low serum potassium has been reported.")
    assert _mentions("potassium low", "Decreases in blood potassium occurred.")


def test_creatinine_clearance_dosing_text_is_not_a_creatinine_rise():
    assert not _mentions("creatinine high", (
        "In patients with creatinine clearance below 30 mL/min, increase the interval."))
    assert not _mentions("creatinine high", "creatinine kinase elevations")
    assert _mentions("creatinine high", "Increases in serum creatinine were observed.")


def test_platelet_aggregation_is_not_a_low_platelet_count():
    assert not _mentions("platelets low", "Inhibits platelet aggregation; low-dose aspirin.")
    assert _mentions("platelets low", "Platelet counts decreased in 3% of patients.")


def test_inr_reads_no_direction_by_design():
    """Pinned, not a bug: for the warfarin role any INR mention counts."""
    assert _mentions("INR high", "A decreased INR may occur.")


# --- skip reasons: an unkeyed label is not a combination product


def test_each_skip_reason_is_told_apart():
    rx = {"product_type": ["HUMAN PRESCRIPTION DRUG"]}
    assert skip_reason({}) == "no_openfda_block"
    assert skip_reason({"openfda": {"product_type": ["HUMAN OTC DRUG"],
                                    "substance_name": ["X"]}}) == "not_prescription"
    assert skip_reason({"openfda": rx}) == "no_substance_name"
    assert skip_reason({"openfda": {**rx, "substance_name": ["A", "B"]}}) == "combination"
    assert skip_reason({"openfda": {**rx, "substance_name": ["A"]}}) is None


# --- survey(): the per-substance aggregation every published figure rests on


def _rx(substance, **sections):
    return {"openfda": {"product_type": ["HUMAN PRESCRIPTION DRUG"],
                        "substance_name": [substance]}, **_label(**sections)}


def _partition(tmp_path, records):
    path = tmp_path / "part.json.zip"
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("part.json", json.dumps({"results": records}))
    return path


def test_survey_grades_a_substance_by_its_strongest_label(tmp_path):
    path = _partition(tmp_path, [
        _rx("LOSARTAN POTASSIUM", adverse_reactions="Hyperkalemia occurred."),
        _rx("LOSARTAN POTASSIUM", boxed_warning="Hyperkalemia may be fatal."),
        {"openfda": {"product_type": ["HUMAN OTC DRUG"], "substance_name": ["IBUPROFEN"]},
         **_label(boxed_warning="Hyperkalemia.")},
        {"openfda": {"product_type": ["HUMAN PRESCRIPTION DRUG"],
                     "substance_name": ["A", "B"]}, **_label(boxed_warning="Hyperkalemia.")},
        _label(boxed_warning="Hyperkalemia."),
    ])
    result = survey([path])
    assert result["records_read"] == 5
    assert result["single_substance_rx_labels"] == 2
    assert result["single_substance_rx_substances"] == 1
    assert result["skipped"] == {"no_openfda_block": 1, "not_prescription": 1,
                                 "no_substance_name": 0, "combination": 1}
    assert result["unkeyed_with_prescription_sections"] == 1
    # counted once per SUBSTANCE, at its strongest section across both labels
    assert result["by_effect"]["potassium high"]["any_mention"] == 1
    assert result["by_effect"]["potassium high"]["by_strongest_section"]["boxed_warning"] == 1
    losartan = result["test_set"][0]["drugs"]["losartan"]
    assert losartan == {"substances": ["losartan potassium"], "strongest": "boxed_warning"}
    # a prefix with no kept substance says so, distinct from "no mention"
    assert result["test_set"][0]["drugs"]["lisinopril"] == {"substances": [],
                                                           "strongest": None}


def test_main_refuses_a_partition_given_twice(tmp_path):
    path = str(_partition(tmp_path, [_rx("X")]))
    assert main([path, path]) == 2


def test_main_refuses_a_run_that_never_saw_a_ranked_section(tmp_path):
    """Zeros from a misspelt field name must not pass for real zeros."""
    assert main([str(_partition(tmp_path, [_rx("X", warnings="None.")]))]) == 1


# --- #301: the population resolved through the lab ingest's subject rule


def _keyed(set_id, product_type="HUMAN PRESCRIPTION DRUG", **sections):
    return {"set_id": set_id, "version": "1",
            "openfda": {"product_type": [product_type], "substance_name": ["X"]},
            **_label(**sections)}


def _unkeyed(set_id, **sections):
    return {"set_id": set_id, "version": "1", **_label(**sections)}


#: What `load_subjects` returns: (set_id, version) -> (resolution, name or None).
SUBJECTS = subjects_from_rows([
    ("k", "1", "openfda_unii", "Losartan Potassium"),
    ("u", "1", "dailymed_active_moiety", "Losartan"),
    ("s", "1", "dailymed_active_substance", "Heparin Sodium"),
    ("a", "1", "absent_from_dailymed", None),
    ("c", "1", "combination", None),
    ("x", "1", "unresolved", None),
])


def test_subjects_from_rows_names_only_the_resolving_routes():
    assert SUBJECTS[("u", "1")] == ("dailymed_active_moiety", "losartan")
    assert SUBJECTS[("a", "1")] == ("absent_from_dailymed", None)


def test_subjects_from_rows_refuses_a_name_on_a_route_that_resolves_nothing():
    """db/093's CHECK makes it unrepresentable; a hand-made map must not sneak it in."""
    with pytest.raises(ValueError):
        subjects_from_rows([("a", "1", "absent_from_dailymed", "Losartan")])
    with pytest.raises(ValueError):
        subjects_from_rows([("u", "1", "dailymed_active_moiety", None)])


def test_without_subjects_the_label_is_keyed_by_openfda_as_before():
    assert label_subject(_rx("LOSARTAN POTASSIUM")) == ("losartan potassium",
                                                        "openfda_substance_name")
    assert label_subject(_label(boxed_warning="x")) == (None, "no_openfda_block")


def test_with_subjects_every_label_takes_the_ingest_subject():
    assert label_subject(_keyed("k"), SUBJECTS) == ("losartan potassium", "openfda_unii")
    assert label_subject(_unkeyed("u"), SUBJECTS) == ("losartan", "dailymed_active_moiety")
    assert label_subject(_unkeyed("s"), SUBJECTS) == ("heparin sodium",
                                                      "dailymed_active_substance")
    for set_id, reason in (("a", "absent_from_dailymed"), ("c", "combination"),
                           ("x", "unresolved")):
        assert label_subject(_unkeyed(set_id), SUBJECTS) == (None, reason)


def test_a_keyed_otc_label_stays_skipped_whatever_the_map_says():
    assert label_subject(_keyed("k", "HUMAN OTC DRUG"), SUBJECTS) == (None,
                                                                      "not_prescription")


def test_subjects_from_rows_refuses_what_db093_cannot_hold():
    """A repeated label (two runs side by side), a resolution the ingest never
    writes, or a blank name would each make a label vanish or double silently."""
    for rows in ([("a", "1", "unresolved", None), ("a", "1", "unresolved", None)],
                 [("a", "1", "made_up_route", None)],
                 [("u", "1", "dailymed_active_moiety", "")]):
        with pytest.raises(ValueError):
            subjects_from_rows(rows)


def test_a_label_the_ingest_did_not_hold_is_counted_not_guessed():
    """Another export (a different version) must not borrow this run's subjects."""
    assert label_subject(_unkeyed("zz", boxed_warning="x"), SUBJECTS) == (None,
                                                                          "not_in_ingest")
    assert label_subject({**_unkeyed("u", boxed_warning="x"), "version": "2"},
                         SUBJECTS) == (None, "not_in_ingest")


def test_a_label_with_no_section_is_what_the_ingest_dropped_not_a_mismatch():
    """The ingest drops it as `no_section` (blank text counts as absent), so on the
    SAME export it must not inflate `not_in_ingest`, the export-mismatch signal."""
    assert label_subject(_unkeyed("zz"), SUBJECTS) == (None, "no_section")
    assert label_subject(_unkeyed("zz", warnings=" "), SUBJECTS) == (None, "no_section")


def test_the_resolved_survey_counts_each_route_and_each_skip(tmp_path):
    path = _partition(tmp_path, [
        _keyed("k", boxed_warning="Hyperkalemia."),
        _unkeyed("u", adverse_reactions="Hyperkalemia."),
        _unkeyed("a", boxed_warning="Hyperkalemia."),
        _keyed("o", "HUMAN OTC DRUG", warnings="Hyperkalemia."),
        _unkeyed("zz", boxed_warning="Hyperkalemia."),
        _unkeyed("nn"),
    ])
    result = survey([path], SUBJECTS)
    assert result["population"] == "ingest_resolved"
    assert result["single_substance_rx_labels"] == 2
    assert result["kept_by_route"] == {"openfda_unii": 1, "dailymed_active_moiety": 1,
                                       "dailymed_active_substance": 0}
    assert result["skipped"] == {"not_prescription": 1, "no_section": 1,
                                 "absent_from_dailymed": 1, "unresolved": 0,
                                 "combination": 0, "not_in_ingest": 1}
    # the unkeyed boxed-warning labels are still skipped, so the gap stays visible
    assert result["unkeyed_with_prescription_sections"] == 2
    assert result["test_set"][0]["drugs"]["losartan"] == {
        "substances": ["losartan", "losartan potassium"], "strongest": "boxed_warning"}


def _main_with_subjects(monkeypatch, tmp_path, subjects, records, dsn="x"):
    """`main --dsn` with the database replaced by `subjects`."""
    import contextlib

    import tools.lab_effect_survey as tool
    monkeypatch.setattr(tool.db, "connect", lambda dsn: contextlib.nullcontext())
    monkeypatch.setattr(tool, "load_subjects", lambda conn: subjects)
    return main(["--dsn", dsn, str(_partition(tmp_path, records))])


#: Carries every ranked section, so main's "section never seen" refusal stays quiet.
_ALL = {f: "Hyperkalemia." for f in ("boxed_warning", "warnings_and_cautions",
        "warnings", "precautions", "laboratory_tests", "drug_interactions",
        "adverse_reactions", "adverse_reactions_table")}


def test_main_with_a_dsn_surveys_the_resolved_population(monkeypatch, tmp_path, capsys):
    assert _main_with_subjects(monkeypatch, tmp_path, SUBJECTS,
                               [_unkeyed("u", **_ALL)]) == 0
    assert json.loads(capsys.readouterr().out)["population"] == "ingest_resolved"


def test_main_refuses_an_empty_subject_table(monkeypatch, tmp_path, capsys):
    assert _main_with_subjects(monkeypatch, tmp_path, {}, [_unkeyed("u", **_ALL)]) == 1
    assert "no SPL_LAB subjects" in capsys.readouterr().err


def test_main_refuses_a_blank_dsn_rather_than_falling_back(monkeypatch, tmp_path):
    """`--dsn "$UNSET_VAR"` must not quietly run the openFDA-keyed survey."""
    assert _main_with_subjects(monkeypatch, tmp_path, SUBJECTS,
                               [_unkeyed("u", **_ALL)], dsn=" ") == 2


def test_main_refuses_labels_the_ingest_does_not_hold(monkeypatch, tmp_path, capsys):
    """A database built over another export must not pass for this one."""
    assert _main_with_subjects(monkeypatch, tmp_path, SUBJECTS,
                               [_unkeyed("u", **_ALL), _unkeyed("zz", **_ALL)]) == 1
    assert "not_in_ingest" in capsys.readouterr().err


def test_the_subjects_are_read_from_the_lab_ingest(conn):
    from tests import class_profile_world as w
    from tests import lab_effect_world as lw
    r = w.run(conn)
    drug = w.moiety(conn, r, "lisinopril")
    run = lw.lab_run(conn)
    lw.label(conn, run, "a", drug)
    lw.label(conn, run, "u", None)
    assert load_subjects(conn) == {("a", "1"): ("openfda_unii", "lisinopril"),
                                   ("u", "1"): ("unresolved", None)}
