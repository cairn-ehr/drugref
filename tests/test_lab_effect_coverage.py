"""db/092 part 2: lab_effect_coverage -- "no statement" vs "no effect" (#294).

DB-gated. One test per state (design spec section 8), plus the precedence between
them. The whole point: only ruled_no_effect may ever read as "no effect";
examined_nothing_found and not_examined are unavailable context, never reassurance.
"""
import pytest

from drugref import curation_lab_effect
from tests import class_profile_world as w
from tests import lab_effect_world as lw


@pytest.fixture
def world(conn):
    r = w.run(conn)
    return conn, r, w.moiety(conn, r, "drugA")


def _state(conn, moiety, analyte="potassium", direction="high"):
    return conn.execute(
        "SELECT state FROM drugref.lab_effect_coverage WHERE moiety_uuid = %s "
        "AND analyte_code = %s AND direction = %s",
        (moiety, analyte, direction)).fetchone()[0]


def _rule(conn, **kw):
    kw = dict(analyte_code="potassium", direction="high", role="causes",
              verdict="holds", reviewed_by="Dr X", reviewed_against="label") | kw
    curation_lab_effect.record_lab_effect_ruling(conn, **kw)


def _labelled(conn, moiety, term=None):
    run = lw.lab_run(conn)
    lw.label(conn, run, f"set-{moiety}", moiety)
    lw.section(conn, run, f"set-{moiety}", "warnings", f"k-{moiety}")
    if term:
        lw.reading(conn, run, f"k-{moiety}", term)


def test_a_drug_with_no_label_is_not_examined_for_every_analyte(world):
    conn, _r, a = world
    rows = conn.execute("SELECT state, label_count FROM drugref.lab_effect_coverage "
                        "WHERE moiety_uuid = %s", (a,)).fetchall()
    assert len(rows) == 14 and set(rows) == {("not_examined", 0)}


def test_a_label_reading_is_stated(world):
    conn, _r, a = world
    _labelled(conn, a, "hyperkalemia")
    assert _state(conn, a) == "stated"


def test_a_label_read_with_nothing_for_an_analyte_is_examined_nothing_found(world):
    conn, _r, a = world
    _labelled(conn, a, "hyperkalemia")
    assert _state(conn, a, "sodium", "low") == "examined_nothing_found"
    assert conn.execute("SELECT label_count FROM drugref.lab_effect_coverage "
                        "WHERE moiety_uuid = %s AND analyte_code = 'sodium' "
                        "AND direction = 'low'", (a,)).fetchone() == (1,)


ROLES = ("causes", "more_dangerous", "monitoring", "interferes")


def _rule_out(conn, roles=ROLES, **kw):
    for role in roles:
        _rule(conn, role=role, verdict="does_not_hold", **kw)


def _ruled_out(conn, moiety):
    return conn.execute(
        "SELECT ruled_out_roles FROM drugref.lab_effect_coverage WHERE moiety_uuid = %s "
        "AND analyte_code = 'potassium' AND direction = 'high'", (moiety,)).fetchone()[0]


def test_a_moiety_ruled_out_in_every_role_is_ruled_no_effect(world):
    conn, _r, a = world
    _rule_out(conn, subject_moiety_uuid=a)
    assert _state(conn, a) == "ruled_no_effect"
    assert _ruled_out(conn, a) == list(ROLES)


def test_ruling_out_one_role_is_not_no_effect(world):
    """Spec 12.2: ruling out interference says nothing about causation."""
    conn, _r, a = world
    _labelled(conn, a)
    _rule_out(conn, roles=("interferes",), subject_moiety_uuid=a)
    assert _state(conn, a) == "examined_nothing_found"
    assert _ruled_out(conn, a) == ["interferes"]


def test_a_does_not_hold_with_a_co_medication_is_not_no_effect(world):
    """Spec 12.2: "not with drug B" is not "no effect"."""
    conn, r, a = world
    b = w.moiety(conn, r, "drugB")
    _rule_out(conn, subject_moiety_uuid=a, co_medication_moiety_uuid=b)
    assert _state(conn, a) == "not_examined"
    assert _ruled_out(conn, a) == []


def test_a_class_ruled_out_in_every_role_reaches_a_member(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p)
    assert _state(conn, a) == "ruled_no_effect"


def test_a_label_reading_outranks_a_class_does_not_hold(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _labelled(conn, a, "hyperkalemia")
    _rule_out(conn, subject_class_uuid=p)
    assert _state(conn, a) == "stated"


def test_cannot_establish_is_its_own_state(world):
    conn, _r, a = world
    _labelled(conn, a)
    _rule(conn, subject_moiety_uuid=a, verdict="cannot_establish")
    assert _state(conn, a) == "cannot_establish"


def test_a_member_own_cannot_establish_outranks_a_class_rule_out(world):
    """A drug-specific "the sources do not settle it" must not be overruled by a
    class-level "no": that would be reassurance the curator withheld."""
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p)
    _rule(conn, subject_moiety_uuid=a, verdict="cannot_establish")
    assert _state(conn, a) == "cannot_establish"


def test_a_corrected_rule_out_no_longer_counts(world):
    conn, _r, a = world
    _rule_out(conn, subject_moiety_uuid=a)
    _rule(conn, subject_moiety_uuid=a, verdict="cannot_establish")   # corrects causes
    assert _state(conn, a) == "cannot_establish"
    assert _ruled_out(conn, a) == ["more_dangerous", "monitoring", "interferes"]


def test_a_rule_out_in_one_direction_is_not_no_effect_in_the_other(world):
    conn, _r, a = world
    _rule_out(conn, subject_moiety_uuid=a, direction="low")
    assert (_state(conn, a, direction="low"), _state(conn, a)) == (
        "ruled_no_effect", "not_examined")


def test_an_unspecified_rule_out_is_no_effect_in_both_directions(world):
    conn, _r, a = world
    _rule_out(conn, subject_moiety_uuid=a, direction="unspecified")
    assert (_state(conn, a), _state(conn, a, direction="low")) == (
        "ruled_no_effect", "ruled_no_effect")


def test_ruling_out_another_role_leaves_the_label_statement_stated(world):
    """Spec 13.1: "does not interfere" leaves the label's "causes" reading standing,
    so coverage must not fall through to "label read, nothing found"."""
    conn, _r, a = world
    _labelled(conn, a, "hyperkalemia")
    _rule_out(conn, roles=("interferes",), subject_moiety_uuid=a)
    assert _state(conn, a) == "stated"


def test_the_other_direction_is_not_stated_by_a_ruling(world):
    conn, _r, a = world
    _rule(conn, subject_moiety_uuid=a)
    assert (_state(conn, a), _state(conn, a, direction="low")) == (
        "stated", "not_examined")


def test_an_unspecified_reading_states_both_directions(world):
    conn, _r, a = world
    run = lw.lab_run(conn)
    lw.label(conn, run, "s", a)
    lw.section(conn, run, "s", "warnings", "k")
    lw.reading(conn, run, "k", "inr_increased", direction_read="unspecified")
    assert (_state(conn, a, "inr", "high"), _state(conn, a, "inr", "low")) == (
        "stated", "stated")


def test_a_withdrawn_class_ruling_is_not_no_effect(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p)
    assert _state(conn, a) == "ruled_no_effect"
    for role in ROLES:
        _rule(conn, subject_class_uuid=p, role=role, verdict="withdrawn")
    assert _state(conn, a) != "ruled_no_effect"


def test_a_withdrawn_drug_ruling_counts_for_no_state(world):
    """db/096 (#302): a withdrawn drug ruling states nothing, so it is neither
    "cannot be established" nor one of the four roles of "no effect"."""
    conn, _r, a = world
    _rule(conn, subject_moiety_uuid=a, verdict="cannot_establish")
    assert _state(conn, a) == "cannot_establish"
    _rule(conn, subject_moiety_uuid=a, verdict="withdrawn")
    assert _state(conn, a) == "not_examined"
    _rule_out(conn, subject_moiety_uuid=a)
    assert _state(conn, a) == "ruled_no_effect"
    _rule(conn, subject_moiety_uuid=a, role="monitoring", verdict="withdrawn")
    assert _state(conn, a) == "not_examined"
    assert "monitoring" not in _ruled_out(conn, a)


# --- db/103 (#321): a class "no" covers only the members it snapshotted ------------
# Owner ruling 2026-12-19: a class does_not_hold rules a role out for a drug only if
# the drug was in the ruling's reach snapshot (curated_lab_effect_reach.members) AND
# is still a member now. A drug that joins later was never previewed, so it is not
# covered; one that leaves loses the cover (and regains it on rejoining).

def _all_ruled_out(conn, moiety, direction="high"):
    return conn.execute(
        "SELECT all_roles_ruled_out FROM drugref.lab_effect_coverage "
        "WHERE moiety_uuid = %s AND analyte_code = 'potassium' AND direction = %s",
        (moiety, direction)).fetchone()[0]


def _class_world(world):
    """drugA in ClassP, with all four roles ruled out for the class."""
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p)
    return conn, r, a, p


def test_a_drug_that_joins_after_a_class_no_is_not_covered(world):
    conn, r, a, p = _class_world(world)
    b = w.moiety(conn, r, "drugB")
    w.member(conn, r, b, p)                      # joins after the snapshot
    assert _state(conn, a) == "ruled_no_effect"
    assert _state(conn, b) == "not_examined" and _ruled_out(conn, b) == []


def test_a_drug_that_leaves_loses_the_cover_and_regains_it_on_rejoining(world):
    conn, r, a, p = _class_world(world)
    conn.execute("DELETE FROM drugref.class_membership WHERE moiety_uuid = %s", (a,))
    assert _state(conn, a) != "ruled_no_effect" and _ruled_out(conn, a) == []
    w.member(conn, r, a, p)
    assert _state(conn, a) == "ruled_no_effect"


def test_a_new_revision_snapshots_again_and_covers_the_joiner(world):
    conn, r, _a, p = _class_world(world)
    b = w.moiety(conn, r, "drugB")
    w.member(conn, r, b, p)
    # Recorded again UNCHANGED: the members changed, so the writer still makes each a
    # new revision, which snapshots today's members (issue 321).
    _rule_out(conn, subject_class_uuid=p)
    assert _state(conn, b) == "ruled_no_effect"


def test_a_class_no_without_a_snapshot_row_covers_nobody(world):
    """Fail closed: every class ruling writes a snapshot, so a missing one is no cover."""
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    for role in ROLES:
        conn.execute(
            "INSERT INTO drugref.curated_lab_effect (subject_class_uuid, analyte_code, "
            "direction, role, verdict, source, reviewed_by, reviewed_against) "
            "VALUES (%s, 'potassium', 'high', %s, 'does_not_hold', 'DRUGREF', 'Dr X', "
            "'label')", (p, role))
    assert _state(conn, a) != "ruled_no_effect" and _ruled_out(conn, a) == []


def test_own_two_and_class_two_make_four(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, roles=ROLES[:2], subject_moiety_uuid=a)
    _rule_out(conn, roles=ROLES[2:], subject_class_uuid=p)
    assert _state(conn, a) == "ruled_no_effect"
    assert _all_ruled_out(conn, a) is True


def test_all_roles_ruled_out_is_true_beneath_a_label_statement(world):
    """A masked drug: it would read "no effect" as soon as the label reading went."""
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _labelled(conn, a, "hyperkalemia")
    _rule_out(conn, subject_class_uuid=p)
    assert _state(conn, a) == "stated"
    assert _all_ruled_out(conn, a) is True
    assert _all_ruled_out(conn, a, direction="low") is False


def test_the_drug_grain_view_names_the_ruling_behind_each_role(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, roles=ROLES[:2], subject_moiety_uuid=a)
    _rule_out(conn, roles=ROLES[2:], subject_class_uuid=p)
    rows = conn.execute(
        "SELECT o.role, o.via_class_uuid, c.subject_kind, c.subject_uuid "
        "FROM drugref.lab_effect_role_ruled_out o "
        "JOIN drugref.curated_lab_effect c USING (curated_lab_effect_id) "
        "WHERE o.moiety_uuid = %s AND o.analyte_code = 'potassium' "
        "AND o.query_direction = 'high' ORDER BY o.role", (a,)).fetchall()
    assert sorted(rows) == sorted([
        ("causes", None, "moiety", a), ("more_dangerous", None, "moiety", a),
        ("monitoring", p, "class", p), ("interferes", p, "class", p)])


def test_the_cover_view_marks_a_joiner_uncovered(world):
    conn, r, a, p = _class_world(world)
    b = w.moiety(conn, r, "drugB")
    w.member(conn, r, b, p)
    rows = conn.execute(
        "SELECT curated_lab_effect_id, moiety_uuid, covered "
        "FROM drugref.lab_effect_class_no_cover WHERE class_uuid = %s "
        "AND analyte_code = 'potassium'", (p,)).fetchall()
    rulings = {row[0] for row in rows}
    assert len(rulings) == 4
    assert sorted(rows) == sorted(
        [(i, a, True) for i in rulings] + [(i, b, False) for i in rulings])


def test_all_roles_ruled_out_is_true_beneath_a_drug_cannot_establish(world):
    """A masked drug again: its own "cannot be established" outranks the class "no",
    but it would read "no effect" as soon as that ruling were withdrawn."""
    conn, r, a, p = _class_world(world)
    _rule(conn, subject_moiety_uuid=a, verdict="cannot_establish")
    assert _state(conn, a) == "cannot_establish"
    assert _all_ruled_out(conn, a) is True


def test_an_unspecified_class_no_covers_a_member_in_both_directions(world):
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    _rule_out(conn, subject_class_uuid=p, direction="unspecified")
    assert (_state(conn, a), _state(conn, a, direction="low")) == (
        "ruled_no_effect", "ruled_no_effect")


def test_a_class_no_with_a_co_medication_counts_for_nothing(world):
    """Spec 12.2 on the class path: "not with drug B" is not "no effect"."""
    conn, r, a = world
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    b = w.moiety(conn, r, "drugB")
    _rule_out(conn, subject_class_uuid=p, co_medication_moiety_uuid=b)
    assert _state(conn, a) == "not_examined" and _ruled_out(conn, a) == []
    assert _all_ruled_out(conn, a) is False
