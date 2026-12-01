"""`lab_effect_audit.direction_conflicts` and `drugref audit lab-effects` (#302 item 2).

DB-gated. A conflict is a drug the read view answers "yes" for, in a direction where
that drug's own live `does_not_hold` says "no". db/092's carve-out compares the two
rulings' directions EXACTLY, so `holds unspecified` against `does_not_hold high` (or
the reverse) is not carved out and nothing else reports it.
"""
import pytest

from drugref import cli_audit, curation_lab_effect, lab_effect_audit
from tests import class_profile_world as w


@pytest.fixture
def world(conn):
    """One drug in one class, no label readings: conflicts are between rulings."""
    r = w.run(conn)
    a, p = w.moiety(conn, r, "drugA"), w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    return conn, r, a, p


def _rule(conn, **kw):
    kw = dict(analyte_code="potassium", direction="high", role="causes",
              verdict="holds", reviewed_by="Dr X", reviewed_against="label") | kw
    return curation_lab_effect.record_lab_effect_ruling(conn, **kw)[0]


def test_no_rulings_no_conflicts(world):
    assert lab_effect_audit.direction_conflicts(world[0]) == []


def test_a_class_unspecified_holds_against_a_member_directed_no(world):
    """The issue's own example: the class row still answers "high" for the member."""
    conn, _r, a, p = world
    holds = _rule(conn, subject_class_uuid=p, direction="unspecified")
    no = _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold")
    assert lab_effect_audit.direction_conflicts(conn) == [{
        "moiety_uuid": a, "moiety_name": "drugA", "analyte_code": "potassium",
        "role": "causes", "query_direction": "high",
        "holds_id": holds, "holds_direction": "unspecified", "via_class_uuid": p,
        "via_class_name": "ClassP",
        "does_not_hold_id": no, "does_not_hold_direction": "high"}]


def test_a_class_directed_holds_against_a_member_unspecified_no(world):
    conn, _r, a, p = world
    _rule(conn, subject_class_uuid=p, direction="low")
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold",
          direction="unspecified")
    found = lab_effect_audit.direction_conflicts(conn)
    assert [(c["query_direction"], c["holds_direction"],
             c["does_not_hold_direction"]) for c in found] == [
        ("low", "low", "unspecified")]


def test_a_drug_own_rulings_can_conflict_too(world):
    conn, _r, a, _p = world
    _rule(conn, subject_moiety_uuid=a, direction="unspecified")
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold", direction="low")
    found = lab_effect_audit.direction_conflicts(conn)
    assert [(c["query_direction"], c["via_class_uuid"]) for c in found] == [
        ("low", None)]


def test_the_same_direction_is_a_carve_out_not_a_conflict(world):
    conn, _r, a, p = world
    _rule(conn, subject_class_uuid=p)
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold")
    assert lab_effect_audit.direction_conflicts(conn) == []


def test_opposite_directions_are_two_different_questions(world):
    conn, _r, a, p = world
    _rule(conn, subject_class_uuid=p, direction="high")
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold", direction="low")
    assert lab_effect_audit.direction_conflicts(conn) == []


@pytest.mark.parametrize("other", [
    {"role": "interferes"}, {"analyte_code": "sodium"}, {"verdict": "cannot_establish"},
    {"co_medication": True}])
def test_a_ruling_on_another_key_or_verdict_is_no_conflict(world, other):
    conn, r, a, p = world
    _rule(conn, subject_class_uuid=p, direction="unspecified")
    kw = dict(verdict="does_not_hold") | other
    if kw.pop("co_medication", False):
        kw["co_medication_moiety_uuid"] = w.moiety(conn, r, "drugE")
    _rule(conn, subject_moiety_uuid=a, **kw)
    assert lab_effect_audit.direction_conflicts(conn) == []


def test_a_withdrawn_class_ruling_conflicts_with_nothing(world):
    conn, _r, a, p = world
    _rule(conn, subject_class_uuid=p, direction="unspecified")
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold")
    _rule(conn, subject_class_uuid=p, direction="unspecified", verdict="withdrawn")
    assert lab_effect_audit.direction_conflicts(conn) == []


def test_a_withdrawn_drug_ruling_conflicts_with_nothing(world):
    """db/096: taking the drug's own "no" back is one way to settle a conflict."""
    conn, _r, a, p = world
    _rule(conn, subject_class_uuid=p, direction="unspecified")
    _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold")
    assert len(lab_effect_audit.direction_conflicts(conn)) == 1
    _rule(conn, subject_moiety_uuid=a, verdict="withdrawn")
    assert lab_effect_audit.direction_conflicts(conn) == []


def test_the_cli_lists_each_conflict_and_exits_3(world, capsys):
    conn, _r, a, p = world
    holds = _rule(conn, subject_class_uuid=p, direction="unspecified")
    no = _rule(conn, subject_moiety_uuid=a, verdict="does_not_hold")
    assert cli_audit.handle_lab_effects(conn, None) == 3
    out = capsys.readouterr().out
    assert "lab-effect direction conflicts: 1" in out
    assert "drugA" in out and "potassium high" in out
    assert f"ruling {holds}" in out and f"ruling {no}" in out
    assert "ClassP" in out


def test_the_cli_exits_0_when_there_is_none(world, capsys):
    assert cli_audit.handle_lab_effects(world[0], None) == 0
    assert "lab-effect direction conflicts: 0" in capsys.readouterr().out
