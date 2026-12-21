# src/drugref/ingest_no_effect.py
"""Every "no effect" an ingest created that no reviewer has seen (db/105, #396).

WHY. A drug reads "no effect" for (analyte, direction) only when all four roles are
ruled out and nothing masks that. A reviewer's ruling write previews every drug it
would leave reading "no effect". An ingest writes no ruling, so nobody is shown
anything, yet it can make a drug read "no effect": a drug rejoins a class whose "does
not hold" covers it, a label is rebuilt without the reading that masked it, or a class
"holds" stops reaching a drug that left the class.

db/105 owns the rule: when a run opens it records who reads "no effect", and when the
run finishes every pair that newly does is a FINDING. This module only reads the
findings nobody has seen, records that a reviewer has seen them, and refuses a publish
while any is unseen. Nothing here commits.
"""
import hashlib
import uuid
from dataclasses import dataclass
from datetime import datetime

import psycopg

UNSEEN_VIEW = "drugref.ingest_no_effect_unseen"
SEEN_TABLE = "drugref.ingest_no_effect_seen"


@dataclass(frozen=True)
class Finding:
    """One (drug, analyte, direction) an ingest run made read "no effect", unseen.

    `source`, `writer` and `upstream_release` are the run's (`ingest_run`): which
    ingest, of which release, made it so.
    """
    finding_id: int
    ingest_run_id: int
    moiety_uuid: uuid.UUID
    display_name: str
    analyte_code: str
    direction: str
    source: str
    writer: str
    upstream_release: str
    found_at: datetime


class UnseenNoEffect(RuntimeError):
    """A publish was refused: `findings` are unseen. Fix: `drugref audit no-effect`."""

    def __init__(self, findings: list[Finding]):
        self.findings = findings
        super().__init__(
            f"{len(findings)} (drug, analyte, direction) read \"no effect\" since an "
            "ingest and no reviewer has seen them")


class ListChanged(RuntimeError):
    """The unseen list is not the one the reviewer was shown (its digest differs)."""


def unseen(conn: psycopg.Connection) -> list[Finding]:
    """Every finding no reviewer has seen whose pair still reads "no effect", by drug
    name, analyte, direction, then run (one pair may be found by two runs)."""
    return [Finding(*row) for row in conn.execute(
        "SELECT finding_id, ingest_run_id, moiety_uuid, display_name, analyte_code, "
        "       direction, source, writer, upstream_release, found_at "
        f"FROM {UNSEEN_VIEW} "
        "ORDER BY display_name, moiety_uuid, analyte_code, direction, finding_id")]


def digest(findings: list[Finding]) -> str:
    """A short name for exactly this list (12 hex digits of SHA-256 over the sorted
    finding ids), so "I have seen the list" can say WHICH list. Order-free."""
    ids = ",".join(str(i) for i in sorted(f.finding_id for f in findings))
    return hashlib.sha256(ids.encode("ascii")).hexdigest()[:12]


def refuse_if_unseen(conn: psycopg.Connection) -> None:
    """Raise `UnseenNoEffect` when any finding is unseen. `releases.publish` calls
    this first: a "no effect" no reviewer was shown must not be published."""
    found = unseen(conn)
    if found:
        raise UnseenNoEffect(found)


def acknowledge(conn: psycopg.Connection, *, seen_by: str,
                expected_digest: str) -> list[Finding]:
    """Record that `seen_by` has seen every unseen finding; return those recorded.

    `expected_digest` is `digest()` of the list the reviewer was shown. If the list
    has changed since (another ingest finished, a ruling masked a drug), raises
    `ListChanged` and writes nothing: nobody may vouch for a list they did not see.
    Only the findings read here are recorded, so one that appears after the read is
    still unseen.

    Two reviewers shown the same list: once the first has committed the list is
    empty, so the second gets `ListChanged` (it now has 0 entries). Only if both read
    it before either commits do both get here; then the first one's name is kept
    (`ON CONFLICT DO NOTHING`) and the second is returned only what it recorded.
    """
    if not seen_by.strip():
        raise ValueError("seen_by must name the reviewer")
    found = unseen(conn)
    if digest(found) != expected_digest:
        raise ListChanged(
            f"the list changed: it now has {len(found)} entries (digest "
            f"{digest(found)}), not the list with digest {expected_digest}")
    recorded = []
    for finding in found:
        inserted = conn.execute(
            f"INSERT INTO {SEEN_TABLE} (finding_id, seen_by) VALUES (%s, %s) "
            "ON CONFLICT DO NOTHING RETURNING finding_id",
            (finding.finding_id, seen_by)).fetchone()
        if inserted is not None:
            recorded.append(finding)
    return recorded
