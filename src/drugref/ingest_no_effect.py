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
findings nobody has seen, and refuses a publish while any is unseen.

NOTHING HERE RECORDS "SEEN", on purpose (#406, owner ruling 2026-12-27). Only the
review service does, for the reviewer who is logged in (reviewer-service
`ingest_no_effect.rs`). A name passed in here would be a name somebody typed, which
proves nothing about who looked.
"""
import uuid
from dataclasses import dataclass
from datetime import datetime

import psycopg

UNSEEN_VIEW = "drugref.ingest_no_effect_unseen"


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
    """A publish was refused: `findings` are unseen. Fix: a reviewer confirms the list
    in the reviewer app (`drugref audit no-effect` prints it)."""

    def __init__(self, findings: list[Finding]):
        self.findings = findings
        super().__init__(
            f"{len(findings)} (drug, analyte, direction) read \"no effect\" since an "
            "ingest and no reviewer has seen them")


def unseen(conn: psycopg.Connection) -> list[Finding]:
    """Every finding no reviewer has seen whose pair still reads "no effect", by drug
    name, analyte, direction, then run (one pair may be found by two runs)."""
    return [Finding(*row) for row in conn.execute(
        "SELECT finding_id, ingest_run_id, moiety_uuid, display_name, analyte_code, "
        "       direction, source, writer, upstream_release, found_at "
        f"FROM {UNSEEN_VIEW} "
        "ORDER BY display_name, moiety_uuid, analyte_code, direction, finding_id")]


def refuse_if_unseen(conn: psycopg.Connection) -> None:
    """Raise `UnseenNoEffect` when any finding is unseen. `releases.publish` calls
    this first: a "no effect" no reviewer was shown must not be published."""
    found = unseen(conn)
    if found:
        raise UnseenNoEffect(found)
