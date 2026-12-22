-- db/105 -- every "no effect" an ingest creates is listed, and publishing waits (#396).
--
-- THE GAP. A drug reads "no effect" for (analyte, direction) only when all four roles
-- are ruled out and nothing masks that (lab_effect_coverage.state = 'ruled_no_effect',
-- db/103). A reviewer's ruling write shows a preview naming every drug it would leave
-- reading "no effect" (issues 321 and 395). An INGEST writes no ruling, so nobody is
-- shown anything, yet it can make a drug read "no effect" three ways, each run by
-- tests/test_ingest_no_effect.py before this file existed:
--   1. a drug rejoins a class whose "does not hold" snapshot holds it, after its
--      other roles were ruled out while it was away (issue 396's four steps);
--   2. the label tables are cleared and rebuilt without the reading that masked a
--      drug whose four roles are ruled out;
--   3. a class `holds` (which follows CURRENT members) stops reaching a drug that
--      left the class, and that `holds` was all that stated an effect for it.
--
-- OWNER RULING, 2026-12-22 (issue 396, option 3, made wider than the issue words it):
-- after each ingest, list every (drug, analyte, direction) that NEWLY READS "no
-- effect", and hold publishing until a reviewer has seen the list. Wider than "all
-- four roles newly ruled out" because of routes 2 and 3. Option 2 (leaving a class
-- ends the cover for good) was not chosen: it needs in-database membership history,
-- which issue 258 set aside.
--
-- THE FIX, in three steps, all at the ingest choke point db/083 already uses
-- (`ingest_run`: every orchestrator opens a run before its work and stamps it
-- finished in its final transaction):
--   - when a run OPENS, record which pairs read "no effect" (ingest_no_effect_before);
--   - when the run FINISHES, every pair that reads "no effect" and is not in that
--     record is a FINDING of that run (ingest_no_effect_finding);
--   - a reviewer who has seen a finding is recorded (ingest_no_effect_seen).
-- `drugref publish` refuses while ingest_no_effect_unseen has a row.
--
-- WHAT IS NOT A FINDING. A "no effect" a ruling write created between two ingests is
-- in the next run's "before" record, so it is never a finding: its reviewer saw the
-- ruling's preview. A ruling written WHILE a run is open is not in that run's record
-- and so is listed (a reviewer is asked to look twice; nothing is missed).
--
-- NO SNAPSHOT MEANS EVERYTHING IS NEW (fail closed): a run opened before this
-- migration has no "before" rows, so every pair reading "no effect" when it finishes
-- is a finding.
--
-- COST. Each run open and each run finish reads lab_effect_coverage once for the
-- whole database: about 1.1 s on a full registry with 3,292 pairs reading "no
-- effect" (drugref_no321, 19,438 drugs, 7 analytes). An ingest takes minutes.
--
-- What changes for existing data: nothing is written. Pairs that read "no effect"
-- today are not findings; the first ingest after this migration records them as
-- "before".

-- ============================================================================
-- 1. lab_effect_no_effect_now -- who reads "no effect" at this moment
-- ============================================================================
-- THE ONE HOME of "reads no effect" for this migration: the coverage view's own
-- state, never re-derived from the roles.
CREATE OR REPLACE VIEW drugref.lab_effect_no_effect_now AS
SELECT moiety_uuid, analyte_code, direction
FROM   drugref.lab_effect_coverage
WHERE  state = 'ruled_no_effect';

COMMENT ON VIEW drugref.lab_effect_no_effect_now IS
    'Every (drug, analyte, direction high/low) that reads "no effect" now: '
    'lab_effect_coverage.state = ''ruled_no_effect'' (#396). Read by the two '
    'ingest_run triggers of db/105 and by ingest_no_effect_unseen.';

-- ============================================================================
-- 2. ingest_no_effect_before -- who read "no effect" when a run opened
-- ============================================================================
CREATE TABLE IF NOT EXISTS drugref.ingest_no_effect_before (
    ingest_run_id bigint NOT NULL REFERENCES drugref.ingest_run (ingest_run_id),
    moiety_uuid   uuid   NOT NULL REFERENCES drugref.substance_moiety (moiety_uuid),
    analyte_code  text   NOT NULL REFERENCES drugref.lab_analyte (analyte_code),
    direction     text   NOT NULL CHECK (direction IN ('high', 'low')),
    PRIMARY KEY (ingest_run_id, moiety_uuid, analyte_code, direction)
);

DROP TRIGGER IF EXISTS ingest_no_effect_before_insert_only
    ON drugref.ingest_no_effect_before;
CREATE TRIGGER ingest_no_effect_before_insert_only
    BEFORE UPDATE OR DELETE ON drugref.ingest_no_effect_before
    FOR EACH ROW EXECUTE FUNCTION drugref.forbid_any_rewrite();

COMMENT ON TABLE drugref.ingest_no_effect_before IS
    'The (drug, analyte, direction) pairs that read "no effect" when an ingest run '
    'opened (#396). Written by the trigger ingest_run_no_effect_before; insert-only. '
    'A run with no rows either opened with nothing reading "no effect" or opened '
    'before db/105: both make every pair a finding when the run finishes (fail '
    'closed).';

CREATE OR REPLACE FUNCTION drugref.record_no_effect_before_run() RETURNS trigger AS $$
BEGIN
    INSERT INTO drugref.ingest_no_effect_before
           (ingest_run_id, moiety_uuid, analyte_code, direction)
    SELECT NEW.ingest_run_id, n.moiety_uuid, n.analyte_code, n.direction
    FROM   drugref.lab_effect_no_effect_now n;
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

-- NOT deferred: the record must be taken before the run's work, and
-- provenance.open_run commits the run row before any of it.
DROP TRIGGER IF EXISTS ingest_run_no_effect_before ON drugref.ingest_run;
CREATE TRIGGER ingest_run_no_effect_before
    AFTER INSERT ON drugref.ingest_run
    FOR EACH ROW EXECUTE FUNCTION drugref.record_no_effect_before_run();

-- ============================================================================
-- 3. ingest_no_effect_finding -- what a run newly made read "no effect"
-- ============================================================================
CREATE TABLE IF NOT EXISTS drugref.ingest_no_effect_finding (
    finding_id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    ingest_run_id bigint NOT NULL REFERENCES drugref.ingest_run (ingest_run_id),
    moiety_uuid   uuid   NOT NULL REFERENCES drugref.substance_moiety (moiety_uuid),
    analyte_code  text   NOT NULL REFERENCES drugref.lab_analyte (analyte_code),
    direction     text   NOT NULL CHECK (direction IN ('high', 'low')),
    found_at      timestamptz NOT NULL DEFAULT now(),
    UNIQUE (ingest_run_id, moiety_uuid, analyte_code, direction)
);

DROP TRIGGER IF EXISTS ingest_no_effect_finding_insert_only
    ON drugref.ingest_no_effect_finding;
CREATE TRIGGER ingest_no_effect_finding_insert_only
    BEFORE UPDATE OR DELETE ON drugref.ingest_no_effect_finding
    FOR EACH ROW EXECUTE FUNCTION drugref.forbid_any_rewrite();

COMMENT ON TABLE drugref.ingest_no_effect_finding IS
    'One row per (ingest run, drug, analyte, direction) that read "no effect" when the '
    'run finished and did not when it opened (#396): an answer no reviewer was shown. '
    'Written by the trigger ingest_run_no_effect_findings; insert-only. Whether a '
    'reviewer has seen it is ingest_no_effect_seen; what still needs seeing is '
    'ingest_no_effect_unseen.';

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
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

-- Deferred to COMMIT and only on the NULL -> value stamp, exactly as db/083's
-- ingest_run_graded_pairs: every statement of the run's final transaction has run
-- by then, so the read sees what the run leaves behind.
DROP TRIGGER IF EXISTS ingest_run_no_effect_findings ON drugref.ingest_run;
CREATE CONSTRAINT TRIGGER ingest_run_no_effect_findings
    AFTER UPDATE OF finished_at ON drugref.ingest_run
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW
    WHEN (OLD.finished_at IS NULL AND NEW.finished_at IS NOT NULL)
    EXECUTE FUNCTION drugref.record_no_effect_findings();

-- ============================================================================
-- 4. ingest_no_effect_seen -- a reviewer has seen a finding
-- ============================================================================
CREATE TABLE IF NOT EXISTS drugref.ingest_no_effect_seen (
    finding_id bigint PRIMARY KEY
        REFERENCES drugref.ingest_no_effect_finding (finding_id),
    seen_by    text NOT NULL CHECK (btrim(seen_by) <> ''),
    seen_at    timestamptz NOT NULL DEFAULT now()
);

DROP TRIGGER IF EXISTS ingest_no_effect_seen_insert_only
    ON drugref.ingest_no_effect_seen;
CREATE TRIGGER ingest_no_effect_seen_insert_only
    BEFORE UPDATE OR DELETE ON drugref.ingest_no_effect_seen
    FOR EACH ROW EXECUTE FUNCTION drugref.forbid_any_rewrite();

COMMENT ON TABLE drugref.ingest_no_effect_seen IS
    'A reviewer (seen_by) has seen one ingest_no_effect_finding (#396). Insert-only, '
    'one row per finding. Written by `drugref audit no-effect --seen-by`. Seeing is '
    'not ruling: the drug goes on reading "no effect"; a reviewer who disagrees '
    'writes a ruling.';

-- ============================================================================
-- 5. ingest_no_effect_unseen -- what publishing waits for
-- ============================================================================
-- A finding nobody has seen, whose pair STILL reads "no effect". A finding whose
-- pair stopped reading "no effect" (a later ruling or ingest masked it) holds
-- nothing back: no "no effect" would be published for it. If the pair reads "no
-- effect" again later, the old finding is listed again until it is seen.
CREATE OR REPLACE VIEW drugref.ingest_no_effect_unseen AS
SELECT f.finding_id,
       f.ingest_run_id,
       f.moiety_uuid,
       m.display_name,
       f.analyte_code,
       f.direction,
       r.source,
       r.writer,
       r.upstream_release,
       f.found_at
FROM   drugref.ingest_no_effect_finding f
JOIN   drugref.lab_effect_no_effect_now n
       ON  n.moiety_uuid  = f.moiety_uuid
       AND n.analyte_code = f.analyte_code
       AND n.direction    = f.direction
JOIN   drugref.substance_moiety m ON m.moiety_uuid = f.moiety_uuid
JOIN   drugref.ingest_run r ON r.ingest_run_id = f.ingest_run_id
WHERE  NOT EXISTS (SELECT 1 FROM drugref.ingest_no_effect_seen s
                   WHERE  s.finding_id = f.finding_id);

COMMENT ON VIEW drugref.ingest_no_effect_unseen IS
    'Every ingest_no_effect_finding no reviewer has seen and whose (drug, analyte, '
    'direction) still reads "no effect" (#396), with the drug''s name and the run that '
    'made it. `drugref publish` refuses while this has a row; `drugref audit '
    'no-effect` lists it.';
