"""A class lab-effect ruling's signature covers its member snapshot (db/104, issue 394).

DB-gated. Owner ruling 2026-12-22 (option 2): every class ruling, "holds" and "does not
hold" alike, signs a digest of the member list in `curated_lab_effect_reach` under
`curated_lab_effect/v2`, as the field `reach_members_sha256`. Since db/103 that list
decides which drugs a class "does not hold" gives "no effect", so it must not be
alterable under a signature that still passes.

The reach table is insert-only by trigger (db/090), so each test that alters a snapshot
switches that one trigger off inside its own transaction: the alteration under test is
the one a person with write access, or a fault, could make.
"""
import datetime as dt
import hashlib

import pytest

from drugref import (curation_lab_effect, keys, release_verification, releases,
                     signatures, signing, signing_contexts)
from tests import class_profile_world as w

V1, V2 = "curated_lab_effect/v1", "curated_lab_effect/v2"
AT = dt.datetime(2026, 12, 22, tzinfo=dt.timezone.utc)


@pytest.fixture
def world(conn):
    """A class P with two members A and B, and a registered signing key."""
    r = w.run(conn)
    a, b = w.moiety(conn, r, "drugA"), w.moiety(conn, r, "drugB")
    p = w.klass(conn, r, "ClassP")
    w.member(conn, r, a, p)
    w.member(conn, r, b, p)
    kp = signing.generate_keypair()
    keys.register(conn, public_key=kp.public_key, holder="drugref.org",
                  registered_by="an operator")
    return conn, a, b, p, kp


def _rule(conn, **kw):
    rid, _ = curation_lab_effect.record_lab_effect_ruling(
        conn, analyte_code="potassium", direction="high", reviewed_by="Dr X",
        reviewed_against="label 2026",
        **{"verdict": "does_not_hold", "role": "causes", **kw})
    return rid


def _digest(conn, rid):
    return conn.execute(
        "SELECT reach_members_sha256 FROM drugref.curated_lab_effect_payload "
        "WHERE curated_lab_effect_id = %s", (rid,)).fetchone()[0]


def _sign(conn, kp, rid, context=None):
    """Record one signature on ruling `rid`, under `context` (default: today's)."""
    fp = signing.fingerprint(kp.public_key)
    context, payload = signatures.payload_for(
        conn, "curated_lab_effect", rid, key_fingerprint=fp, signed_at=AT,
        payload_context=context)
    signatures.record(conn, target_kind="curated_lab_effect", target_id=rid,
                      payload_context=context, payload=payload, key_fingerprint=fp,
                      signature=signing.sign(kp.private_key, payload), signed_at=AT)
    return context


def _alter_snapshot(conn, rid, members):
    """Give ruling `rid` another member list, as a fault or an insider could."""
    conn.execute("ALTER TABLE drugref.curated_lab_effect_reach "
                 "DISABLE TRIGGER curated_lab_effect_reach_insert_only")
    conn.execute("UPDATE drugref.curated_lab_effect_reach SET members = %s "
                 "WHERE curated_lab_effect_id = %s", (members, rid))


def _verdicts(conn, rid):
    return [v.verdict
            for v in signatures.verify_target(conn, "curated_lab_effect", rid)]


def test_the_digest_is_sha256_of_the_sorted_members_joined_by_commas(world):
    """Checkable by hand: `printf '%s' 'uuid1,uuid2' | sha256sum`."""
    conn, a, b, p, _kp = world
    rid = _rule(conn, subject_class_uuid=p)
    joined = ",".join(sorted(str(m) for m in (a, b)))
    assert _digest(conn, rid) == hashlib.sha256(joined.encode()).hexdigest()


def test_the_stored_order_of_the_members_does_not_change_the_digest(world):
    """The digest states a SET: the same members in another order are the same list."""
    conn, a, b, p, _kp = world
    rid = _rule(conn, subject_class_uuid=p)
    before = _digest(conn, rid)
    _alter_snapshot(conn, rid, sorted([a, b], reverse=True))
    assert _digest(conn, rid) == before


def test_a_drug_ruling_and_a_class_ruling_without_a_snapshot_have_no_digest(world):
    """NULL, never the digest of an empty list: "no snapshot" (covers nobody, db/103)
    and "a snapshot of no members" must not sign the same bytes."""
    conn, a, _b, p, _kp = world
    assert _digest(conn, _rule(conn, subject_moiety_uuid=a)) is None
    conn.execute(
        "INSERT INTO drugref.curated_lab_effect (subject_class_uuid, analyte_code, "
        "direction, role, verdict, source, reviewed_by, reviewed_against) VALUES "
        "(%s, 'potassium', 'low', 'causes', 'does_not_hold', 'DRUGREF', 'Dr X', 'l')",
        (p,))
    (bare,) = conn.execute(
        "SELECT max(curated_lab_effect_id) FROM drugref.curated_lab_effect").fetchone()
    assert _digest(conn, bare) is None
    rid = _rule(conn, subject_class_uuid=p, role="monitoring")
    _alter_snapshot(conn, rid, [])
    assert _digest(conn, rid) == hashlib.sha256(b"").hexdigest()


def test_a_new_signature_is_made_under_v2_and_names_the_digest(world):
    conn, _a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    assert _sign(conn, kp, rid) == V2
    _context, fields = signatures.payload_fields(
        conn, "curated_lab_effect", rid, key_fingerprint="f", signed_at=AT)
    assert dict(fields)["reach_members_sha256"] == _digest(conn, rid)
    assert _verdicts(conn, rid) == [signing.VALID]


@pytest.mark.parametrize("verdict", ["holds", "does_not_hold"])
def test_an_altered_snapshot_fails_the_rulings_signature(world, verdict):
    """THE DEFECT: before db/104 this signature still verified."""
    conn, a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p, verdict=verdict)
    _sign(conn, kp, rid)
    _alter_snapshot(conn, rid, [a])
    assert _verdicts(conn, rid) == [signing.BAD_SIGNATURE]


def test_an_altered_snapshot_makes_release_verification_fail(world):
    """Issue 394's "done when": alter one member, expect the refusal. The ruling is not
    even signed here: the release's own entry digest covers the list."""
    conn, a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    releases.publish(conn, release_tag="v-394", published_by="test",
                     private_key=kp.private_key,
                     key_fingerprint=signing.fingerprint(kp.public_key))
    assert release_verification.verify_release(conn, "v-394").is_intact
    _alter_snapshot(conn, rid, [a])
    verdict = release_verification.verify_release(conn, "v-394")
    assert not verdict.is_intact
    assert [kind for kind, _key in verdict.altered] == ["curated_lab_effect"]


def test_a_v1_signature_still_verifies_and_does_not_cover_the_snapshot(world):
    """A ruling signed before db/104 stays signed; its snapshot stays unproven until a
    reviewer signs it again (the issue's stated cost of option 2)."""
    conn, a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    assert _sign(conn, kp, rid, V1) == V1
    assert _verdicts(conn, rid) == [signing.VALID]
    _alter_snapshot(conn, rid, [a])
    assert _verdicts(conn, rid) == [signing.VALID]


def test_a_deleted_snapshot_fails_a_v2_signature(world):
    """Deleting the reach row turns the signed digest into NULL ("covers nobody"): a
    different payload, so the signature fails rather than passing over a lost list."""
    conn, _a, _b, p, kp = world
    rid = _rule(conn, subject_class_uuid=p)
    _sign(conn, kp, rid)
    conn.execute("ALTER TABLE drugref.curated_lab_effect_reach "
                 "DISABLE TRIGGER curated_lab_effect_reach_insert_only")
    conn.execute("DELETE FROM drugref.curated_lab_effect_reach "
                 "WHERE curated_lab_effect_id = %s", (rid,))
    assert _digest(conn, rid) is None
    assert _verdicts(conn, rid) == [signing.BAD_SIGNATURE]


def test_a_release_published_under_v1_still_verifies(world):
    """A manifest whose lab-effect entries were recorded under v1 is compared so. The
    entries are checked to carry v1: were publish to ignore the context, the release
    would still verify under v2 and this test would prove nothing about v1."""
    conn, _a, _b, p, kp = world
    _rule(conn, subject_class_uuid=p)
    conn.execute("UPDATE drugref.signature_target_kind SET payload_context = %s "
                 "WHERE target_kind = 'curated_lab_effect'", (V1,))
    releases.publish(conn, release_tag="v-old", published_by="test",
                     private_key=kp.private_key,
                     key_fingerprint=signing.fingerprint(kp.public_key))
    conn.execute("UPDATE drugref.signature_target_kind SET payload_context = %s "
                 "WHERE target_kind = 'curated_lab_effect'", (V2,))
    contexts = {row[0] for row in conn.execute(
        "SELECT e.payload_context FROM drugref.release_manifest_entry e "
        "JOIN drugref.release_manifest m USING (manifest_id) "
        "WHERE m.release_tag = 'v-old' AND e.target_kind = 'curated_lab_effect'")}
    assert contexts == {V1}
    assert release_verification.verify_release(conn, "v-old").is_intact


def test_the_v2_field_list_accounts_for_every_column(conn):
    """The alarm of tests/test_signing_payload_coverage.py for this kind, whose target
    is a VIEW: its columns are the ruling table's plus `reach_members_sha256`, and v2
    signs all of them but the surrogate key and `superseded_by`. A new column on the
    table fails here (the view was created with the columns the table had), forcing a
    deliberate v3 or a stated exclusion. v1 is v2 without the digest and is never
    minted again."""
    def columns(table):
        return {row[0] for row in conn.execute(
            "SELECT column_name FROM information_schema.columns "
            "WHERE table_schema = 'drugref' AND table_name = %s", (table,)).fetchall()}

    def content(context):
        return [f for f in signing_contexts.FIELD_LISTS[context]
                if f not in signing_contexts.ATTESTATION_FIELDS]

    view = columns("curated_lab_effect_payload")
    assert view == columns("curated_lab_effect") | {"reach_members_sha256"}
    assert view == set(content(V2)) | {"curated_lab_effect_id", "superseded_by"}
    assert content(V2) == content(V1) + ["reach_members_sha256"]
    assert (signing_contexts.NATURAL_KEY_COLUMNS[V2]
            == signing_contexts.NATURAL_KEY_COLUMNS[V1])
    assert conn.execute(
        "SELECT target_table, payload_context FROM drugref.signature_target_kind "
        "WHERE target_kind = 'curated_lab_effect'").fetchone() == (
        "curated_lab_effect_payload", V2)
