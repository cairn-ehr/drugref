# tests/test_module_isolation.py
"""The guard that hands every test module the database as the migrations left it (issue 418).

DB-gated. The guard itself is `tests/module_isolation.py`; read its docstring for why it
exists. Most of these tests call `wipe_leftovers` directly, on connections of their own:
the `conn` fixture is deliberately NOT used, because an open transaction that has touched
a table would make the wipe wait for a lock. The last one runs the fixture itself, in a
small pytest run of its own.
"""
import psycopg
import pytest

from tests import module_isolation

pytest_plugins = ["pytester"]

RUNS = ("drugref", "ingest_run")
LEDGER = ("drugref", "schema_migration")

_INSERT_A_RUN = (
    "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer)"
    " VALUES ('UNII', 'v', 'issue-418', 'unii_run')")


def _commit_a_run(dsn):
    """Leave one committed row behind, the way an orchestrator under test does."""
    with psycopg.connect(dsn) as c:
        c.execute(_INSERT_A_RUN)


def _count(dsn, table):
    with psycopg.connect(dsn) as c:
        return c.execute(f"SELECT count(*) FROM drugref.{table}").fetchone()[0]


def test_the_migrated_baseline_is_recorded_and_the_guard_is_switched_on(request, _migrated):
    """Wiring: `_migrated` records the baseline, and conftest registers the guard for every module.

    Without the first half the guard does nothing at all, silently; without the second
    it never runs. Neither would fail any other test in the alphabetical order.
    """
    dsn, empty = request.config.stash[module_isolation.MIGRATED]
    assert dsn == _migrated
    assert RUNS in empty                 # nothing has been ingested by the migrations
    assert LEDGER not in empty           # the migrations wrote their own ledger rows
    assert "_module_ends_as_migrated" in request.fixturenames


def test_committed_rows_are_wiped_and_seeded_tables_are_kept(request, _migrated):
    _, empty = request.config.stash[module_isolation.MIGRATED]
    seeded_before = _count(_migrated, "class_expansion_policy")
    assert seeded_before > 0, "db/010 seeds the expansion roots; this test needs a seeded table"
    _commit_a_run(_migrated)

    with psycopg.connect(_migrated) as c:
        left = module_isolation.wipe_leftovers(c, empty)

    assert left == [RUNS]                # it names what it found: that is the debugging aid
    assert _count(_migrated, "ingest_run") == 0
    assert _count(_migrated, "class_expansion_policy") == seeded_before
    with psycopg.connect(_migrated) as c:
        # RESTART IDENTITY: a wipe puts the id sequence back as well, so the next run is
        # run 1. Read off the sequence, not by inserting: an INSERT uses a value up even
        # when it is rolled back, and this file would then leave the sequence at 2.
        used = c.execute("SELECT is_called FROM drugref.ingest_run_ingest_run_id_seq").fetchone()[0]
    assert used is False


def test_a_database_with_nothing_left_behind_reports_nothing(request, _migrated):
    _, empty = request.config.stash[module_isolation.MIGRATED]
    with psycopg.connect(_migrated) as c:
        module_isolation.wipe_leftovers(c, empty)        # whatever this module left so far
        assert module_isolation.wipe_leftovers(c, empty) == []


def test_a_lock_held_elsewhere_fails_the_wipe_instead_of_hanging_it(request, _migrated, monkeypatch):
    """A connection that still holds a table must fail the run, not freeze it for ever.

    The holder below is what a longer-lived fixture that forgot to commit looks like. The
    wipe's very first query (is there a row?) already has to wait for that lock, so the
    time limit must be in force before it, not only before the TRUNCATE.
    """
    _, empty = request.config.stash[module_isolation.MIGRATED]
    monkeypatch.setattr(module_isolation, "LOCK_TIMEOUT", "200ms")   # not the real 30s
    with psycopg.connect(_migrated) as holder, psycopg.connect(_migrated) as c:
        # The lock an uncommitted TRUNCATE holds: nothing else may even read the table.
        holder.execute("LOCK TABLE drugref.ingest_run IN ACCESS EXCLUSIVE MODE")
        with pytest.raises(psycopg.errors.LockNotAvailable):
            module_isolation.wipe_leftovers(c, empty)
        c.rollback()
        holder.rollback()


def test_the_wipe_is_refused_rather_than_cascading_into_a_table_it_was_not_given(_migrated):
    """No `CASCADE`: a table that references a wiped one stops the wipe, loudly.

    `child` stands for a SEEDED table that a later migration points at an empty one. With
    `CASCADE` the wipe would empty it without a word, and every later module would run
    without its seed. Temporary tables, so nothing is left behind.
    """
    with psycopg.connect(_migrated) as c:
        c.execute("CREATE TEMP TABLE parent (id int PRIMARY KEY)")
        c.execute("CREATE TEMP TABLE child (id int REFERENCES parent)")
        c.execute("INSERT INTO parent VALUES (1)")
        c.execute("INSERT INTO child VALUES (1)")
        c.commit()
        with pytest.raises(psycopg.errors.FeatureNotSupported):
            module_isolation.wipe_leftovers(c, [("pg_temp", "parent")])
        c.rollback()
        assert c.execute("SELECT count(*) FROM child").fetchone()[0] == 1


def test_the_fixture_wipes_between_the_modules_of_a_real_run(request, _migrated, pytester):
    """End to end: one module commits a row, and the module after it finds none.

    The tests above call `wipe_leftovers` themselves, so they would all still pass if the
    FIXTURE stopped working (the wrong scope, a wipe that is never committed). So would
    the rest of the suite: its default order passed before the guard existed. This runs
    two throwaway modules under pytest with the fixture registered the way
    `tests/conftest.py` registers it, against this session's database.
    """
    _, empty = request.config.stash[module_isolation.MIGRATED]
    with psycopg.connect(_migrated) as c:
        module_isolation.wipe_leftovers(c, empty)        # whatever this module left so far
    pytester.makeconftest(f"""
        from tests import module_isolation
        from tests.module_isolation import _module_ends_as_migrated  # noqa: F401

        def pytest_configure(config):
            config.stash[module_isolation.MIGRATED] = ({_migrated!r}, {empty!r})
    """)
    pytester.makepyfile(
        test_a_commits=f"""
            import psycopg

            def test_commits_a_run():
                with psycopg.connect({_migrated!r}) as c:
                    c.execute({_INSERT_A_RUN!r})
        """,
        test_b_looks=f"""
            import psycopg

            def test_finds_no_run():
                with psycopg.connect({_migrated!r}) as c:
                    assert c.execute("SELECT count(*) FROM drugref.ingest_run").fetchone()[0] == 0
        """)
    pytester.runpytest_inprocess().assert_outcomes(passed=2)
