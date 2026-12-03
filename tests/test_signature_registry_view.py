# tests/test_signature_registry_view.py
"""db/098's per-signature registry view (#299).

`curated_signature_status` answers per TARGET ("is any signature unobjected?"). The
reviewer service needs the same answer per SIGNATURE: it verifies the Ed25519
mathematics Postgres cannot, and an ack is truly signed only when ONE signature both
verifies AND is unobjected. Checking the two separately would let a forged row by a
trusted key hide an ack whose only verifying signature is by a compromised key.

db/098 moved the "unobjected" rule into `assertion_signature_registry` and rebuilt
`curated_signature_status` on top of it, so the rule lives in one place.
test_signature_read_path.py still pins the per-target view's behaviour unchanged.
"""
import pytest

from drugref import keys, signing
from tests.test_signature_read_path import (
    AT_OR_AFTER, BEFORE, _VERDICT_CASES, _graded, _sign_under_a_key_with_status)


@pytest.mark.parametrize("status,signed_at,registered", _VERDICT_CASES)
def test_a_signatures_unobjected_flag_agrees_with_the_python_verdict(
        conn, a_graded_rule, status, signed_at, registered):
    """The per-signature flag is the same registry rule `signing.verdict` applies."""
    target_id = _graded(conn, a_graded_rule)
    fingerprint = _sign_under_a_key_with_status(
        conn, target_id, status=status, signed_at=signed_at, registered=registered)

    unobjected, public_key = conn.execute(
        "SELECT unobjected, public_key FROM drugref.assertion_signature_registry "
        "WHERE target_kind = 'curated_interaction' AND target_id = %s",
        (target_id,)).fetchone()
    python_verdict = signing.verdict(
        keys.key_status(conn, fingerprint), signature_ok=True, signed_at=signed_at)

    assert unobjected == (python_verdict == signing.VALID)
    # The service needs the key to verify with; an unregistered one has none.
    assert (public_key is not None) == registered


def test_the_flag_is_per_signature_not_per_target(conn, a_graded_rule):
    """Two signatures on ONE target, one by a compromised key and one by an active key.

    Each signature gets its own row and its own flag. A flag computed per target (say
    `bool_or` over the target) would mark the compromised signature unobjected too. The
    per-target view could not notice, since it still reads `signed`. But the reviewer
    service would then let that compromised but mathematically valid signature confirm an
    ack, which is the forgery db/098 exists to stop.
    """
    target_id = _graded(conn, a_graded_rule)
    compromised = _sign_under_a_key_with_status(
        conn, target_id, status="compromised", signed_at=BEFORE, registered=True)
    active = _sign_under_a_key_with_status(
        conn, target_id, status="active", signed_at=AT_OR_AFTER, registered=True)

    rows = conn.execute(
        "SELECT key_fingerprint, unobjected FROM drugref.assertion_signature_registry "
        "WHERE target_kind = 'curated_interaction' AND target_id = %s",
        (target_id,)).fetchall()

    assert sorted(rows) == sorted([(compromised, False), (active, True)])
    assert conn.execute(
        "SELECT signature_count, unobjected_count, signature_status "
        "FROM drugref.curated_signature_status "
        "WHERE target_kind = 'curated_interaction' AND target_id = %s",
        (target_id,)).fetchone() == (2, 1, "signed")
