-- db/101 -- an acknowledgement closes only the pairs its drug LEFT (#292 item 1).
--
-- WHY. db/087's `acknowledge_departure` closed every open departed pair of the
-- ruling's key that NAMED the given drug, on either side. It never asked whether
-- that drug is one of the departure's leavers (`departure_leavers`). The reviewer
-- GUI offers only leavers, but the CLI and the HTTP API take any drug. At the
-- moiety grain the ruling's own subject is in every pair, so acknowledging it
-- closed the whole departure although it never left, and the CHANGED SINCE REVIEW
-- notice was gone for every partner that did.
--
-- Owner's ruling (2026-12-17): restrict to leavers, in SQL, so the CLI and the GUI
-- stay in step. Each drug that left needs its own acknowledgement and rationale.
--
-- WHAT CHANGES. One filter on the pairs read: `drug` must be in
-- `departure_leavers` of that one pair. A drug that is in a departed pair but did
-- not leave gets LG002 (NothingDeparted), as a drug in no departed pair does.
-- Nothing else in the function differs from db/087: the lock, its bounded wait,
-- LG001, LG003, LG004 and the derived release are copied unchanged.
-- `graded_pairs.pairs_to_acknowledge` (the CLI's preview) applies the same filter
-- through the same function.
--
-- "Who left" itself is unchanged (db/087 section 2): at the class grain the side
-- no longer in `class_rule_member`; at the moiety grain the partner; the partner
-- too when neither side is gone (cause unknown), so every departed pair still has
-- a drug that can acknowledge it.

CREATE OR REPLACE FUNCTION drugref.acknowledge_departure(
    ack_grain text, ack_ruling_id bigint, drug uuid, ack_rationale text,
    ack_reviewed_by text, ack_reviewed_against text, lock_wait text DEFAULT NULL)
RETURNS TABLE (acked_subject uuid, acked_partner uuid, acked_against text) AS $$
DECLARE
    previous_timeout text := current_setting('lock_timeout');
    wait text := coalesce(lock_wait, '30s');
    key_subject uuid;
    key_object uuid;
    key_relationship text;
    against text := ack_reviewed_against;
    holders text;
BEGIN
    BEGIN
        PERFORM set_config('lock_timeout', wait, true);
        PERFORM drugref.lock_graded_pair_ledger();
    EXCEPTION WHEN lock_not_available THEN
        SELECT string_agg(format('backend %s (%s, %s)', l.pid, a.usename,
                   coalesce(a.state, 'state hidden: needs pg_read_all_stats')),
                   ', ' ORDER BY l.pid)
        INTO   holders
        FROM   pg_locks l JOIN pg_stat_activity a USING (pid)
        WHERE  l.locktype = 'advisory' AND l.granted
        AND    l.database = (SELECT oid FROM pg_database
                             WHERE datname = current_database())
        -- a bigint advisory key shows in pg_locks as two 32-bit halves
        AND    ((l.classid::bigint << 32) | l.objid::bigint)
               = hashtextextended('drugref.graded_pair_observation', 0);
        RAISE EXCEPTION USING ERRCODE = 'LG003', MESSAGE = format(
            'the graded-pair ledger lock is held by %s; waited %s, longer than any '
            'ingest commit takes, so a transaction was probably left open. End it '
            '(pg_terminate_backend(pid) as a last resort) and retry (db/086, #289)',
            coalesce(holders, 'a transaction that has since ended'), wait);
    END;
    PERFORM set_config('lock_timeout', previous_timeout, true);

    IF ack_grain = 'moiety_rule' THEN
        SELECT subject_moiety_uuid, object_class_uuid, relationship
        INTO   key_subject, key_object, key_relationship
        FROM   drugref.curated_interaction
        WHERE  curated_interaction_id = ack_ruling_id;
    ELSIF ack_grain = 'class_rule' THEN
        SELECT subject_class_uuid, object_class_uuid, relationship
        INTO   key_subject, key_object, key_relationship
        FROM   drugref.curated_class_interaction
        WHERE  curated_class_interaction_id = ack_ruling_id;
    END IF;
    IF key_subject IS NULL THEN
        RAISE EXCEPTION USING ERRCODE = 'LG001',
            MESSAGE = format('no %s with id %s', ack_grain, ack_ruling_id);
    END IF;

    IF against IS NULL THEN
        against := drugref.departure_reviewed_against(ack_grain, ack_ruling_id);
        IF against IS NULL THEN
            RAISE EXCEPTION USING ERRCODE = 'LG004', MESSAGE = format(
                'no finished ingest run to record %s %s''s acknowledgement against',
                ack_grain, ack_ruling_id);
        END IF;
    END IF;

    RETURN QUERY
    WITH named AS (
        SELECT d.rule_grain, d.ruling_id, d.subject_key, d.object_class_uuid,
               d.relationship,
               unnest(d.subject_moieties) AS s, unnest(d.partner_moieties) AS p
        FROM   drugref.departed_graded_pairs(drug, NULL) d
        UNION
        SELECT d.rule_grain, d.ruling_id, d.subject_key, d.object_class_uuid,
               d.relationship,
               unnest(d.subject_moieties), unnest(d.partner_moieties)
        FROM   drugref.departed_graded_pairs(NULL, drug) d),
    -- #292: only the pairs `drug` LEFT. departed_graded_pairs returns the LIVE
    -- ruling's id, which is the one departure_leavers reads class_rule_member by.
    departed AS (
        SELECT n.* FROM named n
        WHERE  drug IN (SELECT drugref.departure_leavers(
                            n.rule_grain, n.ruling_id, ARRAY[n.s], ARRAY[n.p]))),
    written AS (
        INSERT INTO drugref.graded_pair_departure_ack
               (observation_id, rationale, reviewed_by, reviewed_against)
        SELECT o.observation_id, ack_rationale, ack_reviewed_by, against
        FROM   drugref.graded_pair_observation o
        JOIN   departed dp
               ON  dp.rule_grain = o.rule_grain AND dp.subject_key = o.subject_key
               AND dp.object_class_uuid = o.object_class_uuid
               AND dp.relationship = o.relationship
               AND dp.s = o.subject_moiety AND dp.p = o.partner_moiety
        WHERE  o.rule_grain = ack_grain AND o.subject_key = key_subject
        AND    o.object_class_uuid = key_object AND o.relationship = key_relationship
        AND    NOT EXISTS (SELECT 1 FROM drugref.graded_pair_departure_ack a
                           WHERE a.observation_id = o.observation_id)
        RETURNING observation_id)
    SELECT DISTINCT o.subject_moiety, o.partner_moiety, against
    FROM   written w JOIN drugref.graded_pair_observation o USING (observation_id);
    IF NOT FOUND THEN
        RAISE EXCEPTION USING ERRCODE = 'LG002', MESSAGE = format(
            '%s left no open departed pair of %s %s; acknowledge a drug that left '
            '(drugref.departure_leavers)', drug, ack_grain, ack_ruling_id);
    END IF;
END;
$$ LANGUAGE plpgsql VOLATILE;

COMMENT ON FUNCTION drugref.acknowledge_departure(text, bigint, uuid, text, text,
                                                  text, text) IS
    'Closes every open departed episode of a ruling key that one drug LEFT '
    '(departure_leavers; db/101, #292), under db/086''s ledger lock with a bounded '
    'wait; NULL reviewed_against is derived. Raises LG001 unknown ruling, LG002 the '
    'drug left nothing, LG003 lock busy, LG004 no release (db/087, #283; called by '
    'graded_pairs.acknowledge and the reviewer service). Does not commit.';
