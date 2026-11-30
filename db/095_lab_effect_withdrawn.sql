-- db/095 -- a class lab-effect ruling can be WITHDRAWN (#294; spec section 5.4).
--
-- Supersession alone cannot take a ruling back: every correction replaces a live row
-- with another live row. `withdrawn` is the live row that says "no ruling stands on
-- this key". It is CLASS-ONLY: a moiety `withdrawn` would answer machine readings
-- under db/092 rule 1 (a ruling in the reading's key answers it) and so silence a
-- label statement with nothing in its place. No view reads a withdrawn row, so a
-- withdrawn class ruling reaches no member and counts for no coverage state.
-- Idempotent: each constraint is dropped if present, then re-added.

ALTER TABLE drugref.curated_lab_effect
    DROP CONSTRAINT IF EXISTS curated_lab_effect_verdict;
ALTER TABLE drugref.curated_lab_effect
    ADD CONSTRAINT curated_lab_effect_verdict
        CHECK (verdict IN ('holds', 'does_not_hold', 'cannot_establish', 'withdrawn'));

ALTER TABLE drugref.curated_lab_effect
    DROP CONSTRAINT IF EXISTS curated_lab_effect_class_subject_verdict;
ALTER TABLE drugref.curated_lab_effect
    ADD CONSTRAINT curated_lab_effect_class_subject_verdict
        CHECK ((subject_class_uuid IS NOT NULL
                AND verdict IN ('holds', 'does_not_hold', 'withdrawn'))
               OR (subject_class_uuid IS NULL AND verdict <> 'withdrawn'));

COMMENT ON TABLE drugref.curated_lab_effect IS
    'CURATED, APPEND-ONLY, SIGNED: drugref''s own ruling on one lab effect -- does '
    '(subject class or moiety, analyte, direction, role, optional co-medication) HOLD, '
    'NOT HOLD, or is it beyond what the sources can establish -- or WITHDRAWS a class '
    'ruling. Confirms, refutes or corrects machine-read label statements, and carries '
    'what no label gives (onset, method, co-medication, special rulings). '
    'does_not_hold is the only "no effect" drugref states. Sibling of '
    'curated_property_ruling (db/058); #294.';
