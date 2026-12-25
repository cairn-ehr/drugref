# tests/test_module_isolation.py
"""The guard that hands every test module the database as the migrations left it (issue 418).

DB-gated. The guard itself is `tests/module_isolation.py`; read its docstring for why it
exists. These tests drive its two functions directly, on connections of their own: the
`conn` fixture is deliberately NOT used, because an open transaction that has touched a
table would make the wipe wait for a lock.
"""
import psycopg

from tests import module_isolation

RUNS = ("drugref", "ingest_run")
LEDGER = ("drugref", "schema_migration")


def _commit_a_run(dsn):
    """Leave one committed row behind, the way an orchestrator under test does."""
    with psycopg.connect(dsn) as c:
        c.execute(
            "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer)"
            " VALUES ('UNII', 'v', 'issue-418', 'unii_run')")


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
        # RESTART IDENTITY: the next module's first run is run 1 again, not run 2.
        new_id = c.execute(
            "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer)"
            " VALUES ('UNII', 'v', 'issue-418', 'unii_run') RETURNING ingest_run_id").fetchone()[0]
        c.rollback()
    assert new_id == 1


def test_a_database_with_nothing_left_behind_reports_nothing(request, _migrated):
    _, empty = request.config.stash[module_isolation.MIGRATED]
    with psycopg.connect(_migrated) as c:
        module_isolation.wipe_leftovers(c, empty)        # whatever this module left so far
        assert module_isolation.wipe_leftovers(c, empty) == []
