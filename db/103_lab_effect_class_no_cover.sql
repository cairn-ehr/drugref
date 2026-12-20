-- db/103 -- a class "does not hold" covers only the drugs it was made for (#321).
--
-- WHY. Until now lab_effect_coverage (db/092) counted a class `does_not_hold` for
-- EVERY CURRENT member of the class, so a drug that joined the class after the ruling
-- could read `ruled_no_effect` -- drugref's only "no effect" -- without any reviewer
-- ever having seen its name. Owner ruling, 2026-12-19 (design spec
-- 2026-12-19-drugref-class-no-effect-design.md section 1, ruling 2): a class "no"
-- covers only the members previewed at the time of the ruling.
--
-- THE COVER RULE. A class `does_not_hold` rules a role out for a drug only when the
-- drug is
--   (a) in the ruling's reach snapshot (curated_lab_effect_reach.members, written
--       beside every class ruling by curation_lab_effect.snapshot_reach), AND
--   (b) still a member of the class now (lab_effect_class_member).
-- So a drug that joins later is not covered (a new revision snapshots again and
-- covers it), and a drug that leaves loses the cover (and regains it if it rejoins:
-- it was previewed). A class ruling with NO snapshot row covers nobody: every class
-- ruling writes one, so a missing row means something went wrong, and the safe answer
-- is "no cover" (fail closed). A class `holds` is NOT changed: it still reaches every
-- current member (db/092 rule 2), because there a joiner gets a warning too many, not
-- reassurance.
--
-- WHY VIEWS: THREE NEW, ONE REPLACED. The rule "who is covered" and the rule "four
-- roles ruled out make no effect" must each have ONE home that everything reads -- the
-- coverage view, the reviewer service's preview and its guard, the class screen. A
-- second copy in Rust or TypeScript could drift from this one (design section 2,
-- anti-goals).
--   lab_effect_class_no_cover            -- who each class "no" covers (and who not)
--   lab_effect_role_ruled_out_by_ruling  -- RULING grain: which rulings rule a role out
--   lab_effect_role_ruled_out            -- DRUG grain: which ruling rules out which
--                                           role for which drug
--   lab_effect_coverage (replaced)       -- built on the drug grain, plus one column,
--                                           all_roles_ruled_out
--
-- WHY THIS SHAPE (cost). db/092's coverage view checked class membership in a
-- correlated subquery, once per (drug, direction, role) row. With class "no" rulings
-- present that took 11.8 s for the largest class (3,626 members). Here the roles are
-- aggregated ONCE over all live rulings and hash-joined to the drugs, so the cost no
-- longer grows with the number of drugs asked for times the number of class rulings.
--
-- What changes for existing data: nothing. No class `does_not_hold` is live anywhere.
-- Not touched: lab_effect and the other db/092 views (a class ruling still never hides
-- a member's label readings, rule 4).

-- ============================================================================
-- 1. lab_effect_class_no_cover -- who each live class "no" covers
-- ============================================================================
-- One row per (live class does_not_hold ruling, CURRENT member of its class). ANY
-- co-medication: the class screen lists the joiners of every class "no" (design
-- 5.5); only the co-medication-free ones count toward "no effect" (section 3 below).
-- covered = the member was in the ruling's snapshot. A member that left the class has
-- no row at all (it is not a current member), so it is covered by nothing.
CREATE OR REPLACE VIEW drugref.lab_effect_class_no_cover AS
SELECT r.curated_lab_effect_id,
       r.subject_class_uuid AS class_uuid,
       r.analyte_code,
       m.moiety_uuid,
       -- LEFT JOIN + COALESCE: no snapshot row means covered = false (fail closed).
       COALESCE(m.moiety_uuid = ANY (s.members), false) AS covered
FROM   drugref.curated_lab_effect r
JOIN   drugref.lab_effect_class_member m ON m.class_uuid = r.subject_class_uuid
LEFT   JOIN drugref.curated_lab_effect_reach s
       ON s.curated_lab_effect_id = r.curated_lab_effect_id
WHERE  r.superseded_by IS NULL
  AND  r.subject_kind = 'class'
  AND  r.verdict = 'does_not_hold';

COMMENT ON VIEW drugref.lab_effect_class_no_cover IS
    'One row per (live class does_not_hold ruling, any co-medication; CURRENT member '
    'of its class) (#321). covered = the member is in the ruling''s reach snapshot '
    '(curated_lab_effect_reach.members), i.e. it was previewed when the ruling was made. '
    'covered = false marks a member that joined later; a ruling with no snapshot row '
    'covers nobody (fail closed). A member that left has no row. THE ONE HOME of the '
    'snapshot cover rule: lab_effect_role_ruled_out reads it.';

-- ============================================================================
-- 2. lab_effect_role_ruled_out_by_ruling -- RULING grain
-- ============================================================================
-- Every live, co-medication-free does_not_hold (drug or class), listed once per query
-- direction it speaks to: 'unspecified' speaks to both high and low, as in lab_effect.
-- These are the only rulings that can count toward "no effect": "not with drug B"
-- (a co-medication) is not "no effect" (lab-effects design 12.2), and withdrawn,
-- holds and cannot_establish rule nothing out.
CREATE OR REPLACE VIEW drugref.lab_effect_role_ruled_out_by_ruling AS
SELECT r.curated_lab_effect_id,
       r.subject_kind,
       r.subject_uuid,
       r.analyte_code,
       qd.query_direction,
       r.role
FROM   drugref.curated_lab_effect r
CROSS  JOIN LATERAL unnest(CASE WHEN r.direction = 'unspecified'
                                THEN ARRAY['high', 'low']
                                ELSE ARRAY[r.direction] END) AS qd(query_direction)
WHERE  r.superseded_by IS NULL
  AND  r.verdict = 'does_not_hold'
  AND  r.co_medication_kind = 'none';

COMMENT ON VIEW drugref.lab_effect_role_ruled_out_by_ruling IS
    'RULING grain (#321): one row per (live does_not_hold with no co-medication, query '
    'direction high/low it speaks to; unspecified is listed under both). Which rulings '
    'rule a role out, before asking which drugs they cover: a class''s rows here are '
    '"where the class stands". Read lab_effect_role_ruled_out for the drugs.';

-- ============================================================================
-- 3. lab_effect_role_ruled_out -- DRUG grain
-- ============================================================================
-- The rows of section 2, per drug they cover:
--   - a drug's own ruling covers that drug (via_class_uuid NULL);
--   - a class ruling covers the members lab_effect_class_no_cover marks covered
--     (via_class_uuid = the class).
-- One row per (drug, analyte, query direction, role, ruling): two rulings (the drug's
-- own and a class's, or two classes') may rule out the same role for one drug, and
-- both are listed so a preview can name where each role came from.
CREATE OR REPLACE VIEW drugref.lab_effect_role_ruled_out AS
SELECT b.subject_uuid AS moiety_uuid,
       b.analyte_code,
       b.query_direction,
       b.role,
       b.curated_lab_effect_id,
       NULL::uuid AS via_class_uuid
FROM   drugref.lab_effect_role_ruled_out_by_ruling b
WHERE  b.subject_kind = 'moiety'
UNION ALL
SELECT c.moiety_uuid,
       b.analyte_code,
       b.query_direction,
       b.role,
       b.curated_lab_effect_id,
       b.subject_uuid
FROM   drugref.lab_effect_role_ruled_out_by_ruling b
JOIN   drugref.lab_effect_class_no_cover c
       ON c.curated_lab_effect_id = b.curated_lab_effect_id
WHERE  b.subject_kind = 'class'
  AND  c.covered;

COMMENT ON VIEW drugref.lab_effect_role_ruled_out IS
    'DRUG grain (#321): one row per (drug, analyte, query direction high/low, role, '
    'ruling) for which a live co-medication-free does_not_hold rules that role out for '
    'that drug: its own ruling (via_class_uuid NULL) or a class ruling whose snapshot '
    'covers it and of which it is still a member (via_class_uuid = the class; see '
    'lab_effect_class_no_cover). lab_effect_coverage''s ruled_out_roles is built from '
    'this view.';

-- ============================================================================
-- 4. lab_effect_coverage -- replaced: built on the drug grain, one column added
-- ============================================================================
-- Columns and state order exactly as db/092 (CREATE OR REPLACE may only append a
-- column), with one new column at the end:
--   all_roles_ruled_out -- all four roles are ruled out for this drug, analyte and
--                          direction (lab_effect_role_ruled_out). The ruled_no_effect
--                          state reads it. It can be TRUE under `stated` or
--                          `cannot_establish` too: such a drug would read "no effect"
--                          as soon as the statement or ruling masking it went away, so
--                          the reviewer service previews and guards on this column,
--                          not on the state.
-- States, the first that applies wins (unchanged from db/092):
--   stated, cannot_establish, ruled_no_effect, examined_nothing_found, not_examined.
CREATE OR REPLACE VIEW drugref.lab_effect_coverage AS
WITH examined AS (
    SELECT moiety_uuid, count(DISTINCT set_id) AS label_count
    FROM   drugref.spl_lab_label_subject
    WHERE  moiety_uuid IS NOT NULL
    GROUP  BY moiety_uuid
), ruled_out AS (
    -- The roles ruled out per (drug, analyte, direction), in the fixed role order,
    -- aggregated ONCE (not per output row: see the header's "cost").
    SELECT moiety_uuid, analyte_code, query_direction,
           array_agg(role ORDER BY array_position(
               ARRAY['causes', 'more_dangerous', 'monitoring', 'interferes'],
               role)) AS ruled_out_roles,
           -- THE ONE HOME of "four means all": the four roles are the CHECK's four
           -- (db/090) and the rows are DISTINCT, so four rows means all four. The
           -- state's ruled_no_effect arm and the all_roles_ruled_out column read this.
           count(*) = 4 AS all_four
    FROM   (SELECT DISTINCT moiety_uuid, analyte_code, query_direction, role
            FROM   drugref.lab_effect_role_ruled_out) o
    GROUP  BY moiety_uuid, analyte_code, query_direction
)
SELECT m.moiety_uuid,
       an.analyte_code,
       d.direction,
       CASE
         WHEN EXISTS (SELECT 1 FROM drugref.lab_effect le
                      WHERE  le.subject_kind = 'moiety'
                        AND  le.subject_uuid = m.moiety_uuid
                        AND  le.analyte_code = an.analyte_code
                        AND  le.query_direction = d.direction)
           THEN 'stated'
         -- Before ruled_no_effect: a drug-specific "the sources do not settle it"
         -- is never overruled by a class-level "no".
         WHEN EXISTS (SELECT 1 FROM drugref.curated_lab_effect x
                      WHERE  x.superseded_by IS NULL
                        AND  x.verdict = 'cannot_establish'
                        AND  x.subject_kind = 'moiety' AND x.subject_uuid = m.moiety_uuid
                        AND  x.analyte_code = an.analyte_code
                        AND  x.direction IN (d.direction, 'unspecified'))
           THEN 'cannot_establish'
         WHEN ro.all_four THEN 'ruled_no_effect'
         WHEN e.moiety_uuid IS NOT NULL THEN 'examined_nothing_found'
         ELSE 'not_examined'
       END AS state,
       COALESCE(ro.ruled_out_roles, ARRAY[]::text[]) AS ruled_out_roles,
       COALESCE(e.label_count, 0) AS label_count,
       -- No ruled_out row (nothing ruled out) means false, never NULL.
       COALESCE(ro.all_four, false) AS all_roles_ruled_out
FROM   drugref.substance_moiety m
CROSS  JOIN drugref.lab_analyte an
CROSS  JOIN (VALUES ('high'), ('low')) AS d(direction)
LEFT   JOIN examined e ON e.moiety_uuid = m.moiety_uuid
LEFT   JOIN ruled_out ro
       ON  ro.moiety_uuid = m.moiety_uuid
       AND ro.analyte_code = an.analyte_code
       AND ro.query_direction = d.direction;

COMMENT ON VIEW drugref.lab_effect_coverage IS
    'THE COVERAGE VIEW (#294, #321): one row per (drug, analyte, direction high/low) '
    'with one state -- stated, cannot_establish, ruled_no_effect, '
    'examined_nothing_found, not_examined (first that applies). ONLY ruled_no_effect '
    'means "no effect", and it needs a co-medication-free does_not_hold for ALL FOUR '
    'roles (all_roles_ruled_out), each the drug''s own or a class''s that COVERS it: a '
    'class "no" covers only the members in its reach snapshot that are still members '
    '(lab_effect_class_no_cover). ruled_out_roles lists the roles ruled out so far '
    '(lab_effect_role_ruled_out names the ruling behind each). all_roles_ruled_out can '
    'be true under stated or cannot_establish (masked). examined_nothing_found (a label '
    'was read and did not mention it) and not_examined are UNAVAILABLE CONTEXT, NEVER '
    'REASSURANCE. label_count = distinct labels read for the drug. Query it filtered by '
    'drug: it spans the whole registry.';
