"""The step-3 measurement tools: the test-set comparison and the precision sample.

DB-gated where they read views; the real runs need the full corpus and live in the
results record. What is pinned here is each verdict's rule and the sample's
stratification.
"""
import pytest

from tests import class_profile_world as w
from tests import lab_effect_world as lw
from tools import lab_effect_sample as sample
from tools import lab_effect_testset as testset
from tools.lab_effect_survey import TEST_SET


def test_every_test_set_effect_and_role_has_a_key():
    assert {e for e, _, _ in TEST_SET} == set(testset.EFFECT_KEY)
    assert {r for _, r, _ in TEST_SET} <= set(testset.ROLE_KEY)


def test_every_effect_key_is_a_seeded_analyte(conn):
    analytes = {a for (a,) in conn.execute("SELECT analyte_code FROM drugref.lab_analyte")}
    assert {a for a, _ in testset.EFFECT_KEY.values()} <= analytes


def _verdicts(conn):
    return {(row["effect"], row["drug"]): row["verdict"]
            for row in testset.compare(conn)}


def test_the_verdicts(conn):
    r = w.run(conn)
    lisinopril, furosemide = w.moiety(conn, r, "lisinopril"), w.moiety(conn, r, "furosemide")
    w.moiety(conn, r, "bumetanide")
    run = lw.lab_run(conn)
    for set_id, drug, term, role in (("a", lisinopril, "hyperkalemia", "causes"),
                                     ("b", furosemide, "hypokalemia", "monitoring")):
        lw.label(conn, run, set_id, drug)
        lw.section(conn, run, set_id, "warnings", set_id)
        lw.reading(conn, run, set_id, term, role_read=role)
    got = _verdicts(conn)
    assert got[("potassium high", "lisinopril")] == "reproduced"
    assert got[("potassium low", "furosemide")] == "contradicted"
    assert got[("potassium low", "bumetanide")] == "missing"
    assert got[("potassium high", "ramipril")] == "not_in_registry"


@pytest.mark.parametrize("n, strata, expected", [
    (100, 9, [12] + [11] * 8), (9, 9, [1] * 9), (3, 9, [1, 1, 1] + [0] * 6)])
def test_the_sample_shares(n, strata, expected):
    assert sample.shares(n, strata) == expected
    assert sum(sample.shares(n, strata)) == n


def test_the_draw_is_stratified_by_section_and_resolved_only(conn):
    r = w.run(conn)
    drug = w.moiety(conn, r, "lisinopril")
    run = lw.lab_run(conn)
    lw.label(conn, run, "a", drug)
    lw.label(conn, run, "u", None)                       # unresolved: never drawn
    for section, key in (("warnings", "k1"), ("adverse_reactions", "k2")):
        lw.section(conn, run, "a", section, key)
        lw.reading(conn, run, key, "hyperkalemia")
    lw.section(conn, run, "u", "boxed_warning", "k3")
    lw.reading(conn, run, "k3", "hyperkalemia")
    rows = sample.draw(conn, 18, "seed")
    assert sorted(row["section"] for row in rows) == ["adverse_reactions", "warnings"]
    assert {row["subject"] for row in rows} == {"lisinopril"}
    assert sample.draw(conn, 18, "seed") == rows          # seeded: reproducible


def test_the_marked_window_is_centred_on_the_term():
    """A table scope runs to 130k characters: a window cut from the scope START lost
    the term entirely on six of the first sample's eleven table rows."""
    text = "x" * 5000 + "TERM" + "y" * 5000
    window = sample.marked(text, 0, len(text), 5000, 5004, width=10)
    assert window == "x" * 10 + "[[TERM]]" + "y" * 10
    assert sample.marked("ab TERM cd", 3, 10, 3, 7) == "[[TERM]] cd"
