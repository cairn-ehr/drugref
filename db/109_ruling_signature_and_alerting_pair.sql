-- db/109 -- who signed a reviewer's interaction answer, and which pairs alert (#414, #415).
--
-- OWNER RULINGS, 2026-12-24:
--   * #415: a reviewer's answer on the alert path says whether it is signed. SHOWN ONLY:
--     no alert and no exception appears or disappears because of a signature. A ruling
--     takes effect when saved, so without this an unsigned "ruled NOT to interact", or
--     one signed with a revoked key, looked the same as a vouched-for one.
--   * #414: a reviewer's "no" on a drug and a whole CLASS takes an upstream interaction
--     off the help pages and removes no alert. A page says so where an alert fires.
--     That needs "does this pair alert?" asked of many pairs, so the question gets one
--     home (alerting_pair) instead of a second copy of db/108's three-view check.

-- ---------------------------------------------------------------------------
-- 1. exact_ddi_pair -- signature_status, appended
-- ---------------------------------------------------------------------------
-- The three arms are db/108's, unchanged but for the new last column.
CREATE OR REPLACE VIEW drugref.exact_ddi_pair AS
SELECT u.moiety_lo, u.moiety_hi, u.subject_moiety, u.object_moiety, u.candidate_source,
       u.relationship, u.severity, u.severity_rank, u.upstream_severity_label,
       u.upstream_release, u.ingested_at,
       COALESCE(u.severity_rank, 0)::smallint AS effective_rank,
       u.signature_status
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
           r.finished_at           AS ingested_at,
           NULL::text              AS signature_status
    FROM   drugref.moiety_contraindication mc
    JOIN   drugref.ingest_run r ON r.ingest_run_id = mc.ingest_run
    UNION ALL
    -- Arm 2: DrugCentral's graded unordered pairs; it names no subject and no axis.
    SELECT p.moiety_lo, p.moiety_hi, NULL::uuid, NULL::uuid, p.candidate_source,
           NULL::text, p.severity, p.severity_rank, p.upstream_severity_label,
           p.upstream_release, p.ingested_at, NULL::text
    FROM   drugref.drugcentral_ddi_pair p
    UNION ALL
    -- Arm 3: a reviewer's live "holds" on two named drugs (db/108, #204).
    SELECT least(c.subject_moiety_uuid, c.object_moiety_uuid),
           greatest(c.subject_moiety_uuid, c.object_moiety_uuid),
           NULL::uuid, NULL::uuid, c.source, c.relationship,
           NULL::text, NULL::smallint, NULL::text, c.reviewed_against, c.reviewed_at,
           COALESCE(ss.signature_status, 'unsigned')
    FROM   drugref.curated_property_ruling c
    LEFT   JOIN drugref.curated_signature_status ss
           ON  ss.target_kind = 'curated_property_ruling'
           AND ss.target_id   = c.curated_property_ruling_id
    WHERE  c.superseded_by IS NULL AND c.verdict = 'holds'
      AND  c.relationship = 'interacts_with'
      AND  c.subject_moiety_uuid IS NOT NULL AND c.object_moiety_uuid IS NOT NULL
) u;

COMMENT ON COLUMN drugref.exact_ddi_pair.signature_status IS
    'For a reviewer''s own row (candidate_source DRUGREF): curated_signature_status''s word '
    'for that ruling, or unsigned. NULL for an upstream row, which nobody is asked to sign. '
    'SHOWN, NEVER A FILTER (#415): an unsigned "holds" alerts, because a ruling takes effect '
    'when it is saved. It is the registry''s view of the signing keys, not a cryptographic '
    'check: `drugref verify` does that.';

-- ---------------------------------------------------------------------------
-- 2. alerting_pair -- "does any alert view return this pair?", in one place
-- ---------------------------------------------------------------------------
-- Every view is listed from both sides, so a filter on either column reaches the two
-- class views as a plain equality. exact_ddi_pair computes its own least()/greatest(),
-- so its rows are filtered one by one either way.
CREATE OR REPLACE VIEW drugref.alerting_pair AS
SELECT moiety_lo AS moiety_uuid, moiety_hi AS partner_uuid FROM drugref.exact_ddi_pair
UNION ALL
SELECT moiety_hi, moiety_lo FROM drugref.exact_ddi_pair
UNION ALL
SELECT subject_moiety, partner_moiety FROM drugref.ddi_candidate_pair
UNION ALL
SELECT partner_moiety, subject_moiety FROM drugref.ddi_candidate_pair
UNION ALL
-- Not covered by the two above: class x class rules alert through this view alone.
SELECT subject_moiety, partner_moiety FROM drugref.curated_ddi_pair
UNION ALL
SELECT partner_moiety, subject_moiety FROM drugref.curated_ddi_pair;

COMMENT ON VIEW drugref.alerting_pair IS
    'Which pairs of drugs raise a prescribing alert, through any of the three alert views '
    '(exact_ddi_pair, ddi_candidate_pair, curated_ddi_pair). Each pair from BOTH sides, and '
    'REPEATED when several views or rules state it: use EXISTS or DISTINCT, never count(*). '
    'ALWAYS FILTER ON A DRUG. It carries no severity, source or reason, so it answers "does '
    'an alert fire?" and is not itself what a prescriber should be shown. No row means no '
    'alert, which is NOT "safe".';

-- ---------------------------------------------------------------------------
-- 3. ruled_interaction_exception -- reads alerting_pair, and says who stands behind it
-- ---------------------------------------------------------------------------
CREATE OR REPLACE VIEW drugref.ruled_interaction_exception AS
SELECT r.curated_property_ruling_id, r.moiety_lo, r.moiety_hi,
       r.reviewed_by, r.reviewed_against, r.reviewed_at,
       EXISTS (SELECT 1 FROM drugref.alerting_pair a
               WHERE a.moiety_uuid = r.moiety_lo AND a.partner_uuid = r.moiety_hi
              ) AS alert_fires,
       COALESCE(ss.signature_status, 'unsigned') AS signature_status
FROM  (SELECT curated_property_ruling_id,
              least(subject_moiety_uuid, object_moiety_uuid)    AS moiety_lo,
              greatest(subject_moiety_uuid, object_moiety_uuid) AS moiety_hi,
              reviewed_by, reviewed_against, reviewed_at
         FROM drugref.curated_property_ruling
        WHERE superseded_by IS NULL AND verdict = 'does_not_hold'
          AND relationship = 'interacts_with'
          AND subject_moiety_uuid IS NOT NULL AND object_moiety_uuid IS NOT NULL) r
LEFT  JOIN drugref.curated_signature_status ss
      ON  ss.target_kind = 'curated_property_ruling'
      AND ss.target_id   = r.curated_property_ruling_id;

COMMENT ON COLUMN drugref.ruled_interaction_exception.signature_status IS
    'curated_signature_status''s word for this ruling, or unsigned. SHOW IT with the '
    'exception (#415): an unsigned "no", or one signed with a revoked key, is listed like '
    'any other, because a ruling takes effect when it is saved. The registry''s view of the '
    'signing keys, not a cryptographic check: `drugref verify` does that.';

-- ---------------------------------------------------------------------------
-- 4. question_worklist's COMMENT: a returned question is open again (#413)
-- ---------------------------------------------------------------------------
COMMENT ON VIEW drugref.question_worklist IS
    'Open questions in the order effort should be spent: cheapest unchecked source '
    'tier first, so the free structured sources are exhausted before literature '
    'mining or hand curation; then by gap_kind, then priority_rank within a kind '
    '(db/073: e.g. contraindicated label statements before monitor ones). Withdrawn '
    'questions are excluded, as are questions whose gap has closed (is_current '
    'false); ANSWERED ones are NOT, because they keep accepting evidence. A question '
    'with no state row is open. An ingest sets a withdrawn or answered question back to '
    'open when its gap returns or it is more urgent (a LOWER priority_rank) than at the '
    'last ingest (#413), so a withdrawn one is listed again. '
    'The ORDER BY is a convenience and is not guaranteed '
    'through a wrapping query -- restate it.';
