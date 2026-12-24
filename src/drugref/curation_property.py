"""Writer for the class-profile ruling overlay (db/058).

A ruling answers one question a class profile cannot answer from the sources alone:
does this property (relationship + object) HOLD for this class or moiety, NOT HOLD,
or is beyond what the sources can establish. See db/058 and the class-profiles design
spec section 5.

Same append-then-point sequence as curation.py (INSERT the new row, then point whatever
was live at it, via overlay.supersede), plus two rules curation.py does not need:
  * Writing the SAME verdict again is a no-op, so a re-run of a curation file does not
    pile up identical superseded rows that every signed release would have to carry.
    "The same" means every field the writer supplies, not only the verdict.
  * A ruling on a drug and a class is refused if the labels no longer read what the
    curator reviewed (#412).

DRUG PAIRS ARE STORED IN ONE ORIENTATION. An interaction is symmetric, so (X, Y) and
(Y, X) are the same fact; the writer stores the lower uuid as the subject (db/063 CHECKs
it), so a correction recorded "from the other side" supersedes the earlier ruling
instead of standing beside it.

NO VOCABULARY IS RESTATED IN PYTHON: relationship, verdict and the class subject's
restrictions live in db/058's CHECKs, so a bad value raises from the database. An
unknown object kind is a KeyError from _OBJECT_COLUMN below.
NOTHING HERE COMMITS; the caller owns the transaction.
"""
import uuid

import psycopg

from drugref import overlay, questions

# Which FK column an object of each kind lives in. The column names are the schema's,
# not a vocabulary: an unknown kind is a KeyError, which is the right loudness.
_OBJECT_COLUMN = {"condition": "object_condition_uuid", "moiety": "object_moiety_uuid",
                  "class": "object_class_uuid"}

_KEY = ("subject_kind", "subject_uuid", "relationship", "object_kind", "object_uuid")


def answerable_questions(moiety, relationship, object_kind, object_uuid):
    """The gap-19 (and, for drug -> class, label-statement) questions a ruling may cite.

    A class-subject ruling has none (gap 19 asks about a MEMBER, never a class). A drug
    pair is one fact asked of either drug, so both orientations count.
    """
    if moiety is None:
        return []
    sides = [(moiety, object_uuid)]
    if object_kind == "moiety":
        sides.append((object_uuid, moiety))
    found = [("unconfirmed_class_property",
              {"moiety_uuid": m, "relationship": relationship,
               "object_kind": object_kind, "object_uuid": o}) for m, o in sides]
    if relationship == "interacts_with" and object_kind == "class":
        # The SPL label worklist asks exactly this (drug, class) question.
        found.append(("unconfirmed_label_class_statement",
                      {"moiety_uuid": moiety, "class_uuid": object_uuid}))
    return found


def label_level(conn, moiety, class_uuid) -> str | None:
    """What the labels of `moiety` read now about `class_uuid` (its strongest level),
    or None when no label names the class."""
    found = conn.execute(
        "SELECT strongest_level FROM drugref.spl_class_statement "
        "WHERE subject_moiety = %s AND class_uuid = %s",
        (moiety, class_uuid)).fetchone()
    return found[0] if found else None


def reopened_by(conn: psycopg.Connection,
                ruling_id: int) -> tuple[str | None, str] | None:
    """(label level when ruled, label level now) if the labels read stronger than when
    this live ruling was made, so its question is on the worklist again; else None."""
    return conn.execute(
        "SELECT g.label_level_at_ruling, g.strongest_level "
        "FROM drugref.curated_property_ruling r "
        "JOIN drugref.gap_unconfirmed_label_class_statement g "
        "  ON g.moiety_uuid = r.subject_moiety_uuid "
        " AND g.class_uuid = r.object_class_uuid "
        "WHERE r.curated_property_ruling_id = %s AND r.superseded_by IS NULL",
        (ruling_id,)).fetchone()


def record_property_ruling(
        conn: psycopg.Connection, *,
        subject_class_uuid: uuid.UUID | None = None,
        subject_moiety_uuid: uuid.UUID | None = None,
        relationship: str, object_kind: str, object_uuid: uuid.UUID,
        verdict: str, reviewed_by: str, reviewed_against: str,
        question_uuid: uuid.UUID | None = None,
        reviewed_level: str | None = None) -> tuple[int, bool]:
    """Record (or revise) one ruling; returns (live row id, whether a row was written).

    Idempotent by comparison: if the live row for the key already carries the same
    verdict, question_uuid, reviewed_by, reviewed_against and reviewed_level, (its id,
    False) is returned and nothing is written. Any difference is new provenance worth
    signing, so the new row is INSERTed, supersedes the old one, and (new id, True) is
    returned.

    `reviewed_level` is what the labels said about this (drug, class) pair WHEN THE
    CURATOR LOOKED, None for "no label names the class". It must be what they read now,
    else ValueError and nothing is written (#412): an ingest may have landed since, and
    a "no" to `monitor` must not be saved as a "no" to `contraindicated`. The row
    records it, so the label worklist can ask again once the labels read stronger
    (db/107, #222). Repeating the live ruling writes nothing, so it is not checked: a
    re-run of an old curation file is a no-op, and closes no question that came back.

    A given question_uuid must be a gap-19 question, or for a drug -> class interaction
    the label-statement question, minted from this ruling's own key (either side of a
    drug pair), else ValueError (#207); a class subject can cite none.
    """
    if (subject_class_uuid is None) == (subject_moiety_uuid is None):
        raise ValueError("give exactly one of subject_class_uuid / subject_moiety_uuid")
    if (subject_moiety_uuid is not None and object_kind == "moiety"
            and object_uuid < subject_moiety_uuid):
        subject_moiety_uuid, object_uuid = object_uuid, subject_moiety_uuid
    subject_kind, subject = (("class", subject_class_uuid) if subject_class_uuid
                             else ("moiety", subject_moiety_uuid))
    key = (subject_kind, subject, relationship, object_kind, object_uuid)
    questions.require_question_for(conn, question_uuid, answerable_questions(
        subject_moiety_uuid, relationship, object_kind, object_uuid))
    # The database hands back a UUID: a `str` id would never equal it below, and
    # every re-run would write a new row (#302).
    if question_uuid is not None:
        question_uuid = uuid.UUID(str(question_uuid))

    live = conn.execute(
        "SELECT curated_property_ruling_id, verdict, question_uuid, reviewed_by, "
        "reviewed_against, label_level_at_ruling "
        "FROM drugref.curated_property_ruling "
        "WHERE subject_kind = %s AND subject_uuid = %s AND relationship = %s "
        "AND object_kind = %s AND object_uuid = %s AND superseded_by IS NULL",
        key).fetchone()
    if live is not None and live[1:] == (verdict, question_uuid, reviewed_by,
                                         reviewed_against, reviewed_level):
        return live[0], False

    if subject_moiety_uuid and object_kind == "class":
        now = label_level(conn, subject_moiety_uuid, object_uuid)
        if now != reviewed_level:
            if now is None:
                # A mistyped UUID has no label either: name it, not the labels.
                for kind, table, column, value in (
                        ("drug", "substance_moiety", "moiety_uuid", subject),
                        ("class", "substance_class", "class_uuid", object_uuid)):
                    if not conn.execute(
                            f"SELECT 1 FROM drugref.{table} WHERE {column} = %s",
                            (value,)).fetchone():
                        raise ValueError(f"no {kind} {value}: nothing was recorded")
            reading = (f"the labels read {now}" if now
                       else "no label loaded here names this class")
            raise ValueError(
                f"{reading} for this pair now, not {reviewed_level or 'none'} as "
                "reviewed: nothing was recorded. Look at the question again")
    elif reviewed_level is not None:
        raise ValueError("only a drug and a class have a label level to review")
    new_id = conn.execute(
        f"INSERT INTO drugref.curated_property_ruling "
        f"(subject_class_uuid, subject_moiety_uuid, relationship, "
        f" {_OBJECT_COLUMN[object_kind]}, verdict, question_uuid, source, "
        f" reviewed_by, reviewed_against, label_level_at_ruling) "
        f"VALUES (%s, %s, %s, %s, %s, %s, 'DRUGREF', %s, %s, %s) "
        f"RETURNING curated_property_ruling_id",
        (subject_class_uuid, subject_moiety_uuid, relationship, object_uuid, verdict,
         question_uuid, reviewed_by, reviewed_against, reviewed_level)).fetchone()[0]
    overlay.supersede(conn, "curated_property_ruling", "curated_property_ruling_id",
                      new_id, _KEY, key)
    return new_id, True
