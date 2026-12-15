"""Two overlapping COMMITs on one new key cannot both leave a live row (#376, db/100).

The single-live check runs at COMMIT and counts the key's live rows. Under READ
COMMITTED it cannot see a row another transaction has inserted but not yet committed,
so before db/100 two such commits both passed and the key kept two live rulings.

The race needs REAL commits on two connections, and the tables are append-only (a
committed row can never be cleaned up), so it runs in a fresh database beside the
session one (`databases`, borrowed from the replay tests), not in the `conn` fixture.
"""
import psycopg
import pytest

from drugref import db
from tests import class_profile_world as w
from tests.test_curated_lab_effect import _raw_live
from tests.test_graded_pairs_races import (
    _THREADED, _commit_in_thread, _wait_blocked_or_done)
from tests.test_release_replay import databases  # noqa: F401  (a fixture)
from tests.test_schema_question_registry import _question, _run, _state


def _lab_effect(setup):
    """(table, insert) for one `curated_lab_effect` key: the case #376 reproduced."""
    moiety = w.moiety(setup, w.run(setup), "drugA")
    return "curated_lab_effect", lambda c: _raw_live(c, moiety)


def _question_state(setup):
    """(table, insert) for one question's state: until db/100 it had a check of its own."""
    run = _run(setup)
    question = _question(setup, run)
    return "question_state", lambda c: _state(c, run, question)


@pytest.mark.parametrize("seed", [_lab_effect, _question_state])
def test_the_second_of_two_overlapping_commits_is_refused(databases, seed):  # noqa: F811
    """The first writer has run its check but not yet committed. The second's COMMIT
    must wait for it, then count its row and refuse."""
    origin, _ = databases
    with psycopg.connect(origin) as setup:
        table, insert = seed(setup)
    with psycopg.connect(origin) as first, \
            psycopg.connect(origin, **_THREADED) as second, \
            psycopg.connect(origin, autocommit=True) as observer:
        insert(first)
        first.execute("SET CONSTRAINTS ALL IMMEDIATE")   # its COMMIT's check, held open
        insert(second)
        thread, errors = _commit_in_thread(second)
        blocked = _wait_blocked_or_done(observer, second.info.backend_pid, thread)
        first.commit()
        thread.join()
        live = observer.execute(f"SELECT count(*) FROM drugref.{table} "
                                "WHERE superseded_by IS NULL").fetchone()[0]
    assert live == 1
    assert blocked, "the second commit never waited for the first"
    assert [type(e) for e in errors] == [psycopg.errors.RaiseException], errors
    assert "live rows for natural key" in str(errors[0])


def test_the_check_refuses_a_snapshot_taken_before_its_wait(conn):
    """Under REPEATABLE READ the snapshot predates the wait, so the count would miss
    the other writer's row with no error. The check refuses to run there instead."""
    conn.isolation_level = psycopg.IsolationLevel.REPEATABLE_READ
    run = _run(conn)
    _state(conn, run, _question(conn, run))
    with pytest.raises(psycopg.errors.RaiseException, match="READ COMMITTED"):
        conn.execute("SET CONSTRAINTS ALL IMMEDIATE")


def test_the_migration_refuses_a_key_that_already_has_two_live_rows(conn):
    """A pair the race left before db/100 would go on serving two rulings, and no
    later check looks at a key nobody writes. So the migration names it and stops."""
    (migration,) = db.migration_dir().glob("100_*.sql")
    conn.execute(migration.read_text())                  # no duplicates: no raise
    run = _run(conn)
    question = _question(conn, run)
    conn.execute("ALTER TABLE drugref.question_state "
                 "DISABLE TRIGGER question_state_single_live")
    _state(conn, run, question)
    _state(conn, run, question)
    conn.execute("ALTER TABLE drugref.question_state "
                 "ENABLE TRIGGER question_state_single_live")
    with pytest.raises(psycopg.errors.RaiseException,
                       match=rf"question_state.*\({question}\)"):
        conn.execute(migration.read_text())
