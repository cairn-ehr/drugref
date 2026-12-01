-- db/096 -- a DRUG lab-effect ruling can be WITHDRAWN too (#302; owner ruling 2026-12-01).
--
-- db/095 made `withdrawn` class-only, for one reason: under db/092 rule 1 a moiety
-- ruling in a reading's key answers that reading, so a moiety `withdrawn` would have
-- silenced a label statement with nothing in its place. But without it a drug ruling
-- filed under the wrong role or direction could only be "taken back" by revising the
-- wrong key to does_not_hold or cannot_establish: a clinical statement nobody meant,
-- which also kept that key's label readings off the worklist.
--
-- So this migration does both halves together:
--   1. the CHECK lets a moiety carry `withdrawn` (a class is unchanged: holds,
--      does_not_hold or withdrawn, never cannot_establish);
--   2. rule 1 skips a `withdrawn` row, so it answers NO reading. The reading is listed
--      again by the read view and the worklist asks about it again.
-- Every other reader already names the verdicts it wants (`holds`, `does_not_hold`,
-- `cannot_establish`), so a withdrawn row reaches no view: no carve-out (rule 3), no
-- coverage state. A NEW READER OF LIVE MOIETY RULINGS MUST DO THE SAME: one that takes
-- "any live row" would hide label statements, the harm direction.
-- Idempotent: the constraint is dropped if present, then re-added; the view is replaced.

ALTER TABLE drugref.curated_lab_effect
    DROP CONSTRAINT IF EXISTS curated_lab_effect_class_subject_verdict;
ALTER TABLE drugref.curated_lab_effect
    ADD CONSTRAINT curated_lab_effect_class_subject_verdict
        CHECK (subject_class_uuid IS NULL
               OR verdict IN ('holds', 'does_not_hold', 'withdrawn'));

COMMENT ON TABLE drugref.curated_lab_effect IS
    'CURATED, APPEND-ONLY, SIGNED: drugref''s own ruling on one lab effect -- does '
    '(subject class or moiety, analyte, direction, role, optional co-medication) HOLD, '
    'NOT HOLD, or is it beyond what the sources can establish -- or WITHDRAWS the '
    'ruling on that key (a live row no view reads: it states nothing and answers no '
    'label reading). Confirms, refutes or corrects machine-read label statements, and '
    'carries what no label gives (onset, method, co-medication, special rulings). '
    'does_not_hold is the only "no effect" drugref states. Sibling of '
    'curated_property_ruling (db/058); #294, #302.';

-- db/092's view 2b verbatim, plus the one line marked below.
CREATE OR REPLACE VIEW drugref.lab_effect_open_label_statement AS
SELECT st.*, od.open_directions
FROM   drugref.lab_effect_label_statement st
CROSS  JOIN LATERAL (
    SELECT ARRAY(
        SELECT q FROM unnest(CASE WHEN st.direction = 'unspecified'
                                  THEN ARRAY['high', 'low']
                                  ELSE ARRAY[st.direction] END) AS q
        WHERE  NOT EXISTS (
                   SELECT 1 FROM drugref.curated_lab_effect x
                   WHERE  x.superseded_by IS NULL
                     AND  x.verdict <> 'withdrawn'          -- db/096: answers nothing
                     AND  x.subject_kind = 'moiety'
                     AND  x.subject_uuid = st.subject_moiety
                     AND  x.analyte_code = st.analyte_code
                     AND  x.co_medication_kind = st.co_medication_kind
                     AND  x.co_medication_uuid = st.co_medication_uuid
                     AND  x.direction IN (q, 'unspecified')
                     AND  (x.verdict = 'holds' OR x.role = st.role_read
                           OR st.role_read = 'not_read'))) AS open_directions
) od
WHERE  cardinality(od.open_directions) > 0;

COMMENT ON VIEW drugref.lab_effect_open_label_statement IS
    'lab_effect_label_statement rows no live moiety ruling has fully answered (db/092 '
    'rule 1; a withdrawn ruling answers nothing, db/096), with open_directions = the '
    'query directions (high / low) still unanswered. What the read view lists as label '
    'rows and the worklist asks about. MACHINE-READ, NOT CONFIRMED (#294).';
