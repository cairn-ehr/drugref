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
import pytest
from psycopg import sql

from drugref import keys, overlay
from tests import class_profile_world as w
from tests.test_cli_curate import FIXTURE_REGRADED, seeded  # noqa: F401  (fixtures)
from tests.test_cli_signing import (  # noqa: F401  (wconn and the key: fixtures)
    _run, a_registerable_key, wconn)

_BY = ["--reviewed-by", "an operator", "--reviewed-against", "test"]
# A root db/027 seeds, so it has a live decision to revise or withdraw.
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


def _assert_refused_in_one_line(conn, table, argv, capsys, reason) -> None:
    """Run the command: exit 2, one stderr line saying why, and not one row kept."""
    def count():
        return conn.execute(f"SELECT count(*) FROM drugref.{table}").fetchone()[0]
    before = count()
    capsys.readouterr()
    assert _run(None, argv) == 2
    out = capsys.readouterr()
    assert out.out == ""
    (line,) = out.err.splitlines()
    assert line.startswith("drugref: ") and reason in line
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
    _assert_refused_in_one_line(conn, table, argv, capsys, "live rows for natural key")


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
    _assert_refused_in_one_line(conn, table, argv, capsys, "must reference a LATER row")
