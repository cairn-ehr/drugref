"""Where a reviewer's "no" and the alerts differ, and who signed it (#414, #415, db/109).

Owner rulings of 2026-12-24:
  * #414: a "no" on a drug and a whole CLASS takes an upstream interaction off the help
    pages but removes no alert. The class's own page says so; any other page says so only
    where an alert really fires, so no reassuring note lands on a pair without one.
  * #415: every reviewer answer on the alert path says whether it is signed. Nothing
    appears or disappears because of a signature. DB-gated.
"""
import pytest

from drugref import interaction_rulings
from tests import class_profile_world as w
from tests.test_interaction_ruling_alerts import (  # noqa: F401  (pair is a fixture)
    FIRES, NO, _ask, _class_page, _drug_page, _rule, pair, world)
from tests.test_spl_class_schema import _label, _occ


@pytest.fixture
def ruled_class(conn, pair):  # noqa: F811
    """MED-RT says x interacts with class K, so x alerts with K's member y and with z,
    a member of K's subclass Sub. `u` is in K but on another axis: no alert. A reviewer
    then rules that x does NOT interact with K."""
    r, x, y = pair
    k, sub = (w.klass(conn, r, n, concept_type="MoA") for n in ("K", "Sub"))
    w.parent(conn, r, sub, k)
    z, u = w.moiety(conn, r, "zdrug"), w.moiety(conn, r, "udrug")
    w.member(conn, r, y, k, "has_MoA")
    w.member(conn, r, z, sub, "has_MoA")
    w.member(conn, r, u, k, "has_PE")
    w.class_ci(conn, r, x, k)
    alerts = conn.execute("SELECT partner_moiety FROM drugref.ddi_candidate_pair "
                          "WHERE subject_moiety = %s", (x,)).fetchall()
    assert {a for a, in alerts} == {y, z}
    _rule(conn, x, k, "does_not_hold", kind="class")
    return {"r": r, "x": x, "y": y, "z": z, "u": u, "k": k, "sub": sub}


def _about(page, name):
    return [ln for ln in page if name in ln]


# --- #414: the class "no" on the help pages ------------------------------------------


def test_the_classs_own_page_says_a_reviewer_ruled_it_out(conn, ruled_class):
    d = ruled_class
    assert _about(_class_page(conn, d["k"]), "xdrug") == [
        f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({NO}; an alert "
        "still fires for 2 of its drugs)"]


def test_a_subclass_page_says_so_because_its_drugs_alert(conn, ruled_class):
    d = ruled_class
    assert _about(_class_page(conn, d["sub"]), "xdrug") == [
        f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({NO}; an alert "
        "still fires for 1 of its drugs)"]


def test_a_members_page_says_so_only_where_an_alert_fires(conn, ruled_class):
    d = ruled_class
    said = f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({FIRES})"
    assert _about(_drug_page(conn, d["y"]), "xdrug") == [said]
    assert _about(_drug_page(conn, d["z"]), "xdrug") == [said]     # through the subclass
    assert _about(_drug_page(conn, d["u"]), "xdrug") == []         # no alert, no note


def test_the_drugs_own_page_names_the_class_that_still_alerts(conn, ruled_class):
    d = ruled_class
    assert _about(_drug_page(conn, d["x"]), "class K") == [
        f"  ruled out by a reviewer: interacts_with class K ({NO})"]


def test_without_an_alert_only_the_classs_own_page_speaks(conn, pair):  # noqa: F811
    """A "no" to a label statement no source backs: nothing vanished and nothing alerts."""
    r, x, y = pair
    k, sub = w.klass(conn, r, "K"), w.klass(conn, r, "Sub")
    w.parent(conn, r, sub, k)
    w.member(conn, r, y, k)
    w.member(conn, r, w.moiety(conn, r, "zdrug"), sub)
    _rule(conn, x, k, "does_not_hold", kind="class")
    assert _about(_class_page(conn, k), "xdrug") == [
        f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({NO})"]
    for page in (_class_page(conn, sub), _drug_page(conn, y)):
        assert _about(page, "xdrug") == []
    assert _about(_drug_page(conn, x), "class K") == []


def test_a_page_that_still_shows_the_interaction_adds_no_line(conn, ruled_class):
    """MED-RT also names y itself: y's page shows xdrug as it alerts, so they agree."""
    d = ruled_class
    w.moiety_ci(conn, d["r"], d["x"], d["y"])
    lines = _about(_drug_page(conn, d["y"]), "xdrug")
    assert lines and not [ln for ln in lines if "ruled out" in ln]


def test_a_subclass_page_with_its_own_rule_adds_no_line(conn, ruled_class):
    """MED-RT also names Sub: its page still shows xdrug, so it hides nothing."""
    d = ruled_class
    w.class_ci(conn, d["r"], d["x"], d["sub"])
    (line,) = _about(_class_page(conn, d["sub"]), "xdrug")
    assert line == "  interacts_with moiety xdrug"


def test_a_pair_ruled_out_twice_is_said_once(conn, ruled_class):
    d = ruled_class
    _rule(conn, d["x"], d["y"], "does_not_hold")
    assert _about(_drug_page(conn, d["y"]), "xdrug") == [
        f"  ruled out by a reviewer: interacts_with moiety xdrug ({FIRES})"]


def test_a_label_line_that_carries_the_no_is_not_repeated(conn, world):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    _rule(conn, a, k, "does_not_hold", kind="class")
    page = _class_page(conn, k)
    assert [ln for ln in page if "curator ruled: does_not_hold" in ln]
    assert not [ln for ln in page if "ruled out for" in ln]


@pytest.mark.parametrize("verdict", ["holds", "cannot_establish"])
def test_another_answer_takes_the_note_away(conn, ruled_class, verdict):
    d = ruled_class
    _rule(conn, d["x"], d["k"], verdict, kind="class")
    for page in (_class_page(conn, d["k"]), _class_page(conn, d["sub"]),
                 _drug_page(conn, d["y"]), _drug_page(conn, d["x"])):
        assert not [ln for ln in page if "ruled out" in ln]


# --- #415: the signature status ------------------------------------------------------


def _signed(conn, status):
    """Stand in for the signature registry's verdict (its own tests cover the rule)."""
    conn.execute(
        "CREATE OR REPLACE VIEW drugref.curated_signature_status AS "
        "SELECT 'curated_property_ruling'::text AS target_kind, "
        "curated_property_ruling_id AS target_id, 1::bigint AS signature_count, "
        f"1::bigint AS unobjected_count, '{status}'::text AS signature_status "
        "FROM drugref.curated_property_ruling")


_STATUSES = [None, "signed", "signed_by_revoked_key", "signed_by_unknown_key"]


@pytest.mark.parametrize("status", _STATUSES)
def test_a_yes_and_a_no_carry_their_signature_status(
        conn, pair, capsys, status):  # noqa: F811
    r, x, y = pair
    z = w.moiety(conn, r, "zdrug")
    _rule(conn, x, y, "holds")
    _rule(conn, x, z, "does_not_hold")
    if status:
        _signed(conn, status)
    said = status or "unsigned"
    assert conn.execute("SELECT candidate_source, signature_status "
                        "FROM drugref.exact_ddi_pair").fetchall() == [("DRUGREF", said)]
    assert conn.execute("SELECT signature_status FROM "
                        "drugref.ruled_interaction_exception").fetchall() == [(said,)]
    out = _ask(conn, capsys, x)[1]
    for name in ("ydrug", "zdrug"):
        (line,) = _about(out.splitlines(), name)
        assert line.endswith(f"; {said})")


def test_an_upstream_alert_has_no_signature_status(conn, pair):  # noqa: F811
    """NULL, not "unsigned": nobody is asked to sign what MED-RT states."""
    r, x, y = pair
    w.moiety_ci(conn, r, x, y)
    assert conn.execute("SELECT candidate_source, signature_status "
                        "FROM drugref.exact_ddi_pair").fetchall() == [("MED-RT", None)]


@pytest.mark.parametrize("status", _STATUSES)
def test_a_signature_changes_no_alert_and_no_exception(
        conn, pair, status):  # noqa: F811
    r, x, y = pair
    w.moiety_ci(conn, r, x, y)
    _rule(conn, x, y, "does_not_hold")
    if status:
        _signed(conn, status)
    assert conn.execute("SELECT count(*) FROM drugref.exact_ddi_pair").fetchone() == (1,)
    assert conn.execute("SELECT alert_fires FROM drugref.ruled_interaction_exception"
                        ).fetchall() == [(True,)]


# --- the one place that says which pairs alert ---------------------------------------


def test_alerting_pair_lists_all_three_views_from_both_sides(conn, pair):  # noqa: F811
    r, x, y = pair
    assert interaction_rulings.alerting(conn, [x, y], [x, y]) == set()
    w.moiety_ci(conn, r, x, y)
    assert interaction_rulings.alerting(conn, [x], [y]) == {(x, y)}
    assert interaction_rulings.alerting(conn, [y], [x]) == {(y, x)}
    assert interaction_rulings.alerting(conn, [x], [x]) == set()
