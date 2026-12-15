-- db/100 -- the single-live check waits for the other writer's COMMIT (#376).
--
-- THE DEFECT. `forbid_multiple_live_assertions` counts a key's live rows at COMMIT.
-- Under READ COMMITTED that count cannot see a row another transaction has inserted
-- but not yet committed, so two writers committing at the same moment on one NEW key
-- both passed, and the key kept two live rows: two rulings in force at once.
--
-- THE FIX. A transaction-scoped advisory lock taken BEFORE the count. The second COMMIT
-- waits until the first has committed, then counts in a fresh snapshot that holds the
-- first one's row, and refuses.
--
-- ONE LOCK PER TABLE, NOT PER KEY. A bulk load writes thousands of keys in one
-- transaction: a lock each could exhaust the server's shared lock table, and two such
-- loads visiting the same keys in different orders would deadlock. The cost is that
-- commits writing the same curated table take turns, from the first check at COMMIT to
-- the end of that COMMIT.
--
-- READ COMMITTED ONLY, as db/086: at REPEATABLE READ and above the snapshot predates
-- the wait and the race returns with no error, so the check refuses to run there. That
-- refusal has a code of its own (25000, invalid_transaction_state), because a caller
-- such as the reviewer service reads this function's plain P0001 as "a rival's row won".
--
-- Idempotent: the function is replaced, and the trigger and index steps are guarded.

-- db/023's body, restated (applied, hence immutable) with the isolation check and the
-- lock added in front of the count.
CREATE OR REPLACE FUNCTION drugref.forbid_multiple_live_assertions() RETURNS trigger AS $$
DECLARE
    new_j jsonb  := to_jsonb(NEW);
    key_j jsonb  := '{}'::jsonb;
    preds text[] := '{}';
    col   text;
    live  int;
    i     int;
BEGIN
    FOR i IN 0 .. TG_NARGS - 1 LOOP
        col := TG_ARGV[i];
        -- SQL NULL (column absent) or JSON null (column present and NULL). Either way
        -- `t.col = NULL` is never true, so the count would come back 0 and the check
        -- would pass without having checked anything.
        IF (new_j -> col) IS NULL OR jsonb_typeof(new_j -> col) = 'null' THEN
            RAISE EXCEPTION
                'drugref.%: natural-key column % is NULL, but the single-live check '
                'compares it with = and no NULL satisfies that. Make the column NOT '
                'NULL, or this table cannot use this trigger.', TG_TABLE_NAME, col;
        END IF;
        key_j := key_j || jsonb_build_object(col, new_j -> col);
        preds := preds || format('t.%I = %L', col, new_j ->> col);
    END LOOP;

    IF current_setting('transaction_isolation') <> 'read committed' THEN
        RAISE EXCEPTION
            'drugref.%: must be written under READ COMMITTED, not %; a snapshot taken '
            'before the single-live lock wait cannot see a rival live row (db/100, #376)',
            TG_TABLE_NAME, current_setting('transaction_isolation')
            USING ERRCODE = 'invalid_transaction_state';
    END IF;
    -- A statement of its own, so the count below takes its snapshot AFTER the wait.
    PERFORM pg_advisory_xact_lock(
        hashtextextended('drugref.single_live.' || TG_TABLE_NAME, 0));

    EXECUTE format(
        'SELECT count(*) FROM drugref.%I t WHERE t.superseded_by IS NULL AND %s',
        TG_TABLE_NAME, array_to_string(preds, ' AND ')) INTO live;

    IF live > 1 THEN
        RAISE EXCEPTION
            'drugref.%: % live rows for natural key %; at most one row per key may '
            'have superseded_by IS NULL', TG_TABLE_NAME, live, key_j;
    END IF;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

COMMENT ON FUNCTION drugref.forbid_multiple_live_assertions() IS
    'At most one LIVE row per natural key, checked at COMMIT. Deferred rather than a '
    'partial unique index because a correction to these tables preserves the natural '
    'key, so both rows are briefly live and an immediate check would reject the only '
    'sequence that can express a correction. The natural key is the trigger''s '
    'arguments, compared by EQUALITY so the <table>_live_key partial indexes serve it '
    '(since db/023; db/020''s jsonb-containment version took 5.8 s for 2,000 rows). '
    'Since db/100 it takes one advisory lock per table before counting, so overlapping '
    'commits take turns and the later one sees the earlier one''s row; it refuses '
    'outside READ COMMITTED, where that would not hold.';

-- question_state had db/007's one-table ancestor of this function, with the same race.
-- It moves onto the shared function, so there is one copy of the rule to get right.
DROP TRIGGER IF EXISTS question_state_single_live ON drugref.question_state;
CREATE CONSTRAINT TRIGGER question_state_single_live
    AFTER INSERT OR UPDATE ON drugref.question_state
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION drugref.forbid_multiple_live_assertions('question_uuid');
DROP FUNCTION IF EXISTS drugref.forbid_multiple_live_states();
-- The name every other table's index has, which the index guard test derives.
ALTER INDEX IF EXISTS drugref.question_state_live RENAME TO question_state_live_key;

-- Refuse a database where the race already happened. The trigger looks at a key only
-- when it is written, so a pair left by the race would go on being served; from here on
-- no new one can form, which is why this runs once and is not a standing audit. The
-- tables and their keys are read from the triggers themselves, so none can be missed.
DO $$
DECLARE
    guarded record;
    doubled text;
BEGIN
    FOR guarded IN
        SELECT c.relname,
               (SELECT string_agg(quote_ident(col), ', ')
                FROM   unnest(string_to_array(encode(t.tgargs, 'escape'), '\000')) col
                WHERE  col <> '') AS key_columns
        FROM   pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid
        WHERE  t.tgfoid = 'drugref.forbid_multiple_live_assertions'::regproc
        ORDER BY c.relname
    LOOP
        EXECUTE format(
            'SELECT string_agg(k, ''; '') FROM (SELECT ROW(%1$s)::text AS k '
            'FROM drugref.%2$I WHERE superseded_by IS NULL '
            'GROUP BY %1$s HAVING count(*) > 1) d',
            guarded.key_columns, guarded.relname) INTO doubled;
        IF doubled IS NOT NULL THEN
            RAISE EXCEPTION
                'drugref.%: more than one live row for (%) = %. Point superseded_by of '
                'each older row at the newest, then migrate again. A row can only be '
                'superseded by a LATER one: if an older row is the one that should stand, '
                'first insert a new row restating it (db/100, #376)',
                guarded.relname, guarded.key_columns, doubled;
        END IF;
    END LOOP;
END;
$$;
