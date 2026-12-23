-- db/107 -- a "no" to a label statement is asked again when the labels get stronger (#222).
--
-- THE GAP. Worklist kind unconfirmed_label_class_statement (db/066) asks a curator
-- about each (drug, class) whose labels carry a machine-read advice strength. It left
-- out every pair with a live curated_property_ruling, for good. So a curator who ruled
-- "does not hold" while the labels read `monitor` was never asked again when a later
-- release read `contraindicated` for the same pair.
--
-- OWNER RULING, 2026-12-23 (issue 222): ask again whenever the labels read STRONGER
-- than they did when the ruling was made. The old ruling stays in force until a
-- reviewer rules again.
--
-- THE FIX. The ruling records what the labels read when it was made
-- (label_level_at_ruling, written by curation_property.record_property_ruling), and the
-- view compares that with what they read now.
--
-- WHY RECORDED AND NOT DERIVED: the SPL tables are cleared and rebuilt by each ingest,
-- so the old reading exists nowhere once the next release is in.
--
-- NULL MEANS "NO STRENGTH IS KNOWN TO HAVE BEEN READ", whatever the reason: no label
-- named the class, the row predates this file, or it was written by hand. Any strength
-- read now is stronger than that, so the question comes back (fail closed).
--
-- What changes for existing data: a live `does_not_hold` or `cannot_establish` drug ->
-- class ruling from before this file is asked once more if the labels read a strength.

ALTER TABLE drugref.curated_property_ruling
    ADD COLUMN IF NOT EXISTS label_level_at_ruling text
        REFERENCES drugref.spl_advice_level (level);

ALTER TABLE drugref.curated_property_ruling
    DROP CONSTRAINT IF EXISTS curated_property_ruling_label_level_scope;
ALTER TABLE drugref.curated_property_ruling
    ADD CONSTRAINT curated_property_ruling_label_level_scope CHECK (
        label_level_at_ruling IS NULL
        OR (subject_moiety_uuid IS NOT NULL AND object_class_uuid IS NOT NULL));

COMMENT ON COLUMN drugref.curated_property_ruling.label_level_at_ruling IS
    'What the labels read about this (drug, class) when the ruling was made: '
    'spl_class_statement.strongest_level at that moment (#222). MACHINE-READ, NOT part '
    'of the judgement and NOT signed: it only decides whether '
    'gap_unconfirmed_label_class_statement asks again. NULL: no label named the class, '
    'or nothing was recorded; any strength read later is then stronger.';

-- db/066's view with the ruling joined instead of excluded, and two columns appended.
CREATE OR REPLACE VIEW drugref.gap_unconfirmed_label_class_statement AS
SELECT st.subject_moiety AS moiety_uuid,
       st.class_uuid,
       st.strongest_level,
       st.label_count,
       -- Labels at the strongest level itself (label_count spans EVERY level), so
       -- the curator's question can say "k of n labels".
       (st.level_counts ->> st.strongest_level)::int AS strongest_level_labels,
       r.verdict AS ruled_verdict,
       r.label_level_at_ruling
FROM   drugref.spl_class_statement st
JOIN   drugref.spl_advice_level a ON a.level = st.strongest_level
LEFT   JOIN drugref.curated_property_ruling r
       ON  r.superseded_by IS NULL
       AND r.subject_kind = 'moiety' AND r.subject_uuid = st.subject_moiety
       AND r.relationship = 'interacts_with'
       AND r.object_kind = 'class' AND r.object_uuid = st.class_uuid
LEFT   JOIN drugref.spl_advice_level was ON was.level = r.label_level_at_ruling
WHERE  a.strength_rank IS NOT NULL
  -- Not ruled on yet; or ruled "no" / "cannot tell" against a weaker reading (rank 1
  -- is the strongest) or none. A `holds` is never asked again: stronger wording
  -- agrees with it.
  AND  (r.verdict IS NULL
        OR (r.verdict <> 'holds'
            AND (was.strength_rank IS NULL OR a.strength_rank < was.strength_rank)));

COMMENT ON VIEW drugref.gap_unconfirmed_label_class_statement IS
    'Gap kind unconfirmed_label_class_statement: one row per (moiety, class) whose '
    'labels carry a machine-read STRENGTH level (strongest_level_labels of label_count '
    'labels say it; label_count spans every level) and which either has no live '
    'curated_property_ruling, or has a live does_not_hold / cannot_establish made when '
    'the labels read weaker than now or read no strength (ruled_verdict and '
    'label_level_at_ruling, NULL when not ruled on; #222). That ruling stays in force '
    'until a curator rules again. MACHINE-READ, NOT CONFIRMED, never an '
    'assertion, and "not confirmed" is NOT "safe". Frozen gap key (registered by the '
    'question registry): SPLCLASS:<moiety_uuid>:<class_uuid>.';
