"""`drugref audit no-effect` and the publish refusal (db/105, #396). DB-gated.

The rule and its three routes are tested in tests/test_ingest_no_effect.py; this file
tests only what the operator sees and what each exit code is.
"""
import argparse

import pytest

from drugref import cli, cli_no_effect, cli_signing_release, ingest_no_effect, signing
from tests import class_profile_world as w
from tests.test_ingest_no_effect import _an_ingest_unmasks, _finish


@pytest.fixture
def found(conn):
    """drugA reads "no effect" since an ingest run: (conn, the run's id, drugA)."""
    r = w.run(conn)
    _finish(conn, r)
    a = w.moiety(conn, r, "drugA")
    return conn, _an_ingest_unmasks(conn, r, a), a


def _args(seen_by=None, digest=None):
    return argparse.Namespace(seen_by=seen_by, digest=digest)


def test_nothing_to_see_exits_0(conn, capsys):
    assert cli_no_effect.handle_audit_no_effect(conn, _args()) == 0
    assert capsys.readouterr().out.strip() == (
        '"no effect" answers an ingest created that no reviewer has seen: 0')


def test_the_list_names_the_run_the_drug_and_the_command_and_exits_3(found, capsys):
    conn, run, a = found
    assert cli_no_effect.handle_audit_no_effect(conn, _args()) == 3
    out = capsys.readouterr().out
    assert "no reviewer has seen: 1" in out
    assert f"ingest run {run} (MED-RT/" in out
    assert f"drugA ({a}): potassium high" in out
    digest = ingest_no_effect.digest(ingest_no_effect.unseen(conn))
    assert f'drugref audit no-effect --seen-by "<reviewer>" --digest {digest}' in out


def test_seen_by_with_the_digest_records_and_empties_the_list(found, capsys):
    conn, _run, _a = found
    digest = ingest_no_effect.digest(ingest_no_effect.unseen(conn))
    assert cli_no_effect.handle_audit_no_effect(conn, _args("Dr X", digest)) == 0
    assert 'recorded: Dr X has seen 1 "no effect" answer(s)' in capsys.readouterr().out
    assert cli_no_effect.handle_audit_no_effect(conn, _args()) == 0


def test_a_digest_of_another_list_records_nothing_and_exits_1(found, capsys):
    conn, _run, _a = found
    assert cli_no_effect.handle_audit_no_effect(conn, _args("Dr X", "0" * 12)) == 1
    assert "nothing recorded" in capsys.readouterr().err
    assert len(ingest_no_effect.unseen(conn)) == 1


@pytest.mark.parametrize("args", [_args("Dr X", None), _args(None, "abc"),
                                  _args("  ", "abc")])
def test_half_an_acknowledgement_is_a_usage_error(found, capsys, args):
    conn, _run, _a = found
    assert cli_no_effect.handle_audit_no_effect(conn, args) == 2
    assert capsys.readouterr().err.startswith("drugref: --seen-by")
    assert len(ingest_no_effect.unseen(conn)) == 1


def test_the_command_is_on_the_audit_group():
    parsed = cli.build_parser().parse_args(
        ["audit", "no-effect", "--seen-by", "Dr X", "--digest", "abc"])
    assert parsed.handler is cli_no_effect.handle_audit_no_effect
    assert (parsed.seen_by, parsed.digest) == ("Dr X", "abc")


def test_publish_exits_1_names_the_command_and_publishes_nothing(
        found, tmp_path, monkeypatch, capsys):
    conn, _run, _a = found
    monkeypatch.delenv("DRUGREF_ARCHIVE", raising=False)
    key = tmp_path / "release.key"
    key.write_bytes(signing.generate_keypair().private_key)
    args = argparse.Namespace(release_tag="v-held", published_by="op", key=str(key))
    assert cli_signing_release._handle_publish(conn, args) == 1
    err = capsys.readouterr().err
    assert "not published: 1 (drug, analyte, direction)" in err
    assert "drugref audit no-effect" in err
    assert conn.execute("SELECT count(*) FROM drugref.release_manifest "
                        "WHERE release_tag = 'v-held'").fetchone() == (0,)


def test_an_ingest_command_ends_with_a_note_when_something_is_unseen(found, capsys):
    conn, _run, _a = found
    assert cli_no_effect.noted_after_ingest("ingest", conn, 0) == 0
    out = capsys.readouterr().out
    assert '1 (drug, analyte, direction) read "no effect" since an ingest' in out
    assert "drugref audit no-effect" in out


def test_the_note_is_silent_otherwise(found, conn, capsys):
    _conn, _run, _a = found
    assert cli_no_effect.noted_after_ingest("status", conn, 7) == 7   # not an ingest
    digest = ingest_no_effect.digest(ingest_no_effect.unseen(conn))
    ingest_no_effect.acknowledge(conn, seen_by="Dr X", expected_digest=digest)
    assert cli_no_effect.noted_after_ingest("ingest", conn, 0) == 0   # nothing unseen
    conn.execute(f"DROP VIEW {ingest_no_effect.UNSEEN_VIEW}")
    assert cli_no_effect.noted_after_ingest("ingest", conn, 3) == 3   # no db/105
    assert capsys.readouterr().out == ""
