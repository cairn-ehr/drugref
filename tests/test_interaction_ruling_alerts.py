"""A reviewer's interaction answer reaches the prescribing alerts (#204, db/108). DB-gated.

Owner rulings of 2026-12-23: a "yes" on two named drugs raises an alert with no severity;
a "no" never removes one, it is shown beside the alert; an answer about a whole class
raises and removes nothing, and the help page says so.
"""
import argparse
import contextlib

import psycopg
import pytest

from drugref import (class_profile_read, cli_class_profile, cli_interactions,
                     curation_property, interaction_rulings, questions, spl_evidence)
from drugref.ingest import spl_checks
from tests import class_profile_world as w
from tests.test_spl_class_schema import KEY, _label, _occ, world  # noqa: F401  (fixture)


@pytest.fixture
def pair(conn):
    """(run, x, y): two named drugs nothing is known about."""
    r = w.run(conn)
    return r, w.moiety(conn, r, "xdrug"), w.moiety(conn, r, "ydrug")


def _rule(conn, subject, object_uuid, verdict, *, kind="moiety",
          relationship="interacts_with", against="2026.07.06"):
    return curation_property.record_property_ruling(
        conn, subject_moiety_uuid=subject, relationship=relationship, object_kind=kind,
        object_uuid=object_uuid, verdict=verdict, reviewed_by="Dr R",
        reviewed_against=against)


def _alerts(conn):
    return conn.execute(
        "SELECT moiety_lo, moiety_hi, candidate_source, relationship, severity, "
        "severity_rank, effective_rank, upstream_release FROM drugref.exact_ddi_pair "
        "ORDER BY candidate_source").fetchall()


def _exceptions(conn):
    return conn.execute(
        "SELECT moiety_lo, moiety_hi, reviewed_by, reviewed_against, alert_fires "
        "FROM drugref.ruled_interaction_exception").fetchall()


# --- the alert path -----------------------------------------------------------------


@pytest.mark.parametrize("flip", [False, True])
def test_a_yes_on_two_drugs_raises_one_ungraded_alert(conn, pair, flip):
    _r, x, y = pair
    _rule(conn, *((y, x) if flip else (x, y)), "holds")
    # effective_rank 0 passes every severity threshold, so no consumer filters it out.
    assert _alerts(conn) == [(min(x, y), max(x, y), "DRUGREF", "interacts_with", None,
                              None, 0, "2026.07.06")]
    assert _exceptions(conn) == []


def test_an_upstream_pair_with_no_severity_also_passes_every_threshold(conn, pair):
    r, x, y = pair
    w.moiety_ci(conn, r, x, y)
    assert [a[5:7] for a in _alerts(conn)] == [(None, 0)]


def test_answers_that_raise_no_alert(conn, pair):
    r, x, y = pair
    k = w.klass(conn, r, "K")
    w.member(conn, r, y, k)
    _rule(conn, x, y, "cannot_establish")
    _rule(conn, x, k, "holds", kind="class")          # option A: no fan-out
    _rule(conn, x, w.condition(conn, r, "Cond"), "holds", kind="condition",
          relationship="CI_with")
    assert _alerts(conn) == [] and _exceptions(conn) == []


def test_a_superseded_yes_stops_alerting(conn, pair):
    _r, x, y = pair
    _rule(conn, x, y, "holds")
    _rule(conn, y, x, "does_not_hold")
    assert _alerts(conn) == []
    assert _exceptions(conn) == [(min(x, y), max(x, y), "Dr R", "2026.07.06", False)]


def test_a_no_leaves_an_upstream_alert_in_place(conn, pair):
    r, x, y = pair
    w.moiety_ci(conn, r, x, y)
    _rule(conn, x, y, "does_not_hold")
    assert [a[2] for a in _alerts(conn)] == ["MED-RT"]
    assert _exceptions(conn)[0][-1] is True


@pytest.mark.parametrize("flip", [False, True])
def test_a_no_knows_that_a_class_rule_still_alerts(conn, pair, flip):
    """The 42 real cases: the pair alerts through a drug -> class rule, which names
    its subject, so the exception has to look from both sides."""
    r, x, y = pair
    subject, partner = (y, x) if flip else (x, y)
    k = w.klass(conn, r, "K", concept_type="MoA")
    w.member(conn, r, partner, k, "has_MoA")
    w.class_ci(conn, r, subject, k)
    _rule(conn, x, y, "does_not_hold")
    assert _exceptions(conn)[0][-1] is True
    assert conn.execute(
        "SELECT count(*) FROM drugref.ddi_candidate_pair").fetchone() == (1,)


def test_a_no_knows_that_a_graded_class_pair_rule_still_alerts(conn, pair):
    """Class x class rules alert through curated_ddi_pair alone."""
    r, x, y = pair
    kx, ky = (w.klass(conn, r, n, concept_type="MoA") for n in ("KX", "KY"))
    w.member(conn, r, x, kx, "has_MoA")
    w.member(conn, r, y, ky, "has_MoA")
    w.class_pair_ci(conn, r, kx, ky)
    w.curated_class_ci(conn, kx, ky)
    assert conn.execute(
        "SELECT count(*) FROM drugref.curated_ddi_pair").fetchone() == (1,)
    _rule(conn, x, y, "does_not_hold")
    assert _exceptions(conn)[0][-1] is True


# --- the figures an ingest is judged on -----------------------------------------------


def test_a_ruling_does_not_move_the_label_ingests_novel_count(conn, world):  # noqa: F811
    """`novel` counts label pairs no UPSTREAM source holds. A reviewer's yes about such
    a pair must not make the next ingest look poorer and trip its floor."""
    r, _k, a, b = world
    _label(conn, r, a, "S1")
    spl_evidence.write_occurrences(
        conn, [spl_evidence.OccurrenceRow(text_key=KEY, char_start=1, char_end=6,
                                          moiety_uuid=b, match_ambiguous=False)],
        ingest_run_id=r, source="SPL")
    before = spl_checks.read_pairs(conn, r)
    assert before[:2] == (1, 1)
    _rule(conn, a, b, "holds")
    assert len(_alerts(conn)) == 1
    assert spl_checks.read_pairs(conn, r) == before


# --- the question a curator reads ------------------------------------------------------


def _observed(conn, r, k, carry):
    """Class `k` with four members, three of which get the property from `carry`."""
    ms = [w.moiety(conn, r, f"m{i}") for i in range(4)]
    for m in ms:
        w.member(conn, r, m, k)
    for m in ms[:-1]:
        carry(m)
    return ms


def _question_text(conn, r):
    questions.register_from_gaps(conn, r)
    ((text,),) = conn.execute(
        "SELECT question_text FROM drugref.open_question WHERE is_current "
        "AND gap_kind = 'unconfirmed_class_property'").fetchall()
    return text


def test_a_drug_pair_question_says_what_each_answer_does_to_alerts(conn, pair):
    r, x, _y = pair
    _observed(conn, r, w.klass(conn, r, "K"), lambda m: w.moiety_ci(conn, r, m, x))
    text = _question_text(conn, r)
    assert text.endswith(
        "Answering \"holds\" raises a prescribing alert marked \"severity not graded\"; "
        "\"does not hold\" removes no alert.")
    assert "does not change prescribing alerts" not in text


def test_a_class_question_still_says_answering_changes_no_alert(conn, pair):
    r, *_ = pair
    q = w.klass(conn, r, "Q")
    _observed(conn, r, w.klass(conn, r, "K"), lambda m: w.class_ci(conn, r, m, q))
    assert _question_text(conn, r).endswith(
        "Answering does not change prescribing alerts.")


# --- the help page ---------------------------------------------------------------------

FIRES = interaction_rulings.ALERT_STILL_FIRES
YES = interaction_rulings.CLASS_YES
NO = interaction_rulings.CLASS_NO


def _class_page(conn, k):
    return cli_class_profile.render_class_profile(
        class_profile_read.class_profile(conn, k))


def _drug_page(conn, m):
    return cli_class_profile.render_drug_profile(
        class_profile_read.drug_profile(conn, m))


def test_a_rejected_interaction_that_still_alerts_says_so(conn, pair):
    r, x, _y = pair
    k = w.klass(conn, r, "K")
    ms = _observed(conn, r, k, lambda m: w.moiety_ci(conn, r, m, x))
    w.moiety_ci(conn, r, x, ms[-1])                     # the fourth alerts too ...
    _rule(conn, ms[-1], x, "does_not_hold")             # ... and a reviewer rejects it
    assert f"    confirmed exception: m3 ({FIRES})" in _class_page(conn, k)
    assert (f"    confirmed exception: interacts_with moiety xdrug ({FIRES})"
            in _drug_page(conn, ms[-1]))


def test_a_rejected_interaction_with_no_alert_claims_none(conn, pair):
    r, x, _y = pair
    k = w.klass(conn, r, "K")
    ms = _observed(conn, r, k, lambda m: w.moiety_ci(conn, r, m, x))
    _rule(conn, ms[-1], x, "does_not_hold")
    assert "    confirmed exception: m3" in _class_page(conn, k)


def test_a_class_yes_says_it_raises_no_alert_wherever_it_shows(conn, pair):
    """X's yes about K shows on K's page, on K's members' pages (inherited) and on
    X's own. Each must say that the members get no alert from it."""
    r, x, y = pair
    k, own = w.klass(conn, r, "K"), w.klass(conn, r, "Own")
    w.member(conn, r, y, k)
    w.member(conn, r, x, own)
    _rule(conn, x, k, "holds", kind="class")
    assert f"  interacts_with moiety xdrug ({YES})" in _class_page(conn, k)
    assert (f"    shared: interacts_with moiety xdrug ({YES}) (inherits)"
            in _drug_page(conn, y))
    assert f"    peculiar: interacts_with class K ({YES})" in _drug_page(conn, x)
    assert (f"  peculiar to xdrug: interacts_with class K ({YES})"
            in _class_page(conn, own))


def test_a_class_yes_an_upstream_rule_also_states_carries_no_note(conn, pair):
    """MED-RT's own rule alerts for every member, so "raises no alert" would mislead."""
    r, x, y = pair
    k = w.klass(conn, r, "K")
    w.member(conn, r, y, k)
    w.class_ci(conn, r, x, k)
    _rule(conn, x, k, "holds", kind="class")
    for page in (_class_page(conn, k), _drug_page(conn, y), _drug_page(conn, x)):
        assert not [line for line in page if YES in line]


def test_a_class_yes_shows_the_note_for_a_drug_with_no_class(conn, pair):
    r, x, _y = pair
    _rule(conn, x, w.klass(conn, r, "K"), "holds", kind="class")
    assert f"    interacts_with class K ({YES})" in _drug_page(conn, x)


def test_a_class_no_says_it_removes_no_alert(conn, pair):
    r, _x, _y = pair
    k, q = w.klass(conn, r, "K"), w.klass(conn, r, "Q")
    ms = _observed(conn, r, k, lambda m: w.class_ci(conn, r, m, q))
    _rule(conn, ms[-1], q, "does_not_hold", kind="class")
    assert f"    confirmed exception: m3 ({NO})" in _class_page(conn, k)
    assert (f"    confirmed exception: interacts_with class Q ({NO})"
            in _drug_page(conn, ms[-1]))


def test_a_yes_on_two_drugs_needs_no_note(conn, pair):
    _r, x, y = pair
    _rule(conn, x, y, "holds")
    assert "    interacts_with moiety ydrug" in _drug_page(conn, x)


@pytest.mark.parametrize("verdict,note", [("holds", YES), ("does_not_hold", NO)])
def test_a_ruled_label_statement_carries_the_same_note(conn, world, verdict, note):  # noqa: F811
    r, k, a, _b = world
    _occ(conn, r, k)
    _label(conn, r, a, "S1")
    _rule(conn, a, k, verdict, kind="class")
    (line,) = [ln for ln in _class_page(conn, k) if "curator ruled" in ln]
    assert line.endswith(f"; curator ruled: {verdict} ({note})")


# --- `drugref interactions` --------------------------------------------------------------


def _ask(conn, capsys, moiety, against=None):
    code = cli_interactions._handle_interactions(
        conn, argparse.Namespace(moiety=moiety, against=against))
    return code, capsys.readouterr().out


@pytest.mark.parametrize("flip", [False, True])
def test_interactions_prints_a_yes_from_either_drug(conn, pair, capsys, flip):
    _r, x, y = pair
    _rule(conn, x, y, "holds")
    asked, other, name = (y, x, "xdrug") if flip else (x, y, "ydrug")
    for against in (None, other):
        code, out = _ask(conn, capsys, asked, against)
        assert code == 0
        assert f"{other}  {name}: INTERACTS, severity not graded" in out
        assert "Dr R" in out and "2026.07.06" in out
        assert "ABSENT RULE" not in out                # a reviewer has ruled


def test_interactions_prints_the_exception_beside_the_alert(conn, pair, capsys):
    r, x, y = pair
    w.moiety_ci(conn, r, x, y)
    _rule(conn, x, y, "does_not_hold")
    _code, out = _ask(conn, capsys, x, y)
    assert f"{y}  ydrug: ruled NOT to interact; {FIRES}" in out
    assert "ABSENT RULE" not in out and "safe" not in out.lower()


def test_interactions_leaves_out_rulings_about_other_drugs(conn, pair, capsys):
    r, x, y = pair
    z = w.moiety(conn, r, "zdrug")
    _rule(conn, x, z, "holds")
    _code, out = _ask(conn, capsys, x, y)
    assert "zdrug" not in out and "ABSENT RULE" in out
    assert "reviewer" not in _ask(conn, capsys, y)[1]  # nothing ruled: no empty block


def test_without_db108_the_incomplete_banner_still_prints(conn, pair, capsys, monkeypatch):
    """The rulings read aborts the command on an older database. The warning that the
    grades are incomplete must already be out by then."""
    _r, x, _y = pair
    conn.execute("DROP VIEW drugref.ruled_interaction_exception")
    monkeypatch.setattr(cli_interactions, "_report_orphans",
                        lambda *_: print("INCOMPLETE") or True)
    # The guard rolls back before it probes, which would undo this test's own DROP.
    monkeypatch.setattr(cli_interactions.migration_guard, "guarded", _naming_guard)
    with pytest.raises(RuntimeError, match="108"):
        _ask(conn, capsys, x)
    assert "INCOMPLETE" in capsys.readouterr().out


@contextlib.contextmanager
def _naming_guard(_conn, *, relations, migration, consequence):
    """A stand-in for migration_guard.guarded that only names the migration."""
    try:
        yield
    except psycopg.errors.UndefinedTable as exc:
        raise RuntimeError(migration) from exc
