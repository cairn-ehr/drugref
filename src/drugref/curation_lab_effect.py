"""Writer for the lab-effect ruling overlay (db/090, #294).

A ruling says whether one lab effect -- (subject class or moiety, analyte, direction,
role, optional co-medication) -- HOLDS, does NOT hold, or cannot be established from
the sources. It confirms, refutes or corrects the machine-read label statements, and
carries what no label gives (a usual onset, an assay method, a co-medication, a
special ruling no worklist asked for). Design spec
2026-11-27-drugref-lab-effects-design.md section 6.5.

The same append-then-point sequence as curation_property.py: INSERT the new row, then
point whatever was live on the key at it (overlay.supersede). Recording the SAME
ruling again is a no-op, so re-running a curation file does not pile up identical rows
every signed release would have to carry -- with one exception: an identical class
`does_not_hold` IS written again when the class's members changed since its snapshot
(issue 321; see record_lab_effect_ruling).

A CLASS ruling also snapshots which drugs it reached at that moment (snapshot_reach),
because class membership is rebuilt by every ingest and the decision audit (#258)
must be able to say who a ruling covered when it was made.

A ruling may also be WITHDRAWN: supersession alone cannot take a ruling back, so
`withdrawn` is the live row that says "no ruling stands here". For a class that is
db/095 (spec 2026-11-30-drugref-lab-effect-class-rulings-design.md section 5.4, which
still refused it for a drug); for a drug it is db/096 (owner ruling 2026-12-01,
decision 7 of docs-site/docs/decisions/lab-effects-keyed-to-analytes.md). No view
reads a withdrawn row: it states nothing, carves nothing out and answers no label
reading, so a drug's readings on that key go back on the worklist. It is how a ruling
filed under the wrong role or direction is taken back (#302).

NO VOCABULARY IS RESTATED IN PYTHON (bar the WITHDRAWN and DOES_NOT_HOLD names):
direction, role, verdict and the method/onset rules live in db/090's CHECKs (widened
by db/095 and db/096; db/097 adds "a withdrawal carries no onset or method"), so a
bad value raises from the database.
NOTHING HERE COMMITS; the caller owns the transaction.
"""
import uuid

import psycopg

from drugref import overlay, questions

_KEY = ("subject_kind", "subject_uuid", "analyte_code", "direction", "role",
        "co_medication_kind", "co_medication_uuid")
_NIL = uuid.UUID(int=0)
# The verdict that takes a ruling back (db/095, db/096); its one Python spelling
# (test_overlay_contract pins it).
WITHDRAWN = "withdrawn"
# The verdict whose class form covers only its snapshotted members (db/103, issue 321).
DOES_NOT_HOLD = "does_not_hold"
# The fields that, if any differs from the live row's, make a new row worth signing.
_COMPARED = ("verdict", "onset_min_days", "onset_max_days", "method", "question_uuid",
             "reviewed_by", "reviewed_against")


def answerable_questions(moiety, analyte_code):
    """The worklist questions a ruling may cite: the (moiety, analyte) label question.

    A class-subject ruling has none (the worklist asks about one drug's labels).
    """
    if moiety is None:
        return []
    return [("unconfirmed_label_lab_effect",
             {"moiety_uuid": moiety, "analyte_code": analyte_code})]


def _sorted_members_sql(class_expr: str) -> str:
    """SQL for a class's current members as a sorted uuid[] ('{}' if none).

    The one spelling of "the class's members", shared by the snapshot and by the
    writer's "did the members change" check, so the two arrays always compare equal
    when the membership is the same. class_expr is SQL (a column or a placeholder),
    never user input.
    """
    return ("COALESCE((SELECT array_agg(m.moiety_uuid ORDER BY m.moiety_uuid) "
            "FROM drugref.lab_effect_class_member m "
            f"WHERE m.class_uuid = {class_expr}), '{{}}')")


def snapshot_reach(conn: psycopg.Connection, curated_lab_effect_id: int) -> int:
    """Write the class ruling's current reach into curated_lab_effect_reach.

    One row: the sorted members of the ruling's subject class (empty array if it
    reached no one: record_lab_effect_ruling refuses such a `holds` / `does_not_hold`
    first, so in practice only a `withdrawn` ruling on an emptied class writes one).
    Returns the number of members written, also 0 when no row is written (a moiety
    ruling or an unknown id). Call it after the ruling is live. Does not commit.
    """
    members = conn.execute(
        "INSERT INTO drugref.curated_lab_effect_reach "
        "(curated_lab_effect_id, members, captured) "
        "SELECT r.curated_lab_effect_id, " +
        _sorted_members_sql("r.subject_class_uuid") + ", 'at_ruling' "
        "FROM drugref.curated_lab_effect r "
        "WHERE r.curated_lab_effect_id = %s AND r.subject_class_uuid IS NOT NULL "
        "RETURNING members", (curated_lab_effect_id,)).fetchone()
    return len(members[0]) if members else 0


def record_lab_effect_ruling(
        conn: psycopg.Connection, *,
        subject_class_uuid: uuid.UUID | None = None,
        subject_moiety_uuid: uuid.UUID | None = None,
        analyte_code: str, direction: str, role: str, verdict: str,
        reviewed_by: str, reviewed_against: str,
        co_medication_moiety_uuid: uuid.UUID | None = None,
        co_medication_class_uuid: uuid.UUID | None = None,
        onset_min_days: int | None = None, onset_max_days: int | None = None,
        method: str | None = None,
        question_uuid: uuid.UUID | None = None) -> tuple[int, bool]:
    """Record (or revise) one ruling; returns (live row id, whether a row was written).

    Idempotent by comparison: if the live row for the key already carries the same
    _COMPARED fields, (its id, False) is returned and nothing is written. Any
    difference is new provenance: the new row is INSERTed, supersedes the old one, and
    (new id, True) is returned.

    THE ONE EXCEPTION (issue 321): an identical CLASS `does_not_hold` is written again
    when the class's current members differ from the live row's reach snapshot (or it
    has none). db/103 lets a class "no" cover only the members in its snapshot, so a
    drug that joined later is covered only once the ruling is recorded again -- and
    that needs a new row, because the snapshot is insert-only and keyed by row id. A
    class `holds` is never rewritten for this: it reaches the live membership.

    NO "NO EFFECT" PREVIEW OR GUARD: this function writes a class "no" for whoever is a
    member now, without showing anyone which drugs it will make read "no effect"
    (design 2026-12-19-drugref-class-no-effect section 5.6). A command that ever calls
    it with a class `does_not_hold` must add that preview and guard itself.

    A given question_uuid must be the (moiety, analyte) worklist question for this
    ruling's own subject and analyte, else ValueError; a class subject can cite none.
    A class subject that reaches no drug is refused (ValueError) before anything is
    written -- except when the verdict is `withdrawn`: taking a ruling back is always
    allowed, even after the class lost its members.
    A `withdrawn` (class or drug) on a key no ruling is live on, or whose live row
    is itself a withdrawal by another reviewer or release, is refused (ValueError):
    there is nothing to take back.
    """
    if (subject_class_uuid is None) == (subject_moiety_uuid is None):
        raise ValueError("give exactly one of subject_class_uuid / subject_moiety_uuid")
    questions.require_question_for(
        conn, question_uuid, answerable_questions(subject_moiety_uuid, analyte_code))
    # The database hands back a UUID: a `str` id would never equal it below, and
    # every re-run would write a new row (#302).
    if question_uuid is not None:
        question_uuid = uuid.UUID(str(question_uuid))
    # A class no drug is a member of (or a MED-RT PK class, which the member rule
    # excludes) would be a ruling about nobody, accepted without a word.
    if subject_class_uuid is not None and verdict != WITHDRAWN and conn.execute(
            "SELECT NOT EXISTS (SELECT 1 FROM drugref.lab_effect_class_member "
            "WHERE class_uuid = %s)", (subject_class_uuid,)).fetchone()[0]:
        raise ValueError(f"class {subject_class_uuid} reaches no drug "
                         "(lab_effect_class_member): rule on its members instead")
    # The generated key columns, computed as db/090 computes them, to find the live row.
    # (Two co-medications are left for the CHECK to refuse on INSERT.)
    co_kind, co_uuid = (("moiety", co_medication_moiety_uuid)
                        if co_medication_moiety_uuid is not None else
                        ("class", co_medication_class_uuid)
                        if co_medication_class_uuid is not None else ("none", _NIL))
    key = ("class" if subject_class_uuid else "moiety",
           subject_class_uuid or subject_moiety_uuid,
           analyte_code, direction, role, co_kind, co_uuid)
    supplied = (verdict, onset_min_days, onset_max_days, method, question_uuid,
                reviewed_by, reviewed_against)

    live = conn.execute(
        "SELECT curated_lab_effect_id, " + ", ".join(_COMPARED) +
        " FROM drugref.curated_lab_effect WHERE superseded_by IS NULL AND " +
        " AND ".join(f"{c} = %s" for c in _KEY), key).fetchone()
    identical = live is not None and tuple(live[1:]) == supplied
    # Issue 321: an identical class "no" whose snapshot is stale must still be written.
    needs_new_snapshot = (identical and subject_class_uuid is not None
                          and verdict == DOES_NOT_HOLD
                          and not _reach_is_current(conn, live[0], subject_class_uuid))
    if identical and not needs_new_snapshot:
        return live[0], False
    # live[1] is the live row's verdict: a key already taken back has no ruling left.
    if verdict == WITHDRAWN and (live is None or live[1] == WITHDRAWN):
        raise ValueError(
            f"nothing to withdraw: no live ruling on {key[0]} {key[1]}, "
            f"{analyte_code} {direction} {role} (co-medication {co_kind})")

    new_id = conn.execute(
        "INSERT INTO drugref.curated_lab_effect "
        "(subject_class_uuid, subject_moiety_uuid, analyte_code, direction, role, "
        " co_medication_moiety_uuid, co_medication_class_uuid, verdict, "
        " onset_min_days, onset_max_days, method, question_uuid, source, "
        " reviewed_by, reviewed_against) "
        "VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, 'DRUGREF', %s, %s) "
        "RETURNING curated_lab_effect_id",
        (subject_class_uuid, subject_moiety_uuid, analyte_code, direction, role,
         co_medication_moiety_uuid, co_medication_class_uuid, *supplied)).fetchone()[0]
    overlay.supersede(conn, "curated_lab_effect", "curated_lab_effect_id",
                      new_id, _KEY, key)
    if subject_class_uuid is not None:
        snapshot_reach(conn, new_id)
    return new_id, True


def _reach_is_current(conn: psycopg.Connection, curated_lab_effect_id: int,
                      class_uuid: uuid.UUID) -> bool:
    """True when the ruling's reach snapshot equals the class's members now.

    False when it has no snapshot row at all: db/103 then covers nobody, and writing
    the ruling again (which snapshots) is the repair.
    """
    return conn.execute(
        "SELECT COALESCE((SELECT members FROM drugref.curated_lab_effect_reach "
        "WHERE curated_lab_effect_id = %s) = " + _sorted_members_sql("%s") + ", false)",
        (curated_lab_effect_id, class_uuid)).fetchone()[0]
