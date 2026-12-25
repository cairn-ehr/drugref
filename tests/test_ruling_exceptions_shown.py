"""Where a reviewer's "no" and the alerts differ, and who signed it (#414, #415, db/109).

Owner rulings of 2026-12-24:
  * #414: a "no" on a drug and a whole CLASS takes an upstream interaction off the help
    pages but removes no alert. The class's own page says so; any other page says so only
    where an alert really fires, so no reassuring note lands on a pair without one.
  * #415: every reviewer answer on the alert path says whether it is signed. Nothing
    appears or disappears because of a signature. DB-gated.
"""
import pytest

from drugref import class_profile_read, cli_class_profile, interaction_rulings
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
        "still fires for 2 of the drugs in K)"]


def test_a_subclass_page_says_so_because_its_drugs_alert(conn, ruled_class):
    d = ruled_class
    assert _about(_class_page(conn, d["sub"]), "xdrug") == [
        f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({NO}; an alert "
        "still fires for 1 of the drugs in Sub)"]


def test_a_members_page_says_so_only_where_an_alert_fires(conn, ruled_class):
    d = ruled_class
    said = f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({FIRES})"
    assert _about(_drug_page(conn, d["y"]), "xdrug") == [said]
    assert _about(_drug_page(conn, d["z"]), "xdrug") == [said]     # through the subclass
    assert _about(_drug_page(conn, d["u"]), "xdrug") == []         # no alert, no note


def test_the_drugs_own_page_names_the_class_that_still_alerts(conn, ruled_class):
    d = ruled_class
    assert _about(_drug_page(conn, d["x"]), "class K") == [
        f"  ruled out by a reviewer: interacts_with class K ({NO}; an alert still "
        "fires for 2 of the drugs in K)"]


def test_the_drugs_own_page_counts_a_subclass_drug(conn, pair):  # noqa: F811
    """K has no direct member: only z, in its subclass, alerts with x."""
    r, x, _y = pair
    k, sub = (w.klass(conn, r, n, concept_type="MoA") for n in ("K", "Sub"))
    w.parent(conn, r, sub, k)
    w.member(conn, r, w.moiety(conn, r, "zdrug"), sub, "has_MoA")
    w.class_ci(conn, r, x, k)
    _rule(conn, x, k, "does_not_hold", kind="class")
    assert _about(_drug_page(conn, x), "class K") == [
        f"  ruled out by a reviewer: interacts_with class K ({NO}; an alert still "
        "fires for 1 of the drugs in K)"]


def test_each_ruled_drug_has_its_own_count(conn, ruled_class):
    """q alerts with z alone. Its line must not borrow x's count, nor appear on a page
    where only x alerts."""
    d = ruled_class
    q, low = w.moiety(conn, d["r"], "qdrug"), w.klass(conn, d["r"], "Low")
    w.parent(conn, d["r"], low, d["k"])
    w.member(conn, d["r"], d["y"], low, "has_MoA")
    w.moiety_ci(conn, d["r"], q, d["z"])
    _rule(conn, q, d["k"], "does_not_hold", kind="class")
    page = _class_page(conn, d["k"])
    for name, count in (("xdrug", 2), ("qdrug", 1)):
        (line,) = [ln for ln in _about(page, name) if "ruled out for" in ln]
        assert f"fires for {count} of" in line
    assert _about(_class_page(conn, low), "xdrug")
    assert _about(_class_page(conn, low), "qdrug") == []


@pytest.fixture
def observed_in_sub(conn, pair):  # noqa: F811
    """x is ruled NOT to interact with K. Three of the four drugs in K's subclass Sub
    also have their own pair with x, so Sub's page still shows the interaction as
    observed -- and lists y, which alerts through the rule on K alone, as "not
    confirmed"."""
    r, x, y = pair
    k, sub = (w.klass(conn, r, n, concept_type="MoA") for n in ("K", "Sub"))
    w.parent(conn, r, sub, k)
    w.member(conn, r, y, sub, "has_MoA")
    for name in ("m1", "m2", "m3"):
        m = w.moiety(conn, r, name)
        w.member(conn, r, m, sub, "has_MoA")
        w.moiety_ci(conn, r, x, m)
    w.class_ci(conn, r, x, k)
    _rule(conn, x, k, "does_not_hold", kind="class")
    assert interaction_rulings.alerting(conn, [y], [x])
    return {"r": r, "x": x, "y": y, "k": k, "sub": sub}


def test_not_confirmed_on_a_drugs_page_does_not_stand_in_for_the_note(
        conn, observed_in_sub):
    lines = _about(_drug_page(conn, observed_in_sub["y"]), "xdrug")
    assert "    not confirmed for this drug: interacts_with moiety xdrug" in lines
    assert (f"  ruled out for K by a reviewer: interacts_with moiety xdrug ({FIRES})"
            in lines)


def test_not_confirmed_on_a_class_page_does_not_stand_in_for_the_note(
        conn, observed_in_sub):
    page = _class_page(conn, observed_in_sub["sub"])
    assert "    not confirmed for: ydrug" in page
    assert [ln for ln in page if "ruled out for K by a reviewer" in ln]


def test_a_drug_in_a_subclass_alone_is_not_covered_by_an_observed_property(
        conn, observed_in_sub):
    """An observed property never passes down, so z's alert is shown by no line."""
    d = observed_in_sub
    w.moiety_ci(conn, d["r"], d["x"], d["y"])       # now all four carry it themselves
    assert not [ln for ln in _class_page(conn, d["sub"]) if "ruled out for" in ln]
    low = w.klass(conn, d["r"], "Low", concept_type="MoA")
    w.parent(conn, d["r"], low, d["sub"])
    w.member(conn, d["r"], w.moiety(conn, d["r"], "zdrug"), low, "has_MoA")
    assert [ln for ln in _class_page(conn, d["sub"]) if "ruled out for" in ln]


def test_a_peculiar_line_on_a_subclass_page_already_shows_it(conn, ruled_class):
    d = ruled_class
    w.member(conn, d["r"], d["u"], d["sub"], "has_PE")
    w.moiety_ci(conn, d["r"], d["x"], d["z"])
    (line,) = _about(_class_page(conn, d["sub"]), "xdrug")
    assert line.startswith("  peculiar to zdrug: interacts_with moiety xdrug")


def test_the_ruled_classs_page_says_it_beside_the_interaction(conn, ruled_class):
    """Its drugs carry the interaction themselves, so the page shows it. The class the
    reviewer answered about says so all the same."""
    d = ruled_class
    for m in (d["y"], d["u"]):
        w.moiety_ci(conn, d["r"], d["x"], m)
    lines = _about(_class_page(conn, d["k"]), "xdrug")
    assert "  interacts_with moiety xdrug" in lines
    assert [ln for ln in lines if "ruled out for K" in ln]


def test_a_lens_does_not_hide_the_note(conn, ruled_class):
    d = ruled_class
    other = w.klass(conn, d["r"], "Other")
    w.member(conn, d["r"], d["y"], other)
    page = cli_class_profile.render_drug_profile(
        class_profile_read.drug_profile(conn, d["y"], [other]))
    assert _about(page, "ruled out for K")


def test_a_drug_in_the_class_and_its_subclass_says_it_once(conn, ruled_class):
    d = ruled_class
    w.member(conn, d["r"], d["y"], d["sub"], "has_MoA")
    assert len(_about(_drug_page(conn, d["y"]), "xdrug")) == 1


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


def test_a_label_line_that_carries_the_no_does_not_hide_the_alert(
        conn, world):  # noqa: F811
    """The label line says what was ruled, not that an alert fires."""
    r, k, a, b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    m = w.run(conn)
    w.member(conn, m, b, k, "has_MoA")
    w.class_ci(conn, m, a, k)
    _rule(conn, a, k, "does_not_hold", kind="class")
    page = _class_page(conn, k)
    assert [ln for ln in page if "curator ruled: does_not_hold" in ln]
    (line,) = [ln for ln in page if "ruled out for" in ln]
    assert "an alert still fires for 1 of the drugs in" in line


@pytest.mark.parametrize("verdict", ["holds", "cannot_establish"])
def test_another_answer_takes_the_note_away(conn, ruled_class, verdict):
    d = ruled_class
    _rule(conn, d["x"], d["k"], verdict, kind="class")
    for page in (_class_page(conn, d["k"]), _class_page(conn, d["sub"]),
                 _drug_page(conn, d["y"]), _drug_page(conn, d["x"])):
        assert not [ln for ln in page if "ruled out" in ln]


# --- #415: the signature status ------------------------------------------------------


def _signed(conn, status, kind="curated_property_ruling"):
    """Stand in for the signature registry's verdict (its own tests cover the rule)."""
    conn.execute(
        "CREATE OR REPLACE VIEW drugref.curated_signature_status AS "
        f"SELECT '{kind}'::text AS target_kind, "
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


def test_another_records_signature_does_not_vouch_for_a_ruling(
        conn, pair, capsys):  # noqa: F811
    """Ids are per table: a signed curated_interaction 5 says nothing of ruling 5."""
    r, x, y = pair
    z = w.moiety(conn, r, "zdrug")
    _rule(conn, x, y, "holds")
    _rule(conn, x, z, "does_not_hold")
    _signed(conn, "signed", kind="curated_interaction")
    for view in ("exact_ddi_pair", "ruled_interaction_exception"):
        assert conn.execute(f"SELECT signature_status FROM drugref.{view}"
                            ).fetchall() == [("unsigned",)], view
    out = _ask(conn, capsys, x)[1]
    for name in ("ydrug", "zdrug"):
        (line,) = _about(out.splitlines(), name)
        assert line.endswith("; unsigned)")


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


@pytest.mark.parametrize("view", ["exact", "candidate", "curated"])
def test_alerting_pair_lists_each_view_from_both_sides(
        conn, pair, view):  # noqa: F811
    r, x, y = pair
    assert interaction_rulings.alerting(conn, [x, y], [x, y]) == set()
    if view == "exact":
        w.moiety_ci(conn, r, x, y)
    else:
        kx, ky = (w.klass(conn, r, n, concept_type="MoA") for n in ("KX", "KY"))
        w.member(conn, r, x, kx, "has_MoA")
        w.member(conn, r, y, ky, "has_MoA")
        if view == "candidate":
            w.class_ci(conn, r, x, ky)
        else:
            w.class_pair_ci(conn, r, kx, ky)
            w.curated_class_ci(conn, kx, ky)
    assert interaction_rulings.alerting(conn, [x, y], [x, y]) == {(x, y), (y, x)}
    assert interaction_rulings.alerting(conn, [x], [x]) == set()
