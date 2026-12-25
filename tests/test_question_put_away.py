# tests/test_question_put_away.py
"""Issue 417: a question a person put away must come back when its gap does, even when
no ingest ever saw the gap closed.

An ingest re-derives the register only when it FINISHES. A gap that a ruling closes and
that the next ingest's new data reopens was therefore never seen closed, and a
`withdrawn` question stayed off the worklist. The register now records the closure at
the two moments it can be seen:

  * when the question is put away (`questions.set_state`), and
  * when the next ingest STARTS, before it changes any data (`provenance.open_run`).

A curator may put a question away before or after saving the ruling that closes its
gap, so each order has its own test. The question used here is an `unclassified_moiety`
one: a kind with NO priority rank, which the older "more urgent than last time" rule
could never catch. `_classify` stands in for the ruling: it closes the gap by giving the
moiety a class, as `_reopen` stands in for the new data that takes it away again.
"""
import pytest

from drugref import ids, provenance, questions
from tests.test_questions import (  # noqa: F401  (`_isolate` is an autouse fixture)
    _classify, _isolate, _moiety, _run)

PUT_AWAY = ["withdrawn", "answered"]


def _registered(conn):
    """One registered question. Returns (run id, its moiety, the question's uuid)."""
    run_id = _run(conn)
    moiety = _moiety(conn, run_id)
    questions.register_from_gaps(conn, run_id)
    (question,) = conn.execute("SELECT question_uuid FROM drugref.open_question").fetchone()
    return run_id, moiety, question


def _is_current(conn, question):
    return conn.execute("SELECT is_current FROM drugref.open_question "
                        "WHERE question_uuid = %s", (question,)).fetchone()[0]


def _reopen(conn, class_uuid):
    """Undo `_classify`: the stand-in for new source data that reopens the gap."""
    conn.execute("DELETE FROM drugref.class_membership WHERE class_uuid = %s",
                 (class_uuid,))


def _next_ingest_starts(conn):
    """Every orchestrator's first write. Returns the new run's id."""
    return provenance.open_run(conn, source="MED-RT", upstream_release="next",
                               source_checksum="deadbeef", writer="medrt_run",
                               clock=provenance.start_clock())


def _worklist_state(conn, question):
    return conn.execute("SELECT state FROM drugref.question_worklist "
                        "WHERE question_uuid = %s", (question,)).fetchall()


@pytest.mark.parametrize("state", PUT_AWAY)
def test_put_away_AFTER_its_gap_closed_it_comes_back_with_the_gap(conn, state):
    """Ruling first, then the state. The closure is recorded when the state is set."""
    run_id, moiety, question = _registered(conn)
    class_uuid = _classify(conn, run_id, moiety)          # a ruling closes the gap
    questions.set_state(conn, question, state, "ruled", run_id)
    assert not _is_current(conn, question)

    _reopen(conn, class_uuid)
    questions.register_from_gaps(conn, _run(conn))        # the next ingest finishes

    assert _worklist_state(conn, question) == [("open",)]


@pytest.mark.parametrize("state", PUT_AWAY)
def test_put_away_BEFORE_its_gap_closed_it_comes_back_with_the_gap(conn, state):
    """State first, then the ruling. Nothing runs when the ruling is saved, so the
    closure is recorded when the next ingest starts, before its data arrives."""
    run_id, moiety, question = _registered(conn)
    questions.set_state(conn, question, state, "not worth asking", run_id)
    assert _is_current(conn, question)                    # its gap is still open
    class_uuid = _classify(conn, run_id, moiety)          # ruled on anyway

    later = _next_ingest_starts(conn)
    assert not _is_current(conn, question)
    _reopen(conn, class_uuid)                             # what this ingest brings
    questions.register_from_gaps(conn, later)

    assert _worklist_state(conn, question) == [("open",)]


def test_a_put_away_question_whose_gap_never_closed_stays_put_away(conn):
    """The other half: `withdrawn` still means "do not ask me this" while nothing
    about the gap has changed."""
    run_id, _moiety_uuid, question = _registered(conn)
    questions.set_state(conn, question, "withdrawn", "duplicate", run_id)

    questions.register_from_gaps(conn, _next_ingest_starts(conn))

    assert _is_current(conn, question)
    assert questions.current_state(conn, question) == "withdrawn"
    assert _worklist_state(conn, question) == []


def test_only_put_away_questions_are_retired_before_the_ingest_finishes(conn):
    """An open question whose gap closed stays as it was until an ingest finishes:
    that window is issue 104's, reported by `registry_drift`. Closing it here would
    read every gap view at every ingest start; put-away questions cost one view per
    kind that holds one."""
    run_id, moiety, question = _registered(conn)
    _classify(conn, run_id, moiety)

    assert questions.retire_closed(conn) == 0
    assert _is_current(conn, question)


# ---- review of pull request 420 -------------------------------------------------


def test_the_run_row_outlives_a_failure_to_note_closed_gaps(conn, monkeypatch):
    """`open_run` exists so that a failed ingest leaves its run row behind. A gap view
    that cannot be read (say, after a half-applied migration) must not take that row
    with it: the row is committed first."""
    def _broken(_conn):
        raise RuntimeError("a gap view cannot be read")
    monkeypatch.setattr(questions, "retire_closed", _broken)

    with pytest.raises(RuntimeError):
        _next_ingest_starts(conn)
    conn.rollback()                       # what an operator's next command starts from

    assert conn.execute("SELECT count(*) FROM drugref.ingest_run "
                        "WHERE upstream_release = 'next'").fetchone() == (1,)


def test_a_view_row_with_no_key_does_not_stop_the_others_being_retired(
        conn, monkeypatch):
    """`x = ANY(array holding a NULL)` is NULL, not false, when x is not in the array,
    so one keyless row in a gap view used to leave every closed gap of that kind
    current, with no error. One kind's key expression can yield NULL by design
    (`fda_cyp_unadjudicated`); it is imitated here on the kind the helpers build."""
    run_id = _run(conn)
    moiety = _moiety(conn, run_id)
    _moiety(conn, run_id, "nullium")
    questions.register_from_gaps(conn, run_id)
    (question,) = conn.execute(
        "SELECT question_uuid FROM drugref.open_question WHERE gap_key = %s",
        (f"MOIETY:{moiety}",)).fetchone()
    spec = questions._GAP_SOURCES["unclassified_moiety"]
    monkeypatch.setitem(questions._GAP_SOURCES, "unclassified_moiety", {
        **spec, "key_sql": "CASE WHEN display_name <> 'nullium' "
                           f"THEN {spec['key_sql']} END"})
    _classify(conn, run_id, moiety)

    questions.set_state(conn, question, "withdrawn", "ruled", run_id)

    assert not _is_current(conn, question)


def _question(conn, run_id, gap_kind, gap_key):
    """A current question written straight into the register, for a gap that the
    kind's own view does not list."""
    question = ids.mint_question_uuid(gap_kind, gap_key)
    conn.execute(
        "INSERT INTO drugref.open_question (question_uuid, gap_kind, gap_key, "
        "question_text, first_derived_ingest, last_derived_ingest) "
        "VALUES (%s, %s, %s, 'q', %s, %s)", (question, gap_kind, gap_key, run_id, run_id))
    return question


def test_a_gap_is_looked_for_in_its_own_kinds_view_only(conn):
    """Five kinds share the `CLASS:` key scheme, so a key another kind's view lists
    says nothing about this kind's gap."""
    run_id = _run(conn)
    key = f"MOIETY:{_moiety(conn, run_id)}"     # listed by gap_unclassified_moiety
    question = _question(conn, run_id, "condition_without_indication", key)

    questions.set_state(conn, question, "withdrawn", "ruled", run_id)

    assert not _is_current(conn, question)


def test_every_kinds_key_expression_runs_in_the_retiring_statement(conn):
    """`open_run` runs this for every source, so a key expression that works in
    `register_from_gaps` but not here would stop every ingest at its start, and only
    once a question of that kind had been put away."""
    run_id = _run(conn)
    for gap_kind in questions._GAP_SOURCES:
        question = _question(conn, run_id, gap_kind, "NO:such-gap")
        questions.set_state(conn, question, "withdrawn", "ruled", run_id)
        assert not _is_current(conn, question), gap_kind

    assert questions.retire_closed(conn) == 0       # already not current: left alone


def test_a_question_named_by_a_string_uuid_is_retired_too(conn):
    """A command line hands over text. The comparison must not quietly miss it."""
    run_id, moiety, question = _registered(conn)
    _classify(conn, run_id, moiety)

    questions.set_state(conn, str(question), "withdrawn", "ruled", run_id)

    assert not _is_current(conn, question)
