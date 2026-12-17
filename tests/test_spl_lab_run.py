"""The lab-effect orchestrator, end to end (#294 step 3). DB-gated.

Reuses the DDI suite's real-shaped corpus (tests/test_spl_run.py: label identity
from openFDA, prose-free DailyMed ingredient skeletons) with SYNTHESISED section
text, so the readers, the DailyMed recovery and the subject rule run for real.
Fixture labels 0 and 4-7 are real combination products (two or more active
moieties); `_registry` withholds label 3's salt UNII so its subject resolves through
DailyMed's active moiety instead.
"""
import json
import zipfile

import psycopg
import pytest

from drugref.ingest import spl, spl_lab_run, spl_match
from tests import class_profile_world as w
from tests.test_spl_run import (
    LABELS, WARFARIN, _dailymed_part, _fixture_uniis, _seed_registry)

WARNINGS = "Hyperkalemia may occur in patients receiving warfarin."
ADVERSE = "6 ADVERSE REACTIONS Hematologic: thrombocytopenia."


def _partition(path, extra=(), warnings=WARNINGS):
    records = [
        {"set_id": label["set_id"], "version": label["version"],
         "effective_time": label["effective_time"],
         "openfda": {"unii": label["uniis"], "product_type": [label["product_type"]]},
         "warnings": [warnings], "adverse_reactions": [ADVERSE]}
        for label in LABELS]
    records += [
        {"set_id": "otc-1", "version": "1",
         "openfda": {"unii": [], "product_type": ["HUMAN OTC DRUG"]},
         "warnings": ["Stop use if bleeding occurs."]},
        {"set_id": "none-1", "version": "1", "description": ["no ranked section"]},
        *extra]
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("x.json", json.dumps({"results": records}))


@pytest.fixture
def corpus(tmp_path):
    openfda = tmp_path / "OPENFDA"
    openfda.mkdir()
    _partition(openfda / "drug-label-0001-of-0001.json.zip")
    part = tmp_path / "dm_spl_release_human_rx_part1.zip"
    _dailymed_part(part, [label["set_id"] for label in LABELS])
    return openfda, [part]


@pytest.fixture
def _clean(conn):
    yield
    conn.execute(
        "TRUNCATE drugref.spl_lab_wording_quote, drugref.spl_lab_effect_occurrence, "
        "drugref.spl_lab_label_section, "
        "drugref.spl_lab_label_subject, drugref.spl_lab_label, drugref.spl_lab_wording, "
        "drugref.open_question, drugref.identity_claim, drugref.substance_moiety, "
        "drugref.ingest_run CASCADE")
    conn.commit()


def _registry(conn):
    """Every fixture UNII but O1FF4DIV0D (label 3's salt): its openFDA UNII then
    resolves to nothing and DailyMed's active moiety (87LA6FU830) answers."""
    _seed_registry(conn, uniis=_fixture_uniis() - {"O1FF4DIV0D"})


def _ingest(conn, corpus):
    openfda, parts = corpus
    return spl_lab_run.ingest_spl_lab(conn, openfda_dir=openfda, dailymed_parts=parts,
                                      release="fixture")


def test_307_occurrence_rows_counts_each_decline_reason():
    """Pure (no database). The reason is counted for the run summary and NOT
    stored: db/091's CHECK keeps `role_rule` NULL on a `not_read` row."""
    rows, declined, skipped = spl_lab_run.occurrence_rows(
        {"k1": "Hyperkalemia.", "k2": "No cases of neutropenia were reported.",
         "k3": "Hyperkalemia may occur. Neutropenia."},
        directions={"hyperkalemia": "high", "neutropenia": "low"},
        vocab=None, class_vocab=None, own={})
    assert declined == {"no_rule": 2, "negated": 1}
    assert skipped == {}
    assert [row.role_rule for row in rows] == [None, None, "causes.verb", None]


def test_occurrence_rows_hands_each_wording_its_own_classes_and_counts_skips():
    """Pure. `own_classes` is keyed by wording: "NSAIDs" is skipped (and counted,
    by class name) only in the wording whose labels hold an NSAID."""
    nsaid = "c-nsaid"
    class_vocab = spl_match.build_vocabulary([spl_match.Entry(
        kind=spl_match.KIND_CLASS, key="NSAIDs", display="NSAIDs", class_uuid=nsaid)])
    text = "Bleeding may occur in patients receiving NSAIDs."
    rows, _, skipped = spl_lab_run.occurrence_rows(
        {"own": text, "other": text}, directions={"bleeding": "low"},
        vocab=spl_match.build_vocabulary([]), class_vocab=class_vocab, own={},
        own_classes={"own": frozenset({nsaid})})
    assert {row.text_key: row.co_medication_class_uuid for row in rows} == {
        "own": None, "other": nsaid}
    assert skipped == {"NSAIDs": 1}


def test_occurrence_rows_hands_the_reader_its_preferred_classes_and_analytes():
    """Pure. Both are run-wide (#356, #355): "ACE inhibitors" on two axes reads
    the preferred class, and a heading that is only the term's analyte reads no
    partner."""
    mesh, epc, potassium = "c-ace-mesh", "c-ace-epc", "u-potassium"
    class_vocab = spl_match.build_vocabulary([
        spl_match.Entry(kind=spl_match.KIND_CLASS, key="ACE inhibitors",
                        display=uuid, class_uuid=uuid) for uuid in (mesh, epc)])
    vocab = spl_match.build_vocabulary([spl_match.Entry(
        kind=spl_match.KIND_MOIETY, key="potassium", display="potassium",
        moiety_uuid=potassium)])
    rows, _, _ = spl_lab_run.occurrence_rows(
        {"a": "Hyperkalemia may occur in patients receiving ACE inhibitors.",
         "b": "Potassium: Hyperkalemia occurred."},
        directions={"hyperkalemia": "high"}, vocab=vocab, class_vocab=class_vocab,
        own={}, preferred_classes=frozenset({mesh}),
        analytes={"hyperkalemia": "potassium"})
    assert [(row.co_medication_moiety_uuid, row.co_medication_class_uuid)
            for row in rows] == [(None, mesh), (None, None)]


@pytest.mark.usefixtures("_clean")
def test_the_whole_path(conn, corpus):
    _registry(conn)
    summary = _ingest(conn, corpus)

    assert summary.records_read == len(LABELS) + 2
    assert summary.labels == len(LABELS)
    assert summary.skipped == {"not_prescription": 1, "no_section": 1}
    assert summary.wordings == 2                  # shared across all labels
    assert summary.label_sections == 2 * len(LABELS)
    assert summary.labels_by_resolution == {
        "combination": 5, "openfda_unii": 2, "dailymed_active_moiety": 1}
    assert summary.readings_by_role == {"causes": 2}
    assert summary.not_read_by_reason == {}

    run, finished = conn.execute(
        "SELECT ingest_run_id, finished_at IS NOT NULL FROM drugref.ingest_run "
        "WHERE source = 'SPL_LAB'").fetchone()
    assert finished
    # The co-medication cue reads warfarin; the AE heading reads the bare list.
    assert conn.execute(
        "SELECT term_id, role_read, role_rule, co_medication_moiety_uuid "
        "FROM drugref.spl_lab_effect_occurrence ORDER BY term_id").fetchall() == [
        ("hyperkalemia", "causes", "causes.verb", WARFARIN),
        ("thrombocytopenia", "causes", "causes.adverse_reactions_section", None)]
    # The read view states it for each resolved, single-drug label's subject only.
    drugs = {d for (d,) in conn.execute(
        "SELECT DISTINCT subject_uuid FROM drugref.lab_effect "
        "WHERE analyte_code = 'potassium' AND role = 'causes' "
        "AND co_medication_kind = 'moiety'")}
    resolved = 3
    assert len(drugs) == resolved
    # ... and the worklist asks about each.
    assert conn.execute(
        "SELECT count(*) FROM drugref.open_question "
        "WHERE gap_kind = 'unconfirmed_label_lab_effect'").fetchone()[0] >= resolved


@pytest.mark.usefixtures("_clean")
def test_a_class_holding_the_subject_is_not_the_co_medication(conn, tmp_path):
    """#304, end to end: the orchestrator reads `class_membership` and hands the
    reader each wording's own classes. Every registry drug but warfarin is made an
    NSAID here, so "NSAIDs" is the labels' own class; warfarin, no label's
    subject, is the only anticoagulant, so that class stays a partner (a run
    handing every wording EVERY class would skip it too)."""
    openfda = tmp_path / "OPENFDA"
    openfda.mkdir()
    _partition(openfda / "drug-label-0001-of-0001.json.zip", warnings=(
        "Hyperkalemia may occur in patients receiving NSAIDs and anticoagulants."))
    part = tmp_path / "dm_spl_release_human_rx_part1.zip"
    _dailymed_part(part, [label["set_id"] for label in LABELS])
    _registry(conn)
    run = conn.execute(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, "
        "writer) VALUES (%s, 'x', 'x', %s) RETURNING ingest_run_id",
        (spl.SOURCE, spl.WRITER)).fetchone()[0]
    nsaid = w.klass(conn, run, "Nonsteroidal Anti-inflammatory Drug [EPC]")
    anticoagulant = w.klass(conn, run, "Anticoagulant [EPC]")
    conn.execute("INSERT INTO drugref.class_membership "
                 "(moiety_uuid, class_uuid, relationship, ingest_run) "
                 "SELECT moiety_uuid, %s, 'has_EPC', %s FROM drugref.substance_moiety "
                 "WHERE moiety_uuid <> %s", (nsaid, run, WARFARIN))
    w.member(conn, run, WARFARIN, anticoagulant)
    conn.commit()
    said = []
    summary = spl_lab_run.ingest_spl_lab(
        conn, openfda_dir=openfda, dailymed_parts=[part], release="fixture",
        progress=said.append)
    assert conn.execute(
        "SELECT co_medication_moiety_uuid, co_medication_class_uuid "
        "FROM drugref.spl_lab_effect_occurrence WHERE term_id = 'hyperkalemia'"
    ).fetchall() == [(None, anticoagulant)]
    # The skip is counted, by class name, and said on the summary line.
    assert summary.own_class_skips == {"Nonsteroidal Anti-inflammatory Drug [EPC]": 1}
    assert "own class" in str(summary)
    # The class keys (aliases unmatched in this tiny registry) reach the progress
    # line, as on the SPL ingest.
    assert any("class match keys" in line and "PPI" in line for line in said)


@pytest.mark.usefixtures("_clean")
def test_the_run_reads_the_preferred_classes_and_the_analytes(conn, tmp_path):
    """#356 and #355, end to end. "Proton pump inhibitors" is stored on two axes
    here, and the run reads the MeSH class; the two other preferred classes are
    not in this registry, and the run says so. Potassium is a registry drug and
    the analyte of "hyperkalemia" (`lab_analyte`), so a heading that is only its
    name reads no partner."""
    openfda = tmp_path / "OPENFDA"
    openfda.mkdir()
    _partition(openfda / "drug-label-0001-of-0001.json.zip", warnings=(
        "Potassium: Hyperkalemia occurred in 2% of patients. Hypokalemia may "
        "occur in patients receiving proton pump inhibitors."))
    part = tmp_path / "dm_spl_release_human_rx_part1.zip"
    _dailymed_part(part, [label["set_id"] for label in LABELS])
    _registry(conn)
    run = conn.execute(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, "
        "writer) VALUES (%s, 'x', 'x', %s) RETURNING ingest_run_id",
        (spl.SOURCE, spl.WRITER)).fetchone()[0]
    conn.execute(
        "INSERT INTO drugref.substance_moiety (moiety_uuid, display_name, "
        "first_seen_ingest) VALUES (gen_random_uuid(), 'potassium', %s)", (run,))
    mesh = w.klass(conn, run, "Proton Pump Inhibitors", source="MeSH",
                   concept_type="PA")
    w.klass(conn, run, "Proton Pump Inhibitors [MoA]", concept_type="MoA")
    conn.commit()
    said = []
    spl_lab_run.ingest_spl_lab(
        conn, openfda_dir=openfda, dailymed_parts=[part], release="fixture",
        progress=said.append)
    assert conn.execute(
        "SELECT term_id, co_medication_moiety_uuid, co_medication_class_uuid "
        "FROM drugref.spl_lab_effect_occurrence WHERE term_id LIKE 'hyp%' "
        "ORDER BY term_id").fetchall() == [
        ("hyperkalemia", None, None), ("hypokalemia", None, mesh)]
    warning = [line for line in said if "WARNING" in line and "preferred" in line]
    assert len(warning) == 1
    assert "Monoamine Oxidase Inhibitors" in warning[0]
    assert "Proton Pump Inhibitors" not in warning[0]


@pytest.mark.usefixtures("_clean")
def test_a_rerun_rebuilds_rather_than_accumulates(conn, corpus):
    _seed_registry(conn)
    _ingest(conn, corpus)
    _ingest(conn, corpus)
    runs = conn.execute("SELECT count(DISTINCT ingest_run) FROM "
                        "drugref.spl_lab_effect_occurrence").fetchone()[0]
    assert runs == 1
    assert conn.execute("SELECT count(*) FROM drugref.spl_lab_effect_occurrence"
                        ).fetchone()[0] == 2


@pytest.mark.usefixtures("_clean")
def test_no_partitions_is_refused_before_a_run_exists(conn, corpus, tmp_path):
    _seed_registry(conn)
    with pytest.raises(ValueError, match="no openFDA partitions"):
        spl_lab_run.ingest_spl_lab(conn, openfda_dir=tmp_path / "empty",
                                   dailymed_parts=corpus[1], release="x")
    assert conn.execute("SELECT count(*) FROM drugref.ingest_run "
                        "WHERE source = 'SPL_LAB'").fetchone()[0] == 0


#: Long enough that a +/-60 window fits the 25% budget (the fixture's own two
#: sections are ~50 characters, so they are never quoted).
LONG = ("Serum potassium should be monitored. " * 20) + "Hyperkalemia may occur."


@pytest.mark.usefixtures("_clean")
def test_quotes_are_written_and_never_for_a_drug_interactions_wording(conn, tmp_path):
    """db/094: a long warnings wording is quoted within budget; the same-length
    wording carried in drug_interactions is not (the DDI ingest quotes those)."""
    openfda = tmp_path / "OPENFDA"
    openfda.mkdir()
    _partition(openfda / "drug-label-0001-of-0001.json.zip", extra=[
        {"set_id": "long-1", "version": "1", "warnings": [LONG]},
        {"set_id": "di-1", "version": "1", "drug_interactions": ["Also: " + LONG]}])
    part = tmp_path / "dm_spl_release_human_rx_part1.zip"
    _dailymed_part(part, [label["set_id"] for label in LABELS])
    _seed_registry(conn)
    summary = _ingest(conn, (openfda, [part]))

    quoted = dict(conn.execute(
        "SELECT ls.section, sum(q.char_end - q.char_start) "
        "FROM drugref.spl_lab_wording_quote q JOIN drugref.spl_lab_label_section ls "
        "USING (ingest_run, source, text_key) GROUP BY ls.section").fetchall())
    assert set(quoted) == {"warnings"}
    assert 0 < quoted["warnings"] <= len(LONG) / 4
    assert summary.quotes >= 1 and summary.quoted_chars == quoted["warnings"]


@pytest.mark.usefixtures("_clean")
def test_307_a_run_reports_its_decline_reasons(conn, tmp_path):
    """The whole-path fixture declines nothing, so this run carries one bare term:
    its reason reaches the summary, and its stored `role_rule` passes db/091's
    CHECK as NULL."""
    openfda = tmp_path / "OPENFDA"
    openfda.mkdir()
    _partition(openfda / "drug-label-0001-of-0001.json.zip", extra=[
        {"set_id": "declined-1", "version": "1", "warnings": ["Hyperkalemia."]}])
    part = tmp_path / "dm_spl_release_human_rx_part1.zip"
    _dailymed_part(part, [label["set_id"] for label in LABELS])
    _seed_registry(conn)
    summary = _ingest(conn, (openfda, [part]))

    assert summary.not_read_by_reason == {"no_rule": 1}
    assert summary.readings_by_role["not_read"] == 1
    assert "not_read by reason {'no_rule': 1}" in str(summary)
    assert conn.execute(
        "SELECT role_rule FROM drugref.spl_lab_effect_occurrence "
        "WHERE role_read = 'not_read'").fetchall() == [(None,)]


@pytest.mark.usefixtures("_clean")
def test_an_empty_registry_is_refused(conn, corpus):
    with pytest.raises(ValueError, match="registry is empty"):
        _ingest(conn, corpus)


def test_an_autocommit_connection_is_refused(_migrated, corpus):
    with psycopg.connect(_migrated, autocommit=True) as auto:
        with pytest.raises(ValueError, match="autocommit"):
            _ingest(auto, corpus)


def test_own_moieties_are_per_wording():
    from drugref import spl_lab_evidence as ev
    from drugref.ingest import spl_lab
    labels = [spl_lab.LabLabel(set_id=s, version="1", effective_time=None, uniis=(),
                               sections=(("warnings", k),))
              for s, k in (("a", "k1"), ("b", "k1"), ("c", "k2"))]
    subjects = [ev.SubjectRow(set_id=s, version="1", moiety_uuid=m, resolution=r)
                for s, m, r in (("a", "m1", "openfda_unii"), ("b", "m2", "openfda_unii"),
                                ("c", None, "combination"))]
    assert spl_lab_run.own_moieties_by_wording(labels, subjects) == {
        "k1": frozenset({"m1", "m2"})}


def test_own_moieties_take_in_the_subjects_salt_name_siblings():
    """#304: a diclofenac label names "diclofenac sodium", a separate registry
    moiety until #67 links salt and base; it is still the label's own drug."""
    display = {"m-dic": "diclofenac", "m-dicna": "diclofenac sodium",
               "m-war": "warfarin", "m-dicK": "Diclofenac potassium"}
    assert spl_lab_run.with_salt_siblings(
        {"k1": frozenset({"m-dic"}), "k2": frozenset({"m-war"})}, display) == {
        "k1": frozenset({"m-dic", "m-dicna", "m-dicK"}), "k2": frozenset({"m-war"})}


def test_own_classes_are_the_classes_holding_a_wordings_own_drugs():
    """#304: a wording's own classes are every class one of its own drugs is a
    member of, so "patients treated with NSAIDs" on an NSAID label names no
    partner. A wording whose drugs belong to no class gets no entry."""
    membership = {"m-ibu": {"c-nsaid", "c-cox"}, "m-dic": {"c-nsaid"}}
    assert spl_lab_run.own_classes_by_wording(
        {"k1": frozenset({"m-ibu", "m-dic"}), "k2": frozenset({"m-war"})},
        membership) == {"k1": frozenset({"c-nsaid", "c-cox"})}


def test_a_counter_ion_first_word_is_not_a_salt_stem():
    """'potassium chloride' and 'potassium citrate' share a counter-ion, not a base
    drug: widening by it would make dozens of moieties 'own' (#304 review)."""
    display = {"m-kcl": "Potassium chloride", "m-kcit": "potassium citrate",
               "m-na": "sodium bicarbonate", "m-nacl": "Sodium chloride"}
    assert spl_lab_run.with_salt_siblings(
        {"k1": frozenset({"m-kcl"}), "k2": frozenset({"m-na"})}, display) == {
        "k1": frozenset({"m-kcl"}), "k2": frozenset({"m-na"})}
