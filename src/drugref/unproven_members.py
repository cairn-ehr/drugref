# src/drugref/unproven_members.py
"""Signed class lab-effect rulings whose member list no valid signature covers (#402).

WHY. A class ruling carries the list of drugs it was made for. That list decides which
drugs a class "does not hold" gives "no effect" (db/103). Signatures cover it only since
db/104 (`curated_lab_effect/v2`). One made earlier is genuine and the ruling reads
"signed", but the list could have been altered without anyone noticing.

Owner ruling, 2026-12-23 (issue 402, option 3): `releases.publish` refuses and names
these rulings until each is signed again. The reviewer app does not list them. An
UNSIGNED ruling is not one of them: signing is optional per ruling. Read-only.

The same refusal covers a signed ruling none of whose signatures verifies any more: a
list altered after a v2 signature, or a signing key since revoked as compromised.
Nothing vouches for that list either. Revoking a key that way therefore holds publishing
until its class rulings are signed again with a live key (a `rotated` or `retired` key
keeps the signatures it made).
"""
from dataclasses import dataclass

import psycopg

from drugref import curation_lab_effect, signatures, signing, signing_contexts

TARGET_KIND = "curated_lab_effect"
_MEMBERS_FIELD = "reach_members_sha256"


@dataclass(frozen=True)
class Ruling:
    """One ruling to be signed again, with what a person needs to recognise it."""
    ruling_id: int
    class_name: str
    analyte_code: str
    direction: str
    role: str
    verdict: str


class UnprovenMembers(RuntimeError):
    """A publish was refused: each of `rulings` needs a new signature."""

    def __init__(self, rulings: list[Ruling]):
        self.rulings = rulings
        super().__init__(
            f"{len(rulings)} signed class lab-effect ruling(s) have a member list no "
            "valid signature covers")


def _covers_members(payload_context: str) -> bool:
    """Whether a signature under this context covers the member list."""
    return _MEMBERS_FIELD in signing_contexts.FIELD_LISTS.get(payload_context, ())


def _is_unproven(conn, ruling_id: int) -> bool:
    """No signature on this signed ruling is both valid AND covers the list.

    A signature that fails to verify counts for nothing. So a ruling whose ONLY
    signature is bad (the list was altered after a v2 signature) or was made by a key
    since revoked as compromised is unproven too, not waved through as if unsigned."""
    return not any(v.verdict == signing.VALID and _covers_members(v.payload_context)
                   for v in signatures.verify_target(conn, TARGET_KIND, ruling_id))


def unproven(conn: psycopg.Connection) -> list[Ruling]:
    """Every live class ruling to sign again, oldest first. A `withdrawn` ruling is left
    out: no view reads it, so its member list decides nothing (db/095)."""
    signed = [Ruling(*row) for row in conn.execute(
        "SELECT r.curated_lab_effect_id, c.class_name, r.analyte_code, r.direction, "
        "       r.role, r.verdict "
        "FROM drugref.curated_lab_effect r "
        "JOIN drugref.substance_class c ON c.class_uuid = r.subject_class_uuid "
        "WHERE r.superseded_by IS NULL AND r.verdict <> %s "
        "AND EXISTS (SELECT 1 FROM drugref.assertion_signature s "
        "            WHERE s.target_kind = %s "
        "            AND s.target_id = r.curated_lab_effect_id) "
        "ORDER BY r.curated_lab_effect_id",
        (curation_lab_effect.WITHDRAWN, TARGET_KIND))]
    return [r for r in signed if _is_unproven(conn, r.ruling_id)]


def refuse_if_unproven(conn: psycopg.Connection) -> None:
    """Raise `UnprovenMembers` if any ruling must be signed again first."""
    found = unproven(conn)
    if found:
        raise UnprovenMembers(found)
