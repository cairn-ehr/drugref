"""The ONLY module that writes the open-question registry.

It mirrors classes.py's and interactions.py's single-writer role, and enforces the
split db/007 is built around:

  * `open_question` is DERIVED. register_from_gaps() re-derives it from the gap
    views at the end of every ingest, upserting on the deterministic question_uuid,
    and retires rows whose gap has closed. Nothing a curator owns lives on it.
  * `question_state` / `question_source_check` / `question_evidence` are CURATED.
    They are append-only, keyed off that same immortal UUID, and no rebuild loses
    them -- which is the whole reason state is not a column on open_question. The one
    row a rebuild ADDS is an `open` state on a question that came back (#413).

One write to the derived half happens outside register_from_gaps: retire_closed marks a
put-away question whose gap has closed, so that its return is noticed (#417).

"Retires" rather than "deletes" because the two halves meet at a cascade: a closed
gap with no curator work is deleted, one that has any is kept with `is_current`
false. See register_from_gaps.

The registry is auto-registering by design (a known gap IS a question; requiring a
promotion step means real gaps sit unregistered because nobody did the paperwork),
so the noise control is `withdrawn`, not a manual allow-list.
"""
import uuid
from typing import NamedTuple

import psycopg

from drugref import ids, overlay
from drugref.gap_sources_class_profile import CLASS_PROFILE_GAP_SOURCES
from drugref.gap_sources_interactions import INTERACTION_GAP_SOURCES
from drugref.gap_sources_lab_effect import LAB_EFFECT_GAP_SOURCES
from drugref.gap_sources_registry import REGISTRY_GAP_SOURCES

# Each gap_kind, the view that derives it, and how a row of that view becomes a
# question. Keeping the three together is what stops a view being added without a
# gap_key format -- and gap_key is an INPUT to question_uuid, so an ad-hoc format
# chosen at the call site would mint questions nothing can reconcile later.
#
# `key_sql` must produce the frozen SCHEME:value form; `text_sql` produces the
# literature-searchable statement, which names its subject rather than referring to
# it by UUID so the text is usable as a search expression on its own.
#
# The specs themselves live in four vocabulary modules (issue 177, rule 4; split at
# slice 5c, the third added with class profiles, the fourth with lab effects). Merged
# IN THIS ORDER, which is the order register_from_gaps walks; test_question_ids pins
# the merged list and that the modules share no kind (a dict merge would silently keep
# only the later of two equal keys).
_GAP_SOURCES = {**REGISTRY_GAP_SOURCES, **INTERACTION_GAP_SOURCES,
                **CLASS_PROFILE_GAP_SOURCES, **LAB_EFFECT_GAP_SOURCES}

# Every relation registry_drift reads (NOT register_from_gaps, whose DELETE also reads
# the curated tables), for its migration guard to probe: naming only some of them
# misdiagnoses a missing view as a missing column.
REGISTRY_RELATIONS = ("drugref.open_question",) + tuple(
    f"drugref.{spec['view']}" for spec in _GAP_SOURCES.values())


#: The states that mean a person is done with a question. `evidence_under_review` is
#: not one: it is work in progress. Being done is not being hidden: question_worklist
#: hides a `withdrawn` question but goes on listing an `answered` one while its gap is
#: open.
PUT_AWAY = ("answered", "withdrawn")


def _came_back(was_current: bool, old_rank: int | None, new_rank: int | None) -> bool:
    """Has a question whose gap is there now come back since it was last derived? Pure.

    Yes if its gap had closed: `is_current` is false, set when an ingest finished or,
    for a gap that closed BETWEEN two ingests, by retire_closed (#417). Yes too if it is
    more urgent than last time (rank 1 comes first), although no closure was recorded:
    a question withdrawn on `monitor` whose labels now read `contraindicated`.
    """
    return not was_current or (None not in (old_rank, new_rank) and new_rank < old_rank)


def _put_away(conn: psycopg.Connection) -> dict[str, list[tuple]]:
    """gap_kind -> (question_uuid, gap_key, state, is_current, priority_rank) of every
    question whose live state is one of PUT_AWAY."""
    found: dict[str, list[tuple]] = {}
    for kind, *row in conn.execute(
            "SELECT q.gap_kind, q.question_uuid, q.gap_key, s.state, q.is_current, "
            "q.priority_rank FROM drugref.open_question q "
            "JOIN drugref.question_state s USING (question_uuid) "
            "WHERE s.superseded_by IS NULL AND s.state = ANY(%s)", (list(PUT_AWAY),)):
        found.setdefault(kind, []).append(tuple(row))
    return found


def retire_closed(conn: psycopg.Connection,
                  question_uuid: uuid.UUID | None = None) -> int:
    """Mark every put-away question whose gap view no longer lists it as not current.
    Returns how many it marked. With `question_uuid`, looks at that question only.

    WHY (#417). register_from_gaps runs when an ingest FINISHES, so it never sees a gap
    that a ruling closed and that the same ingest's new data reopened: the question
    would still read `is_current`, _came_back would say no, and a withdrawn question
    would stay off the worklist. This records the closure while it can be seen. It has
    two callers, because a curator may put a question away before or after the ruling:

      * set_state, when it writes a PUT_AWAY state (the ruling came first);
      * provenance.open_run, when an ingest starts and before it changes any data
        (the state came first, and nothing runs when a ruling is saved).

    ONLY put-away questions: no other question's return depends on it, and they are the
    only reason a gap view is read here. The cost is one read of the gap view of each
    kind that holds a current put-away question: none until a command writes one.

    A question retired here is not current until an ingest finishes. If a curator
    reverses the ruling before then, its gap is open but the question stays off the
    worklist until that ingest reopens it. registry_drift reports it meanwhile.

    Not caught (#421), because the gap is open both when it is looked at and when the
    ingest finishes. Both need the question put away first:
      * a curator's own writes close AND reopen the gap before the next ingest starts;
      * a ruling is committed while an ingest runs, and that ingest's data reopens it.
    """
    only = None if question_uuid is None else uuid.UUID(str(question_uuid))
    retired = 0
    for gap_kind, rows in _put_away(conn).items():
        mine = [qu for qu, _key, _state, is_current, _rank in rows
                if is_current and only in (None, qu)]
        if not mine:
            continue
        # The same key expression register_from_gaps stores, so the two cannot disagree
        # on what a gap's key is. View and expression are this module's own constants.
        # IS NOT TRUE, not NOT: a view row whose key is NULL makes `= ANY` answer NULL
        # for every key that is absent, and NOT NULL would retire nothing, silently.
        spec = _GAP_SOURCES[gap_kind]
        retired += conn.execute(
            "UPDATE drugref.open_question q SET is_current = false "
            "WHERE q.question_uuid = ANY(%s) AND (q.gap_key = ANY(ARRAY("
            f"SELECT ({spec['key_sql']})::text FROM drugref.{spec['view']}))) "
            "IS NOT TRUE", (mine,)).rowcount
    return retired


def register_from_gaps(conn: psycopg.Connection, ingest_run_id: int) -> dict[str, int]:
    """Re-derive `open_question` from the gap views. Returns rows live per gap_kind.

    Call this at the END of an ingest, after every projection the gap views read has
    been rebuilt and before the commit. Called earlier it reads a half-demolished
    registry -- the orchestrators clear this source's edges, memberships and
    contraindications before re-inserting them -- and would close, then reopen, every
    question those tables feed.

    Idempotent by construction: question_uuid is a pure function of (gap_kind,
    gap_key), so re-running mints the same UUIDs and the upsert refreshes the text
    and `last_derived_ingest` rather than inserting duplicates. `first_derived_ingest`
    is never overwritten -- it is write-once provenance answering "when did drugref
    first notice this".

    A CLOSED GAP LEAVES, BUT NEVER TAKES CURATOR WORK WITH IT. The register tracks
    reality, so a question whose gap has closed is deleted -- one that only ever
    grows is the stale generated document these views exist to replace. But every
    curated table cascades from open_question, and those tables are APPEND-ONLY with
    a trigger that refuses DELETE. So an unconditional delete here does not quietly
    lose a curator's work: the cascade hits forbid_question_state_rewrite (or the
    evidence one), the trigger RAISES, and the whole ingest transaction aborts. The
    first design shipped that, and it was unreachable only while no question had
    ever been withdrawn or cited -- it would have failed on the first ingest after a
    curator touched a gap that later closed.

    So a question carrying any curated row is RETAINED with `is_current` false instead:
    invisible on the worklist, still citable by the external tool that already holds the
    UUID, and restored to current under that same UUID if the gap reopens. Only
    untouched questions are deleted, and those have nothing to cascade to. The guard now
    covers NINE tables, not three: db/029 (slice 5c.1) added curated_interaction and
    curated_condition to question_state's, question_source_check's and
    question_evidence's original three, because curating a pair is exactly what CLOSES
    its gap -- the very row that answers a question is what would otherwise make the
    next ingest try to delete it. db/032 (slice 5c.2) added curated_class_interaction,
    the class grain's own overlay, for exactly the same reason. db/045 adds reviewer
    annotations and citation-only evidence references; research history must also keep
    a closed question addressable. db/058 adds curated_property_ruling (class profiles).

    A QUESTION THAT COMES BACK IS OPEN AGAIN (#413, owner ruling): `answered` and
    `withdrawn` were said of the gap as it was, and question_worklist would go on hiding
    a withdrawn one. The old state stays in history, superseded. See _came_back, and
    retire_closed for a gap that closed and reopened since the last ingest (#417).
    """
    counts: dict[str, int] = {}
    put_away = _put_away(conn)      # read BEFORE the upserts overwrite what it compares
    for gap_kind, spec in _GAP_SOURCES.items():
        # The view computes the gap_key and the question text; Python mints the UUID.
        # Deliberately NOT minted in SQL: uuid5 in Postgres would mean a second
        # implementation of a derivation that is frozen forever and that external
        # tools hold references to, and two implementations of one frozen rule is
        # the "two lists in two places" footgun db/006 was written to remove. One
        # implementation, in ids.mint_question_uuid, is the whole point.
        # `rank_sql` is optional (db/073, #217): the order WITHIN this kind a curator
        # should meet its questions. A kind without one stores NULL.
        gaps = conn.execute(
            f"SELECT {spec['key_sql']}, {spec['text_sql']}, "
            f"{spec.get('rank_sql', 'NULL::integer')} FROM drugref.{spec['view']}"
        ).fetchall()

        live_keys = [gap_key for gap_key, _, _ in gaps]
        if gaps:
            # executemany, not a Python loop of execute(): gap_unclassified_moiety
            # returns one row per moiety carrying no has_PE membership, which on a
            # full registry is thousands. A per-row round trip there costs more than
            # the rest of the ingest.
            with conn.cursor() as cur:
                cur.executemany(
                    "INSERT INTO drugref.open_question "
                    "(question_uuid, gap_kind, gap_key, question_text, "
                    "priority_rank, first_derived_ingest, last_derived_ingest) "
                    "VALUES (%s, %s, %s, %s, %s, %s, %s) "
                    "ON CONFLICT (question_uuid) DO UPDATE "
                    "   SET question_text       = EXCLUDED.question_text, "
                    "       priority_rank       = EXCLUDED.priority_rank, "
                    "       last_derived_ingest = EXCLUDED.last_derived_ingest, "
                    # A reopened gap becomes current again under the same UUID.
                    "       is_current          = true",
                    [(ids.mint_question_uuid(gap_kind, gap_key), gap_kind, gap_key,
                      question_text, rank, ingest_run_id, ingest_run_id)
                     for gap_key, question_text, rank in gaps])

        ranks = {gap_key: rank for gap_key, _, rank in gaps}
        for qu, gap_key, state, was_current, old_rank in put_away.get(gap_kind, ()):
            if gap_key in ranks and _came_back(was_current, old_rank, ranks[gap_key]):
                set_state(conn, qu, "open", f"came back after it was {state}",
                          ingest_run_id)

        # Whatever this kind derived last time and does not derive now has closed.
        # Drop the ones nobody has touched; keep -- and mark stale -- the rest.
        conn.execute(
            "DELETE FROM drugref.open_question q "
            "WHERE q.gap_kind = %s AND NOT (q.gap_key = ANY(%s)) "
            "AND NOT EXISTS (SELECT 1 FROM drugref.question_state x "
            "                WHERE x.question_uuid = q.question_uuid) "
            "AND NOT EXISTS (SELECT 1 FROM drugref.question_source_check x "
            "                WHERE x.question_uuid = q.question_uuid) "
            "AND NOT EXISTS (SELECT 1 FROM drugref.question_evidence x "
            "                WHERE x.question_uuid = q.question_uuid) "
            # db/045. A working note or reference is not a ruling, but it is still
            # authored history that must keep its immortal question addressable when
            # a later ingest closes the derived gap.
            "AND NOT EXISTS (SELECT 1 FROM drugref.reviewer_annotation x "
            "                WHERE x.question_uuid = q.question_uuid) "
            "AND NOT EXISTS (SELECT 1 FROM drugref.reviewer_evidence_reference x "
            "                WHERE x.question_uuid = q.question_uuid) "
            # db/029. Curating a pair is exactly what CLOSES its gap, so without these
            # two the very first curated row would make the next ingest delete its
            # question, cascade into an append-only table, RAISE, and abort the whole
            # transaction. The guard -- not the cascade -- is what keeps curator work.
            "AND NOT EXISTS (SELECT 1 FROM drugref.curated_interaction x "
            "                WHERE x.question_uuid = q.question_uuid) "
            "AND NOT EXISTS (SELECT 1 FROM drugref.curated_condition x "
            "                WHERE x.question_uuid = q.question_uuid) "
            # db/032 (slice 5c.2), the class grain. Added with the same hazard shape
            # as the two above -- ON DELETE CASCADE plus an append-only trigger that
            # refuses DELETE -- and so needs the same guard. WHENEVER A TABLE GAINS A
            # question_uuid FK, IT BELONGS IN THIS LIST: the cascade is what makes the
            # omission an aborted ingest rather than a silent data loss, which means
            # it is discovered by every source's ingest failing at once, long after
            # the curated row that caused it was written.
            "AND NOT EXISTS (SELECT 1 FROM drugref.curated_class_interaction x "
            "                WHERE x.question_uuid = q.question_uuid) "
            # db/058, class-profile rulings: same cascade-into-append-only hazard.
            "AND NOT EXISTS (SELECT 1 FROM drugref.curated_property_ruling x "
            "                WHERE x.question_uuid = q.question_uuid) "
            # db/090, lab-effect rulings (#294): the same hazard, and missed once --
            # tests/test_question_delete_guard.py now derives this list's
            # completeness from the catalog.
            "AND NOT EXISTS (SELECT 1 FROM drugref.curated_lab_effect x "
            "                WHERE x.question_uuid = q.question_uuid)",
            (gap_kind, live_keys))
        conn.execute(
            "UPDATE drugref.open_question SET is_current = false "
            "WHERE gap_kind = %s AND NOT (gap_key = ANY(%s)) AND is_current",
            (gap_kind, live_keys))
        counts[gap_kind] = len(live_keys)

    return counts


class RegistryDrift(NamedTuple):
    """One gap_kind whose stored questions disagree with what its gap view derives now.

    `stale`: questions still current on the worklist whose gap has since closed (the
    #104 case: `drugref curate` answered them, and only an ingest re-derives).
    `unregistered`: gaps the view derives now that have no current question, either
    never registered or retired before the gap reopened.
    """
    gap_kind: str
    stale: int
    unregistered: int


def registry_drift(conn: psycopg.Connection) -> list[RegistryDrift]:
    """READ-ONLY (issue 104): compare `open_question` with a fresh derive, per kind.

    Returns only the kinds that disagree, ordered by kind, so an empty list means the
    worklist is in step. It compares KEY SETS, not counts: a closed gap and a new one
    in the same kind would cancel out in a count and read as in step.

    It reuses `_GAP_SOURCES`' `key_sql`, the same expression register_from_gaps
    stores, so the two cannot disagree on what a gap's key is. The cost is one read
    of every gap view's key column; register_from_gaps also reads text and rank.
    """
    # Kind names are passed as parameters; the view names and key expressions are
    # this module's own constants, never caller input.
    derived = " UNION ALL ".join(
        f"SELECT %s::text AS gap_kind, ({spec['key_sql']})::text AS gap_key "
        f"FROM drugref.{spec['view']}" for spec in _GAP_SOURCES.values())
    rows = conn.execute(
        f"WITH derived AS ({derived}), "
        "stored AS (SELECT gap_kind, gap_key FROM drugref.open_question "
        "           WHERE is_current) "
        "SELECT coalesce(s.gap_kind, d.gap_kind), "
        "       count(*) FILTER (WHERE d.gap_key IS NULL), "
        "       count(*) FILTER (WHERE s.gap_key IS NULL) "
        "FROM stored s FULL JOIN derived d "
        "  ON s.gap_kind = d.gap_kind AND s.gap_key = d.gap_key "
        "WHERE s.gap_key IS NULL OR d.gap_key IS NULL "
        "GROUP BY 1 ORDER BY 1",
        list(_GAP_SOURCES)).fetchall()
    return [RegistryDrift(kind, stale, unregistered)
            for kind, stale, unregistered in rows]


def current_state(conn: psycopg.Connection, question_uuid: uuid.UUID) -> str:
    """The question's live state, defaulting to 'open' when no row has been written.

    Absence meaning `open` is what makes auto-registration affordable: thousands of
    questions can be registered without a single state row, and only a deliberate
    curator action ever writes one.
    """
    row = conn.execute(
        "SELECT state FROM drugref.question_state "
        "WHERE question_uuid = %s AND superseded_by IS NULL",
        (question_uuid,)).fetchone()
    return row[0] if row else "open"


def set_state(conn: psycopg.Connection, question_uuid: uuid.UUID, state: str,
              rationale: str, ingest_run_id: int, source: str = "DRUGREF") -> int:
    """Move a question to `state`, superseding whatever it said before.

    Insert-then-point, in that order, via overlay.supersede -- see overlay.py for why
    the order is forced and why single-live is a DEFERRED trigger rather than a unique
    index. db/007 met that problem here first; db/020 generalised the answer.

    Putting a question away (PUT_AWAY) whose gap has already closed also marks it not
    current now, not at the next ingest: see retire_closed (#417). An `answered` one
    thereby leaves the worklist (a `withdrawn` one is off it either way). That reads
    the question's gap view once.
    """
    new_id = conn.execute(
        "INSERT INTO drugref.question_state "
        "(question_uuid, state, rationale, source, ingest_run) "
        "VALUES (%s, %s, %s, %s, %s) RETURNING question_state_id",
        (question_uuid, state, rationale, source, ingest_run_id)).fetchone()[0]
    overlay.supersede(conn, "question_state", "question_state_id", new_id,
                      ("question_uuid",), (question_uuid,))
    if state in PUT_AWAY:
        retire_closed(conn, question_uuid)
    return new_id


def record_source_check(
        conn: psycopg.Connection, question_uuid: uuid.UUID, source: str,
        source_version: str, outcome: str, note: str | None = None) -> bool:
    """Record that `source` was consulted at `source_version`, with `outcome`.

    Never an overwrite: a re-check against a NEWER version is a new row, which is
    what makes "has this been looked at since the January labels?" answerable. A
    re-check at the same version is a no-op rather than an error, so a re-run of a
    sweep is harmless.

    Recording `not_covered` does NOT close the question -- it is a watermark. Only
    `withdrawn` takes a question off the worklist, until its gap comes back (#413).
    """
    cur = conn.execute(
        "INSERT INTO drugref.question_source_check "
        "(question_uuid, source, source_version, outcome, note) "
        "VALUES (%s, %s, %s, %s, %s) ON CONFLICT DO NOTHING",
        (question_uuid, source, source_version, outcome, note))
    return cur.rowcount == 1


def add_evidence(conn: psycopg.Connection, question_uuid: uuid.UUID,
                 reference_scheme: str, reference_value: str, verdict: str,
                 ingest_run_id: int, confidence: str | None = None,
                 source: str = "DRUGREF") -> int:
    """Attach a finding to a question. Append-only; supersede rather than edit.

    Whether the reference actually supports the verdict is a judgement this schema
    RECORDS and does not make.
    """
    return conn.execute(
        "INSERT INTO drugref.question_evidence "
        "(question_uuid, reference_scheme, reference_value, verdict, confidence, "
        " source, ingest_run) VALUES (%s, %s, %s, %s, %s, %s, %s) "
        "RETURNING question_evidence_id",
        (question_uuid, reference_scheme, reference_value, verdict, confidence,
         source, ingest_run_id)).fetchone()[0]


def cites_own_question(
        conn: psycopg.Connection, question_uuid: uuid.UUID | None,
        candidates: list[tuple[str, dict[str, object]]]) -> bool:
    """True when `question_uuid` is None or is one of the `candidates` questions.

    `candidates` lists the questions a curated row could legitimately answer, as
    (gap_kind, the gap view's key columns for this row). The expected gap_key is
    computed by that kind's OWN frozen `key_sql`, run over a one-row stand-in for the
    view, so the key format is never spelled a second time in Python; the uuid is then
    minted the same way register_from_gaps mints it.

    The non-raising half of require_question_for, shared with the #210 census
    (citation_audit), which asks the same question of rows already written.
    """
    if question_uuid is None:
        return True
    # Compare by value: a str uuid from a Python caller is the same question.
    question_uuid = uuid.UUID(str(question_uuid))
    for gap_kind, columns in candidates:
        # Column names come from the calling writer, never from user input. Every value
        # is passed as text: a uuid concatenates in SQL exactly as str(uuid) prints it.
        stand_in = ", ".join(f"%s::text AS {name}" for name in columns)
        key = conn.execute(
            f"SELECT {_GAP_SOURCES[gap_kind]['key_sql']} FROM (SELECT {stand_in}) AS v",
            [str(v) for v in columns.values()]).fetchone()[0]
        if ids.mint_question_uuid(gap_kind, key) == question_uuid:
            return True
    return False


def require_question_for(
        conn: psycopg.Connection, question_uuid: uuid.UUID | None,
        candidates: list[tuple[str, dict[str, object]]]) -> None:
    """Refuse a curated row that cites a question about something else (#207).

    See cites_own_question for what `candidates` is. None (no question cited) passes.

    Why refuse: the retention guard above keeps any cited question alive as long as the
    citing row exists, so a wrong uuid would pin an unrelated question forever.
    """
    if question_uuid is not None and not candidates:
        raise ValueError(f"question {question_uuid}: this row answers no worklist "
                         "question (the worklist asks about one drug, never a "
                         "class); cite none")
    if cites_own_question(conn, question_uuid, candidates):
        return
    kinds = " or ".join(dict.fromkeys(k for k, _ in candidates))
    raise ValueError(f"question {question_uuid} does not ask about this row: it can "
                     f"cite only the {kinds} question minted from its own key")
