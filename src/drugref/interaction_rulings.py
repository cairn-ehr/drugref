"""What a reviewer's interaction answer does to the prescribing alerts (#204, db/108).

Three owner rulings (2026-12-23) decide every line here:
  * a "yes" on TWO NAMED DRUGS raises an alert with no severity (exact_ddi_pair's
    DRUGREF arm);
  * a "no" on them never removes one, it is shown beside the alert
    (ruled_interaction_exception);
  * an answer about a drug and a whole CLASS raises no alert and removes none.

So the help page and the alerts can differ, and wherever they do the page must say so.
This module holds that wording once, and the reads behind it. The rules themselves live
in the SQL views.
"""
import datetime
import uuid
from collections.abc import Iterable
from dataclasses import dataclass

import psycopg

EXCEPTION_VIEW = "drugref.ruled_interaction_exception"

ALERT_STILL_FIRES = "the prescribing alert still fires"
CLASS_YES = "a reviewer's class answer, which itself raises no prescribing alert"
CLASS_NO = "a reviewer's class answer, which itself removes no prescribing alert"
# A "no" on two drugs that no alert contradicts. Never "safe": drugref holding no
# alert for a pair is an absent rule, and one reviewer's "no" does not change that.
NO_ALERT = "one reviewer's reading, not a safety finding"


def alert_note(object_kind: str, verdict: str | None, alert_fires: bool = False) -> str:
    """The words to print beside a ruled interaction, or "" when the page and the
    alerts already agree. Pure."""
    if object_kind == "class":
        return {"holds": CLASS_YES, "does_not_hold": CLASS_NO}.get(verdict, "")
    if verdict == "does_not_hold" and alert_fires:
        return ALERT_STILL_FIRES
    return ""


def alert_notes(conn: psycopg.Connection, moieties: Iterable[uuid.UUID],
                ) -> dict[tuple[uuid.UUID, uuid.UUID], str]:
    """(drug, what it was ruled to interact with) -> note, for each of `moieties`.

    member_ruling_oriented lists a drug pair from both sides, so either drug finds it.
    A class answer carries its note even when an upstream rule states the same: the
    rule existing does not mean it alerts for a given member (ddi_candidate_pair only
    reaches members filed on the rule's own axis), and the note is true either way.
    """
    rows = conn.execute(
        f"SELECT o.moiety_uuid, o.object_uuid, o.object_kind, o.verdict, "
        f"       COALESCE(e.alert_fires, false) "
        f"FROM drugref.member_ruling_oriented o "
        f"LEFT JOIN {EXCEPTION_VIEW} e "
        f"  ON o.object_kind = 'moiety' "
        f" AND e.moiety_lo = least(o.moiety_uuid, o.object_uuid) "
        f" AND e.moiety_hi = greatest(o.moiety_uuid, o.object_uuid) "
        f"WHERE o.relationship = 'interacts_with' AND o.moiety_uuid = ANY(%s)",
        (list(moieties),)).fetchall()
    return {(m, obj): alert_note(kind, verdict, fires)
            for m, obj, kind, verdict, fires in rows}


@dataclass(frozen=True)
class RuledPartner:
    """One live yes / no a reviewer gave about a drug and another named drug."""
    partner_moiety: uuid.UUID
    partner_name: str
    verdict: str              # 'holds' | 'does_not_hold'
    alert_fires: bool
    reviewed_by: str
    reviewed_against: str
    reviewed_at: datetime.datetime


def ruled_partners(conn: psycopg.Connection,
                   moiety: uuid.UUID) -> list[RuledPartner]:
    """Every live yes / no about `moiety` and one other drug, "yes" first, then by name.

    BOTH DIRECTIONS AT ONCE, unlike curated_read.effective_grades_for: these rulings
    are symmetric, so there is no other direction to forget. `cannot_establish` is left
    out, because it is neither a warning nor an exception.
    """
    return [RuledPartner(*row) for row in conn.execute(
        f"SELECT n.moiety_uuid, n.display_name, r.verdict, "
        f"       r.verdict = 'holds' OR COALESCE(e.alert_fires, false), "
        f"       r.reviewed_by, r.reviewed_against, r.reviewed_at "
        f"FROM drugref.curated_property_ruling r "
        f"JOIN drugref.substance_moiety n ON n.moiety_uuid = CASE "
        f"  WHEN r.subject_moiety_uuid = %(m)s THEN r.object_moiety_uuid "
        f"  ELSE r.subject_moiety_uuid END "
        f"LEFT JOIN {EXCEPTION_VIEW} e USING (curated_property_ruling_id) "
        f"WHERE r.superseded_by IS NULL AND r.verdict <> 'cannot_establish' "
        f"  AND r.relationship = 'interacts_with' "
        f"  AND ((r.subject_moiety_uuid = %(m)s AND r.object_moiety_uuid IS NOT NULL) "
        f"       OR r.object_moiety_uuid = %(m)s) "
        f"ORDER BY r.verdict = 'holds' DESC, n.display_name, n.moiety_uuid",
        {"m": moiety}).fetchall()]


def effect_on_alerts(object_kind: str, verdict: str, alert_fires: bool) -> str:
    """One sentence on what an interaction answer just recorded does to the prescribing
    alerts, for the command that wrote it; "" for `cannot_establish`, which does
    nothing. Pure."""
    if object_kind == "class":
        note = alert_note("class", verdict)
        return f"this is {note}" if note else ""
    if verdict == "holds":
        return ("this raises a prescribing alert for this pair, marked severity not "
                "graded")
    if verdict == "does_not_hold":
        return ("this removes no alert: " + ALERT_STILL_FIRES if alert_fires
                else "this removes no prescribing alert")
    return ""


def render_ruled_partner(p: RuledPartner) -> str:
    """One printed line. Never "safe": a "no" is one reviewer's reading. Where an alert
    disagrees with it the line says the alert still fires (this command lists curated
    grades only, so the alert itself may not be printed here). Pure."""
    if p.verdict == "holds":
        said = "INTERACTS, severity not graded"
    elif p.verdict == "does_not_hold":
        said = "ruled NOT to interact; " + (ALERT_STILL_FIRES if p.alert_fires
                                            else NO_ALERT)
    else:   # a verdict added later must not be printed as a "no" by default
        raise ValueError(f"no wording for a ruling of {p.verdict}")
    return (f"  {p.partner_moiety}  {p.partner_name}: {said} "
            f"({p.reviewed_by}, against {p.reviewed_against}, "
            f"{p.reviewed_at:%Y-%m-%d})")
