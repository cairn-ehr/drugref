"""Publishing refuses while a signed class ruling's member list is unproven (#402).

DB-gated. A signature made under `curated_lab_effect/v1` (before db/104) is genuine but
does not cover the ruling's member list, which decides whom a class "does not hold"
gives "no effect". Owner ruling 2026-12-23 (option 3): publish names such rulings and
waits until each is signed again.
"""
import argparse

import pytest

from drugref import cli_signing_release, keys, releases, signing, unproven_members
from tests.test_lab_effect_reach_signed import (  # noqa: F401  (world is a fixture)
    V1, V2, _alter_snapshot, _rule, _sign, world)


def _listed(conn):
    return [r.ruling_id for r in unproven_members.unproven(conn)]


def _publish(conn, kp):
    return releases.publish(conn, release_tag="v-402", published_by="test",
                            private_key=kp.private_key,
                            key_fingerprint=signing.fingerprint(kp.public_key))


@pytest.mark.parametrize("verdict", ["holds", "does_not_hold"])
def test_a_class_ruling_signed_under_v1_holds_publishing_until_signed_again(
        world, verdict):  # noqa: F811
    """Issue 402's "done when": listed until a v2 signature is added."""
    conn, _a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p, verdict=verdict)
    _sign(conn, kp, rid, V1)
    with pytest.raises(unproven_members.UnprovenMembers) as refusal:
        _publish(conn, kp)
    (found,) = refusal.value.rulings
    assert (found.ruling_id, found.class_name, found.analyte_code, found.direction,
            found.role, found.verdict) == (rid, "ClassP", "potassium", "high",
                                           "causes", verdict)
    assert conn.execute("SELECT count(*) FROM drugref.release_manifest "
                        "WHERE release_tag = 'v-402'").fetchone() == (0,)
    _sign(conn, kp, rid, V2)
    assert _listed(conn) == []
    _publish(conn, kp)


def test_an_unsigned_ruling_and_a_drug_ruling_hold_nothing_back(world):  # noqa: F811
    """Unsigned is an ordinary state, and a drug ruling has no member list."""
    conn, a, _b, p, kp = world
    _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, _rule(conn, subject_moiety_uuid=a), V1)
    assert _listed(conn) == []


def test_a_superseded_or_withdrawn_ruling_holds_nothing_back(world):  # noqa: F811
    """Neither is read by any view, so its member list decides nothing."""
    conn, _a, _b, p, kp = world
    _sign(conn, kp, _rule(conn, subject_class_uuid=p), V1)
    _sign(conn, kp, _rule(conn, subject_class_uuid=p, verdict="withdrawn"), V1)
    assert _listed(conn) == []


def test_a_v2_signature_that_does_not_verify_proves_nothing(world):  # noqa: F811
    """The list was altered after the v2 signature; the v1 one still reads valid."""
    conn, a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, rid, V1)
    _sign(conn, kp, rid, V2)
    assert _listed(conn) == []
    _alter_snapshot(conn, rid, [a])
    assert _listed(conn) == [rid]


def test_an_altered_list_holds_publishing_when_no_signature_verifies(world):  # noqa: F811
    """Signed under v2 only, as every ruling since db/104 is: once the list is altered
    its one signature is bad, and a ruling nobody can vouch for must not publish."""
    conn, a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, rid, V2)
    assert _listed(conn) == []
    _alter_snapshot(conn, rid, [a])
    assert _listed(conn) == [rid]
    with pytest.raises(unproven_members.UnprovenMembers):
        _publish(conn, kp)


def test_a_signature_by_a_compromised_key_proves_nothing(world):  # noqa: F811
    """Revoking the key must not be a way to lift the refusal."""
    conn, _a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, rid, V2)
    keys.revoke(conn, key_fingerprint=signing.fingerprint(kp.public_key),
                status="compromised", revoked_by="an operator")
    assert _listed(conn) == [rid]


def test_the_publish_command_names_the_ruling_and_the_fix(
        world, tmp_path, monkeypatch, capsys):  # noqa: F811
    conn, _a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, rid, V1)
    monkeypatch.delenv("DRUGREF_ARCHIVE", raising=False)
    key = tmp_path / "release.key"
    key.write_bytes(kp.private_key)
    args = argparse.Namespace(release_tag="v-402", published_by="op", key=str(key))
    assert cli_signing_release._handle_publish(conn, args) == 1
    assert conn.execute("SELECT count(*) FROM drugref.release_manifest "
                        "WHERE release_tag = 'v-402'").fetchone() == (0,)
    err = capsys.readouterr().err
    assert "not published: 1 signed class lab-effect ruling(s)" in err
    assert f"ruling {rid}: ClassP, potassium high, causes: does_not_hold" in err
    assert "drugref sign --target-kind curated_lab_effect --target-id <ruling>" in err
