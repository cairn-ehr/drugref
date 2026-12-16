"""A CLI write that loses a race prints one line and exits 2, never a traceback (#379).

Two operators (or the CLI and the reviewer service) write the same key at the same
moment. The database refuses the loser and nothing of it is kept, but WHERE it refuses
depends on the timing:

- at COMMIT: the rival's row is also live, so the deferred single-live check fires;
- inside the supersession: the rival's row is NEWER than ours, and an older row may not
  supersede it ("must reference a LATER row").

THE RIVAL IS A COPY OF THE ROW THE COMMAND JUST WROTE, inserted on the same connection
at the moment named above. That is what the loser's transaction sees once the rival has
committed, with no second connection to synchronise; the real two-connection race is
tests/test_single_live_races.py. Nothing here reaches disk: `wconn` (test_cli_signing)
turns each commit into a savepoint that still fires the deferred checks.
"""
import psycopg
import pytest
from psycopg import sql

from drugref import cli_curate, keys, overlay
from tests import class_profile_world as w
from tests.test_cli_curate import (  # noqa: F401  (fixtures)
    FIXTURE_BAD_SEVERITY, FIXTURE_REGRADED, seeded)
from tests.test_cli_signing import (  # noqa: F401  (wconn and the key: fixtures)
    _run, a_registerable_key, wconn)

_BY = ["--reviewed-by", "an operator", "--reviewed-against", "test"]
# A root db/010 seeds, so it has a live decision to revise or withdraw.
_SEEDED = ["--source", "MED-RT", "--code", "N0000009020"]


def _policy_record(request):
    return "class_expansion_policy", [
        "policy", "record", *_SEEDED, "--decision", "allow",
        "--class-name", "a class", "--rationale", "r", *_BY]


def _policy_withdraw(request):
    return "class_expansion_policy", [
        "policy", "withdraw", *_SEEDED, "--rationale", "r", *_BY]


def _curate_onchigh(request):
    request.getfixturevalue("seeded")
    path = request.getfixturevalue("FIXTURE_REGRADED")
    return "curated_interaction", ["curate", "onchigh", "--path", str(path), *_BY]


def _keys_register(request):
    key = request.getfixturevalue("a_registerable_key")
    return "signing_key", ["keys", "register", "--public-key", str(key["path"]),
                           "--holder", "a curator", "--registered-by", "an operator"]


def _keys_revoke(request):
    key = request.getfixturevalue("a_registerable_key")
    keys.register(request.getfixturevalue("conn"), public_key=key["public"],
                  holder="a curator", registered_by="an operator")
    return "signing_key", ["keys", "revoke", "--key-fingerprint", key["fingerprint"],
                           "--status", "retired", "--revoked-by", "an operator"]


def _profile_rule(request):
    conn = request.getfixturevalue("conn")
    run = w.run(conn)
    moiety, condition = w.moiety(conn, run, "rdrug"), w.condition(conn, run, "Rcond")
    return "curated_property_ruling", [
        "profile", "rule", "--moiety", str(moiety), "--relationship", "CI_with",
        "--object-kind", "condition", "--object", str(condition),
        "--verdict", "holds", *_BY]


_REVISERS = [_policy_record, _policy_withdraw, _curate_onchigh, _keys_revoke,
             _profile_rule]


def _insert_rival(conn, table: str) -> None:
    """Copy the newest row of `table` as another live row, under the next id."""
    pk, columns = conn.execute(
        "SELECT (SELECT a.attname FROM pg_index i JOIN pg_attribute a "
        "        ON a.attrelid = i.indrelid AND a.attnum = i.indkey[0] "
        "        WHERE i.indrelid = t.oid AND i.indisprimary), "
        "       (SELECT array_agg(attname::text) FROM pg_attribute "
        "        WHERE attrelid = t.oid AND attnum > 0 AND NOT attisdropped "
        "        AND attgenerated = '' AND attname <> 'superseded_by') "
        "FROM pg_class t WHERE t.oid = %s::regclass", (f"drugref.{table}",)).fetchone()
    columns.remove(pk)
    conn.execute(sql.SQL(
        "INSERT INTO drugref.{t} ({cols}) SELECT {cols} FROM drugref.{t} "
        "ORDER BY {pk} DESC LIMIT 1").format(
            t=sql.Identifier(table), pk=sql.Identifier(pk),
            cols=sql.SQL(", ").join(map(sql.Identifier, columns))))


def _assert_refused_in_one_line(conn, wconn, table, argv, capsys, reason) -> None:  # noqa: F811
    """Run the command: exit 2, one stderr line saying why, and not one row kept.

    The second count() also proves the handler rolled back: without that the
    transaction is still aborted and the query raises.
    """
    def count():
        return conn.execute(f"SELECT count(*) FROM drugref.{table}").fetchone()[0]
    before = count()
    capsys.readouterr()
    assert _run(wconn, argv) == 2
    out = capsys.readouterr()
    assert out.out == ""
    (line,) = out.err.splitlines()
    assert line.startswith("drugref: ") and reason in line
    # Without this, "2 live rows" reads as "my row is in" -- and the row may be the
    # revocation of a stolen key.
    assert "nothing was written" in line
    assert count() == before


@pytest.mark.parametrize("command", [*_REVISERS, _keys_register])
def test_a_rival_found_at_commit(
        command, request, conn, wconn, monkeypatch, capsys):  # noqa: F811
    table, argv = command(request)
    wconn.commit()      # what the command finds already there survives its rollback
    real_commit = wconn.commit

    def commit_after_the_rival():
        _insert_rival(conn, table)
        real_commit()

    monkeypatch.setattr(wconn, "commit", commit_after_the_rival)
    _assert_refused_in_one_line(
        conn, wconn, table, argv, capsys, "live rows for natural key")


@pytest.mark.parametrize("command", _REVISERS)
def test_a_rival_found_by_the_supersession(
        command, request, conn, wconn, monkeypatch, capsys):  # noqa: F811
    table, argv = command(request)
    wconn.commit()
    real_supersede = overlay.supersede

    def supersede_after_the_rival(*args):
        _insert_rival(conn, table)
        real_supersede(*args)

    monkeypatch.setattr(overlay, "supersede", supersede_after_the_rival)
    _assert_refused_in_one_line(
        conn, wconn, table, argv, capsys, "must reference a LATER row")


def test_curate_onchigh_losing_a_deadlock(
        request, conn, wconn, monkeypatch, capsys):  # noqa: F811
    """Two runs whose files list the same rules in opposite orders can deadlock; the
    database kills one. Raised by hand here, with the SQLSTATE postgres uses."""
    table, argv = _curate_onchigh(request)
    wconn.commit()

    def deadlocked(conn, **kwargs):
        conn.execute("DO $$ BEGIN RAISE EXCEPTION 'deadlock detected' "
                     "USING ERRCODE = '40P01'; END $$")

    monkeypatch.setattr(cli_curate, "curate_onchigh", deadlocked)
    _assert_refused_in_one_line(conn, wconn, table, argv, capsys, "deadlock detected")


def test_curate_onchigh_still_raises_on_a_bad_file(
        seeded, wconn, FIXTURE_BAD_SEVERITY):  # noqa: F811
    """A value the schema forbids is a defect in the file, never a lost race: the catch
    must not widen to every database error."""
    with pytest.raises(psycopg.errors.ForeignKeyViolation):
        _run(wconn, ["curate", "onchigh", "--path", str(FIXTURE_BAD_SEVERITY), *_BY])


def test_curate_onchigh_reports_and_commits_a_clean_run(
        request, wconn, capsys):  # noqa: F811
    _, argv = _curate_onchigh(request)
    before = wconn.commit_count
    assert _run(wconn, argv) == 0
    assert wconn.commit_count == before + 1
    assert capsys.readouterr().out.startswith("curate onchigh: ")
