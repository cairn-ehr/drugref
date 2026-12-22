-- db/106 -- a run's "before" record goes when its findings are written (#408).
--
-- THE GAP. db/105 records, each time an ingest run opens, every (drug, analyte,
-- direction) that reads "no effect" (ingest_no_effect_before): about 3,300 rows a run
-- on a full registry. Only that run's own finish reads them, once, and db/105 made the
-- table insert-only, so a finished run's rows had no reader and could never go.
--
-- THE FIX. record_no_effect_findings() deletes the run's rows right after comparing
-- against them, in the same transaction.
--
-- WHY DELETE MAY BE ALLOWED HERE. A missing "before" row can only make a pair a finding
-- that a reviewer must look at; it can never hide one (db/105: no record means
-- everything is new). UPDATE stays refused: moving a row to another pair could hide
-- that pair. A run finishes once (db/056 refuses to clear a written finished_at), so no
-- later finish needs the deleted rows. What a reviewer is shown and has seen
-- (ingest_no_effect_finding, ingest_no_effect_seen) is the audit trail, and both stay
-- insert-only.
--
-- shortcut: a run that never finishes keeps its rows, because nothing here can tell a
-- crashed run from one still working; revisit if crashed runs pile up.
--
-- What changes for existing data: the rows of runs already finished are deleted.

-- First, wait for any run being stamped finished right now. Uncommitted, it is invisible
-- to the DELETE at the end of this file, and it would commit through db/105's function,
-- which deletes nothing: its rows would stay for good.
LOCK TABLE drugref.ingest_run IN SHARE MODE;

DROP TRIGGER IF EXISTS ingest_no_effect_before_insert_only
    ON drugref.ingest_no_effect_before;
DROP TRIGGER IF EXISTS ingest_no_effect_before_no_update
    ON drugref.ingest_no_effect_before;
CREATE TRIGGER ingest_no_effect_before_no_update
    BEFORE UPDATE ON drugref.ingest_no_effect_before
    FOR EACH ROW EXECUTE FUNCTION drugref.forbid_any_rewrite();

COMMENT ON TABLE drugref.ingest_no_effect_before IS
    'The (drug, analyte, direction) pairs that read "no effect" when an ingest run '
    'opened (#396). Written by the trigger ingest_run_no_effect_before, never updated, '
    'and deleted by ingest_run_no_effect_findings once that run''s findings are '
    'written (#408): only runs that have not finished have rows. An unfinished run '
    'with no rows either opened with nothing reading "no effect" or opened before '
    'db/105: both make every pair a finding when it finishes (fail closed).';

-- db/105's function plus the DELETE; the trigger that calls it is unchanged.
CREATE OR REPLACE FUNCTION drugref.record_no_effect_findings() RETURNS trigger AS $$
BEGIN
    INSERT INTO drugref.ingest_no_effect_finding
           (ingest_run_id, moiety_uuid, analyte_code, direction)
    SELECT NEW.ingest_run_id, n.moiety_uuid, n.analyte_code, n.direction
    FROM   drugref.lab_effect_no_effect_now n
    WHERE  NOT EXISTS (SELECT 1 FROM drugref.ingest_no_effect_before b
                       WHERE  b.ingest_run_id = NEW.ingest_run_id
                         AND  b.moiety_uuid   = n.moiety_uuid
                         AND  b.analyte_code  = n.analyte_code
                         AND  b.direction     = n.direction)
    ON CONFLICT DO NOTHING;
    DELETE FROM drugref.ingest_no_effect_before
    WHERE  ingest_run_id = NEW.ingest_run_id;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

DELETE FROM drugref.ingest_no_effect_before b
USING  drugref.ingest_run r
WHERE  r.ingest_run_id = b.ingest_run_id
  AND  r.finished_at IS NOT NULL;
