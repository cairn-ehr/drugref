# tests/module_isolation.py
"""Every test module starts on the database as the migrations left it (issue 418).

⇒ THE PROBLEM. The `conn` fixture rolls back after each test, but much of the code under
test commits for itself (every ingest orchestrator, every CLI command), and a committed
row survives that rollback. The modules that exercise such code TRUNCATE in an autouse
fixture BEFORE each test, which isolates their own tests from each other and nothing
else: whatever the module's last test committed stayed in the session database for
every module that ran later. Measured on the whole suite when this was written, ten
modules left rows behind, and the suite passed only because, in alphabetical order, the
next module to care happened to truncate first. Two pairs that do not:

    uv run pytest tests/test_medrt_run.py tests/test_release_archive.py
    uv run pytest tests/test_mesh_run.py tests/test_class_registry_source_neutral.py

Both failed before this guard (an `ArchiveIncomplete` and a `UniqueViolation` that had
nothing to do with the code under test) and pass with it.

⇒ THE FIX, ONCE, INSTEAD OF IN EVERY MODULE. `_migrated` (conftest) records which tables
the migrations left empty. After each module, `_module_ends_as_migrated` empties all of
them if any now holds a row. A new module that commits is covered without its author
remembering anything.

A module's own truncate-before-each-test fixture is STILL NEEDED: this guard runs
between modules, not between the tests of one module.

⇒ WHAT IT DOES NOT COVER.

- Tables the migrations seed (the expansion roots, the schema ledger, the vocabularies).
  They cannot be emptied, and their row count legitimately grows:
  `class_expansion_policy` is append-only, so `tests/test_cli_policy.py` and
  `tests/test_expansion_policy.py` undo a committed revision by recording a further one.
  A test that commits to a seeded table must restore it itself, as those two do.
- Generated ids. An INSERT uses up a sequence value even when it is rolled back, and a
  module whose tests only rolled back leaves no row, so nothing is wiped and its
  sequences stay where they were: the next module's first ingest run may be run 7. A
  test that asserts on a generated id restarts the sequence in its own module's
  `_clean` fixture (`TRUNCATE ... RESTART IDENTITY`), as `tests/test_fda_cyp_run.py`
  does.
"""
import psycopg
import pytest
from psycopg import sql

#: Where `_migrated` leaves `(dsn, tables_the_migrations_left_empty)` for the guard.
#: Absent until a test first asks for the database, so a run of pure unit tests never
#: connects to anything on this guard's account.
MIGRATED = pytest.StashKey[tuple]()

#: How long the wipe waits for a table that another connection has locked.
LOCK_TIMEOUT = "30s"


def _tables_with_rows(conn, tables):
    """Which of `tables` (pairs of schema and table name) hold at least one row."""
    if not tables:
        return []
    probes = [
        sql.SQL("SELECT {}, {} WHERE EXISTS (SELECT 1 FROM {})").format(
            sql.Literal(schema), sql.Literal(table), sql.Identifier(schema, table))
        for schema, table in tables]
    return sorted(conn.execute(sql.SQL(" UNION ALL ").join(probes)).fetchall())


def empty_tables(conn):
    """Every ordinary table that holds no row, as sorted `(schema, table)` pairs.

    Called once, straight after the migrations, so "empty" means "the migrations put
    nothing here": a row found in one of these later was committed by a test.
    """
    tables = conn.execute(
        "SELECT schemaname, tablename FROM pg_tables "
        "WHERE schemaname NOT IN ('pg_catalog', 'information_schema')").fetchall()
    return tuple(sorted(set(tables) - set(_tables_with_rows(conn, tables))))


def wipe_leftovers(conn, empty):
    """Empty every table in `empty` if any of them holds a row; return the ones that did.

    The caller commits (psycopg's `with` block does). The returned list is what a module
    left behind, which is the first thing to print when chasing an order-dependent test.

    ALL of `empty` is truncated in one statement, not only the tables found dirty, and
    WITHOUT `CASCADE`. PostgreSQL refuses to truncate a table that another table
    references unless both are in the same statement, so naming every empty table
    satisfies it, and a foreign-key refusal then means that a table OUTSIDE this list
    references one of these: normally a seeded one. `CASCADE` would silently empty that
    seeded table instead, and every later module would run without its seed.

    TRUNCATE rather than DELETE because the append-only floor's row-level triggers
    refuse a DELETE on `substance_moiety` and `identity_claim` (the same reason every
    module-level `_clean` fixture uses it). `RESTART IDENTITY` puts the id sequences back
    too, but only when there is a wipe: see "what it does not cover" in the module
    docstring.
    """
    # A connection left open inside a transaction by a longer-lived fixture would make
    # this wait for its lock for ever. Fail after LOCK_TIMEOUT instead. Set BEFORE the
    # look for rows, not only before the TRUNCATE: an uncommitted TRUNCATE elsewhere
    # blocks even a read. (`true` = for this transaction only, like SET LOCAL.)
    conn.execute("SELECT set_config('lock_timeout', %s, true)", (LOCK_TIMEOUT,))
    left = _tables_with_rows(conn, empty)
    if left:
        conn.execute(sql.SQL("TRUNCATE {} RESTART IDENTITY").format(
            sql.SQL(", ").join(sql.Identifier(schema, table) for schema, table in empty)))
    return left


@pytest.fixture(scope="module", autouse=True)
def _module_ends_as_migrated(request):
    """After each test module, empty whatever it committed (see the module docstring).

    Registered for the whole suite by the import in `tests/conftest.py`.
    """
    yield
    migrated = request.config.stash.get(MIGRATED, None)
    if migrated is None:        # no test has used the database yet: nothing to wipe
        return
    dsn, empty = migrated
    with psycopg.connect(dsn) as conn:
        wipe_leftovers(conn, empty)
