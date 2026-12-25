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
could never catch.
"""
import pytest

from drugref import provenance, questions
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
    """What every orchestrator does first. Returns the new run's id."""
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
    that window is issue 104's, reported by `registry_drift`, and reading every gap
    view at every ingest start to close it would double the cost of the register."""
    run_id, moiety, question = _registered(conn)
    _classify(conn, run_id, moiety)

    assert questions.retire_closed(conn) == 0
    assert _is_current(conn, question)
