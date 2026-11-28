"""spl_lab: one pass over openFDA for the lab ingest (#294 step 3). Pure, no DB.

Every record is either a kept label or counted under one skip reason; a kept
label carries one wording per ranked section it has, and the wordings are
de-duplicated across labels AND sections.
"""
import json
import zipfile

import pytest

from drugref.ingest import spl, spl_lab

RX = {"product_type": ["HUMAN PRESCRIPTION DRUG"], "unii": ["U1"]}


def _partition(tmp_path, records, name="drug-label-0001-of-0001.json.zip"):
    path = tmp_path / name
    with zipfile.ZipFile(path, "w") as archive:
        archive.writestr("x.json", json.dumps({"results": records}))
    return path


def _record(set_id, openfda=RX, **sections):
    return {"set_id": set_id, "version": "1", "effective_time": "20260101",
            "openfda": openfda, **{k: [v] for k, v in sections.items()}}


def test_the_sections_are_the_grade_table(conn):
    """The second home of db/089's lab_effect_section, in rank order."""
    assert spl_lab.SECTIONS == tuple(s for (s,) in conn.execute(
        "SELECT section FROM drugref.lab_effect_section ORDER BY section_rank"))


def test_a_corpus_adds_up(tmp_path):
    corpus = spl_lab.read_corpus([_partition(tmp_path, [
        _record("a", warnings=" Hyperkalemia  may occur. ",
                adverse_reactions="6 ADVERSE REACTIONS thrombocytopenia"),
        # same wording as "a"'s warnings, in another section: one wording
        _record("b", precautions="Hyperkalemia may occur."),
        _record("c", openfda={"product_type": ["HUMAN OTC DRUG"]},
                warnings="Stop use if bleeding"),
        _record("d", openfda={}, boxed_warning="WARNING: bleeding"),
        _record("e", description="no ranked section"),
    ])])
    assert corpus.records == 5
    assert [label.set_id for label in corpus.labels] == ["a", "b", "d"]
    assert corpus.skipped == {"not_prescription": 1, "no_section": 1}
    assert len(corpus.wordings) == 3
    a = corpus.labels[0]
    assert [section for section, _ in a.sections] == ["warnings", "adverse_reactions"]
    assert corpus.labels[1].sections[0][1] == a.sections[0][1]
    # wordings are stored NORMALISED: offsets index the normalised text
    assert corpus.wordings[a.sections[0][1]] == "Hyperkalemia may occur."
    assert a.uniis == ("U1",)
    assert corpus.labels[2].uniis == ()  # an unkeyed label: DailyMed must resolve it


def test_a_corpus_that_does_not_add_up_is_refused():
    with pytest.raises(ValueError, match="records"):
        spl_lab.LabCorpus(records=2, labels=(), wordings={}, skipped={"no_section": 1})


def test_a_label_naming_an_unknown_wording_is_refused():
    label = spl_lab.LabLabel(set_id="a", version="1", effective_time=None, uniis=(),
                             sections=(("warnings", "k"),))
    with pytest.raises(ValueError, match="wording"):
        spl_lab.LabCorpus(records=1, labels=(label,), wordings={}, skipped={})


def test_nothing_read_is_refused(tmp_path):
    corpus = spl_lab.read_corpus([_partition(tmp_path, [_record("e")])])
    with pytest.raises(ValueError, match="no label"):
        spl_lab.check_something_was_read(corpus)


def test_the_wording_key_is_the_ddi_ingests():
    """One digest rule for both ingests (spl.section_key)."""
    assert spl_lab.wording_key(" a  b ") == spl.section_key("a b")
