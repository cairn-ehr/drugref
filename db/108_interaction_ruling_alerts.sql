-- db/108 -- a reviewer's interaction answer reaches the prescribing alerts (#204).
--
-- THE GAP. curated_property_ruling stores "does X interact with Y: holds / does not
-- hold", and only the class-profile (help page) views read it. So a reviewer's "yes"
-- warned nobody at the point of prescribing.
--
-- OWNER RULINGS, 2026-12-23 (design:
-- docs/superpowers/specs/2026-12-23-drugref-interaction-rulings-alerts-design.md):
--   * a "yes" on TWO NAMED DRUGS raises an alert, "severity not graded";
--   * a "no" NEVER removes an alert: it is published beside it;
--   * an answer about a whole CLASS raises and removes nothing, for now. Fanned out,
--     the open label questions alone would cover ~141,000 pairs (28,000 alert today).
--
-- Four parts: exact_ddi_pair gains an arm and a column, ruled_interaction_exception is
-- new, the COMMENTs that said "rulings do not reach the alert path" are re-issued, and
-- the questions already on the worklist stop saying an answer changes no alert.

-- ---------------------------------------------------------------------------
-- 1. exact_ddi_pair -- a third arm, and effective_rank
-- ---------------------------------------------------------------------------
-- An arm and not a view of its own: a consumer that forgot to read a new view would
-- miss warnings and nothing would say so. Arms 1 and 2 are db/049's, unchanged.
--
-- effective_rank IS db/038's FORMULA (COALESCE(severity_rank, 0)). `severity_rank <= 2`
-- is NULL, so not true, for a pair nobody graded: a consumer thresholding on it drops
-- the pair in silence. 0 passes every threshold. It is APPENDED, so no column moves.
-- THE MEANING OF 0 DIFFERS FROM db/038: there it marks a severity the schema cannot
-- rank (a fault), here one that nobody stated, which is every MED-RT and DRUGREF row.
CREATE OR REPLACE VIEW drugref.exact_ddi_pair AS
SELECT u.*, COALESCE(u.severity_rank, 0)::smallint AS effective_rank
FROM (
    -- Arm 1: MED-RT's CI_ChemClass moiety arm. Directional; states no severity.
    SELECT least(mc.subject_moiety_uuid, mc.object_moiety_uuid)    AS moiety_lo,
           greatest(mc.subject_moiety_uuid, mc.object_moiety_uuid) AS moiety_hi,
           mc.subject_moiety_uuid  AS subject_moiety,
           mc.object_moiety_uuid   AS object_moiety,
           mc.source               AS candidate_source,
           mc.relationship,
           NULL::text              AS severity,
           NULL::smallint          AS severity_rank,
           NULL::text              AS upstream_severity_label,
           r.upstream_release,
           r.finished_at           AS ingested_at
    FROM   drugref.moiety_contraindication mc
    JOIN   drugref.ingest_run r ON r.ingest_run_id = mc.ingest_run
    UNION ALL
    -- Arm 2: DrugCentral's graded unordered pairs; it names no subject and no axis.
    SELECT p.moiety_lo, p.moiety_hi, NULL::uuid, NULL::uuid, p.candidate_source,
           NULL::text, p.severity, p.severity_rank, p.upstream_severity_label,
           p.upstream_release, p.ingested_at
    FROM   drugref.drugcentral_ddi_pair p
    UNION ALL
    -- Arm 3: a reviewer's live "holds" on two named drugs. db/063 stores the lower uuid
    -- as the subject, which is an ordering and not a direction, so no subject is named.
    -- No ingest took it in: the release is the one reviewed, the time the ruling's own.
    SELECT least(c.subject_moiety_uuid, c.object_moiety_uuid),
           greatest(c.subject_moiety_uuid, c.object_moiety_uuid),
           NULL::uuid, NULL::uuid, c.source, c.relationship,
           NULL::text, NULL::smallint, NULL::text, c.reviewed_against, c.reviewed_at
    FROM   drugref.curated_property_ruling c
    WHERE  c.superseded_by IS NULL AND c.verdict = 'holds'
      AND  c.relationship = 'interacts_with'
      AND  c.subject_moiety_uuid IS NOT NULL AND c.object_moiety_uuid IS NOT NULL
) u;

COMMENT ON VIEW drugref.exact_ddi_pair IS
    'ON THE ALERT PATH: every EXACT drug-drug pair an upstream authority asserts or a '
    'drugref reviewer confirmed. KEYED UNORDERED (moiety_lo, moiety_hi), because "am I '
    'about to co-prescribe these two?" is an unordered question; a source that DOES '
    'assert a direction keeps it in subject_moiety/object_moiety. One row per source '
    'record, never folded, so a pair can appear more than once, also from one source '
    '(MED-RT may state it in both directions). candidate_source DRUGREF is a reviewer''s live '
    '"holds" on two named drugs (curated_property_ruling, #204): SEVERITY NOT GRADED, '
    'upstream_release is the release reviewed and ingested_at the time of the ruling. A '
    'ruling about a whole CLASS is not here and is not expanded. A reviewer''s '
    '"does_not_hold" removes no upstream row: read ruled_interaction_exception beside this '
    'view. A reviewer''s own DRUGREF row goes when that ruling is superseded by another '
    'answer. NOT A SUPERSET OF ddi_candidate_pair, which expands CLASS rules: a consumer '
    'wanting every alert reads this view, ddi_candidate_pair and curated_ddi_pair. '
    'severity is NULL wherever none was stated; THRESHOLD ON '
    'effective_rank, NEVER ON severity_rank. To count what UPSTREAM sources hold, leave '
    'out candidate_source DRUGREF.';
COMMENT ON COLUMN drugref.exact_ddi_pair.effective_rank IS
    'severity_rank, or 0 where no severity was stated. 0 is the most cautious value and '
    'passes every `effective_rank <= n` threshold; NULL would silently fail it. 0 means '
    '"not graded", never "most severe". Same formula as curated_ddi_pair (db/038), but '
    'there 0 marks a severity the schema cannot rank. ORDER BY effective_rank lists '
    'ungraded rows first: when picking one row per pair, do not let a 0 hide a stated grade.';

-- ---------------------------------------------------------------------------
-- 2. ruled_interaction_exception -- a reviewer's "no", joined and never subtracted
-- ---------------------------------------------------------------------------
-- TWO NAMED DRUGS ONLY, like the alerts. A "no" about class K is not spread over K's
-- members: that would print a reassuring note on a pair no reviewer looked at.
--
-- alert_fires reads all three alert views. curated_ddi_pair is not covered by the other
-- two: class x class rules alert through it alone. The two class views name a subject,
-- so both orientations are asked. The planner skips the column when nobody selects it.
CREATE OR REPLACE VIEW drugref.ruled_interaction_exception AS
SELECT r.curated_property_ruling_id, r.moiety_lo, r.moiety_hi,
       r.reviewed_by, r.reviewed_against, r.reviewed_at,
       (EXISTS (SELECT 1 FROM drugref.exact_ddi_pair e
                WHERE e.moiety_lo = r.moiety_lo AND e.moiety_hi = r.moiety_hi)
        OR EXISTS (SELECT 1 FROM drugref.ddi_candidate_pair d
                WHERE (d.subject_moiety = r.moiety_lo AND d.partner_moiety = r.moiety_hi)
                   OR (d.subject_moiety = r.moiety_hi AND d.partner_moiety = r.moiety_lo))
        OR EXISTS (SELECT 1 FROM drugref.curated_ddi_pair g
                WHERE (g.subject_moiety = r.moiety_lo AND g.partner_moiety = r.moiety_hi)
                   OR (g.subject_moiety = r.moiety_hi AND g.partner_moiety = r.moiety_lo))
       ) AS alert_fires
FROM  (SELECT curated_property_ruling_id,
              least(subject_moiety_uuid, object_moiety_uuid)    AS moiety_lo,
              greatest(subject_moiety_uuid, object_moiety_uuid) AS moiety_hi,
              reviewed_by, reviewed_against, reviewed_at
         FROM drugref.curated_property_ruling
        WHERE superseded_by IS NULL AND verdict = 'does_not_hold'
          AND relationship = 'interacts_with'
          AND subject_moiety_uuid IS NOT NULL AND object_moiety_uuid IS NOT NULL) r;

COMMENT ON VIEW drugref.ruled_interaction_exception IS
    'One row per pair of named drugs a reviewer ruled does NOT interact (a live '
    'curated_property_ruling does_not_hold, #204). SHOW IT BESIDE AN ALERT; NEVER USE IT '
    'TO REMOVE ONE (owner ruling, 2026-12-23): exact_ddi_pair, ddi_candidate_pair and '
    'curated_ddi_pair all go on returning the pair. alert_fires says whether any of them '
    'does. Keyed unordered (moiety_lo, moiety_hi). A does_not_hold about a whole CLASS '
    'is not here, because no reviewer looked at each member. No row means no reviewer '
    'said no; it is not evidence either way.';

-- ---------------------------------------------------------------------------
-- 3. Re-issued COMMENTs: four said, or implied, that no ruling reaches an alert
-- ---------------------------------------------------------------------------
COMMENT ON VIEW drugref.member_property_record IS
    'Helper for member_property and member_property_negation: every STATED record of a drug '
    'property, one row per upstream record, flagged negated when a live curated_interaction '
    'with applies = false rules on exactly that record. Reads the five stated sources only -- '
    'never ddi_candidate_pair, curated_ddi_pair or spl_ddi_pair. Through exact_ddi_pair it '
    'also returns a reviewer''s "holds" on two drugs as a record of source DRUGREF (#204); '
    'member_property adds the same row itself and counts each source once.';

COMMENT ON VIEW drugref.member_property IS
    'The effective stated properties of a drug, one row per (drug, relationship, object) with '
    'the distinct contributing sources sorted. Two sources for one fact count once. Records a '
    'live curated applies = false negates are dropped one by one; a live does_not_hold ruling '
    'removes the whole property; a live holds ruling adds it. Excludes class-expanded pairs '
    '(ddi_candidate_pair, curated_ddi_pair) and SPL co-mentions (spl_ddi_pair). THIS IS NOT '
    'THE ALERT PATH, and the two differ on purpose (#204): a holds ruling on two drugs also '
    'alerts (exact_ddi_pair), a does_not_hold removes the property here but no alert '
    '(ruled_interaction_exception), and a ruling on a drug and a CLASS changes no alert. A '
    'consumer showing these properties must say so where they differ.';

COMMENT ON VIEW drugref.class_asserted_property IS
    'Properties a source or curator states for a class ITSELF, one row per (class, property) '
    'with the contributing sources: class x class rules on both classes, drug -> class rules on '
    'the object class (interacts with that drug), and live holds class rulings. A curator '
    'withdraws a row two ways: a live curated applies = false drops the matching source record '
    '(one record at a time; another source may still state it), and a drug''s live '
    'does_not_hold ruling on (interacts_with, class C) removes C''s row for that drug. Excludes '
    'anything inferred from member counts (the observed route) and every expanded pair view. A '
    'class-subject does_not_hold ruling only WITHDRAWS that class''s own earlier holds: it does '
    'not suppress an ancestor''s assertion passing down, nor an observed property. '
    'A curated_property_ruling on (drug, interacts_with, class) changes these views only: it '
    'raises NO prescribing alert for the class''s members and removes none (#204). An '
    'interacts_with moiety row asserted by DRUGREF comes from such a ruling.';

COMMENT ON VIEW drugref.gap_unconfirmed_class_property IS
    'Gap kind unconfirmed_class_property: one row per (member drug, property) that is '
    'not_confirmed in at least one class and has no live moiety ruling of any verdict, read '
    'through member_ruling_oriented so an interaction ruled from the partner''s side counts. '
    'raising_classes (sorted) lists the classes that raise it. "Not confirmed" is NOT "safe". '
    'Answering "holds" on two DRUGS raises a prescribing alert with no severity; no other '
    'answer changes an alert (#204). '
    'FROZEN GAP KEY, forever once released: '
    'CLASSPROP:<moiety_uuid>:<relationship>:<object_kind>:<object_uuid>.';

-- ---------------------------------------------------------------------------
-- 4. Questions already on the worklist
-- ---------------------------------------------------------------------------
-- open_question stores each question's text, and only an ingest re-derives it. Until
-- the next one, a drug-with-drug question would go on ending "Answering does not change
-- prescribing alerts" while its "holds" raises one from this migration on. The new
-- sentence is the registry's own (gap_sources_class_profile.py);
-- tests/test_interaction_ruling_alerts.py runs this statement against it, so the two
-- cannot drift. Class and condition questions keep the old sentence: it is still true.
UPDATE drugref.open_question
SET    question_text = replace(
           question_text,
           'Answering does not change prescribing alerts.',
           'Answering "holds" raises a prescribing alert marked "severity not graded"; '
           || '"does not hold" removes no alert.')
WHERE  gap_kind = 'unconfirmed_class_property'
  AND  gap_key LIKE 'CLASSPROP:%:interacts_with:moiety:%';
