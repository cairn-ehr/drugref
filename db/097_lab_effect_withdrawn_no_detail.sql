-- db/097 -- a WITHDRAWN lab-effect ruling carries no onset and no method (#302).
--
-- A withdrawal (db/095 for a class, db/096 for a drug) states nothing, so an onset or
-- an assay method on it would be detail about an effect nobody is asserting -- signed
-- and released with the row. Until now only the reviewer service's request validation
-- refused it; the Python writer and any direct INSERT did not. The rule belongs with
-- the table's other CHECKs (db/090), where every writer meets it.
-- Idempotent: the constraint is dropped if present, then re-added.

ALTER TABLE drugref.curated_lab_effect
    DROP CONSTRAINT IF EXISTS curated_lab_effect_withdrawn_no_detail;
ALTER TABLE drugref.curated_lab_effect
    ADD CONSTRAINT curated_lab_effect_withdrawn_no_detail
        CHECK (verdict <> 'withdrawn'
               OR (onset_min_days IS NULL AND onset_max_days IS NULL
                   AND method IS NULL));
