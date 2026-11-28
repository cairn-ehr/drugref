-- db/093 -- drug effects on laboratory values: the subject resolution vocabulary, and
-- effective_time as text (#294 step 3).
--
-- db/091 left spl_lab_label_subject.resolution as free text, "step 3 fixes the
-- vocabulary, as db/051 did for the DDI ingest". This is that step, made now that the
-- first writer (ingest/spl_lab_run.py) exists. The table is empty in every database
-- (no writer before this migration), so the CHECKs validate against nothing.
--
-- THE VOCABULARY is the DDI ingest's five subject routes (spl_subject.SUBJECT_ROUTES,
-- db/051's spl_label_subject_route) plus ONE value of the lab ingest's own:
--
--   combination -- the label resolved to MORE THAN ONE moiety. A combination
--                  product's "hyperkalemia" cannot be attributed to one ingredient
--                  (source evaluation 5.3; design spec 3, non-goals), so the label is
--                  KEPT, with no moiety, and is countable rather than dropped. Its
--                  readings then reach no drug: lab_effect_label_evidence reads
--                  resolved subjects only.
--
-- Python's second home is spl_lab.RESOLUTIONS; test_spl_lab_resolution compares the
-- two through the catalog, as test_spl_schema does for db/051's route CHECK.

ALTER TABLE drugref.spl_lab_label_subject
    DROP CONSTRAINT IF EXISTS spl_lab_label_subject_resolution;
ALTER TABLE drugref.spl_lab_label_subject
    ADD CONSTRAINT spl_lab_label_subject_resolution CHECK (resolution IN (
        'openfda_unii', 'dailymed_active_moiety', 'dailymed_active_substance',
        'absent_from_dailymed', 'unresolved', 'combination'));

-- "Resolved with no moiety" and "a moiety on an unresolved label" are both
-- unrepresentable (db/051's spl_label_subject_complete shape).
ALTER TABLE drugref.spl_lab_label_subject
    DROP CONSTRAINT IF EXISTS spl_lab_label_subject_complete;
ALTER TABLE drugref.spl_lab_label_subject
    ADD CONSTRAINT spl_lab_label_subject_complete CHECK (
        (resolution IN ('openfda_unii', 'dailymed_active_moiety',
                        'dailymed_active_substance'))
        = (moiety_uuid IS NOT NULL));

-- ONE subject row per label. Unlike db/051 (one row per moiety of a combination),
-- a combination here is one row with no moiety, so every label has exactly one, and
-- lab_effect_coverage's label_count cannot double-count a label.
ALTER TABLE drugref.spl_lab_label_subject
    DROP CONSTRAINT IF EXISTS spl_lab_label_subject_one_per_label;
ALTER TABLE drugref.spl_lab_label_subject
    ADD CONSTRAINT spl_lab_label_subject_one_per_label
        UNIQUE (ingest_run, source, set_id, version);

COMMENT ON COLUMN drugref.spl_lab_label_subject.resolution IS
    'How the label''s subject resolved (db/051''s routes) or why not; combination = '
    'more than one moiety, kept with no moiety because a combination''s effect cannot '
    'be attributed to one ingredient (#294 step 3, db/093).';

-- effective_time as TEXT, the upstream value verbatim, as db/051 stores it for the
-- DDI ingest. db/091 typed it `date`, and the first real ingest (2026-11-28) aborted
-- at the label COPY on openFDA's "2009103009" (ten digits). A malformed stamp is a
-- fact about the release, not a reason to refuse the run or invent a date.
ALTER TABLE drugref.spl_lab_label ALTER COLUMN effective_time TYPE text;
