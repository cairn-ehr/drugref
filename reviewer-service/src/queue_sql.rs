//! The review-queue SQL projection, kept apart from `queue.rs` for size.

/// Materialised queue projection shared by totals, filters, and the requested page.
///
/// All three item CTEs (interaction, condition, lab effect) read candidate or gap
/// views. This query enriches them with the source/release rows that produced each
/// candidate, then materialises the union once so the page, totals and available
/// filters describe one database snapshot.
pub(crate) const REVIEW_QUEUE_SQL: &str = r#"
WITH interaction_items AS (
    SELECT 'interaction_rule'::text AS kind,
           rr.subject_moiety_uuid AS subject_uuid,
           rr.object_class_uuid AS object_uuid,
           sm.display_name AS subject_name,
           sc.class_name AS object_name,
           NULL::text AS object_code,
           NULL::text AS strongest_section,
           ARRAY[rr.relationship]::text[] AS relationships,
           array_agg(DISTINCT rr.source ORDER BY rr.source) AS candidate_sources,
           array_agg(DISTINCT r.upstream_release ORDER BY r.upstream_release) AS upstream_releases,
           max(CASE
                 WHEN rr.expands_descendants
                  AND coalesce(policy.decision, 'allow') <> 'deny'
                 THEN rr.subtree_partner_count
                 ELSE rr.direct_partner_count
               END)::bigint AS impact_count
    -- ci_rule_partner_reach is the one database definition of a rule's direct and
    -- subtree reach. Reading those counts avoids expanding every candidate pair just
    -- to count it again for the queue; the authoritative gap view uses the same
    -- policy choice by counting the pair-level ddi_candidate_pair projection.
    FROM drugref.ci_rule_partner_reach rr
    JOIN drugref.substance_moiety sm
      ON sm.moiety_uuid = rr.subject_moiety_uuid
    JOIN drugref.substance_class sc
      ON sc.class_uuid = rr.object_class_uuid
    JOIN drugref.ingest_run r ON r.ingest_run_id = rr.ingest_run
    LEFT JOIN drugref.class_expansion_policy_current policy
      ON policy.source = sc.source
     AND policy.source_code = sc.source_code
    WHERE NOT EXISTS (
        SELECT 1
        FROM drugref.curated_interaction curated
        WHERE curated.subject_moiety_uuid = rr.subject_moiety_uuid
          AND curated.object_class_uuid = rr.object_class_uuid
          AND curated.relationship = rr.relationship
          AND curated.superseded_by IS NULL
    )
    GROUP BY rr.subject_moiety_uuid, rr.object_class_uuid, sm.display_name,
             sc.class_name, rr.relationship
    -- A rule reaching no partner belongs to the separate population/dead-policy
    -- queues, exactly as gap_uncurated_interaction_rule specifies.
    HAVING max(CASE
                 WHEN rr.expands_descendants
                  AND coalesce(policy.decision, 'allow') <> 'deny'
                 THEN rr.subtree_partner_count
                 ELSE rr.direct_partner_count
               END) > 0
),
condition_provenance AS (
    SELECT subject_moiety_uuid AS subject_uuid,
           object_condition_uuid AS object_uuid,
           relationship, source, ingest_run
    FROM drugref.moiety_condition_contraindication
    UNION ALL
    SELECT subject_moiety_uuid, object_condition_uuid, relationship, source, ingest_run
    FROM drugref.moiety_condition_indication
),
condition_items AS (
    SELECT 'condition_contradiction'::text AS kind,
           g.subject_moiety AS subject_uuid,
           g.object_condition AS object_uuid,
           g.display_name AS subject_name,
           g.condition_name AS object_name,
           NULL::text AS object_code,
           NULL::text AS strongest_section,
           array_agg(DISTINCT p.relationship ORDER BY p.relationship) AS relationships,
           array_agg(DISTINCT p.source ORDER BY p.source) AS candidate_sources,
           array_agg(DISTINCT r.upstream_release ORDER BY r.upstream_release) AS upstream_releases,
           1::bigint AS impact_count -- one stable drug-condition pair
    FROM drugref.gap_uncurated_condition_contradiction g
    JOIN condition_provenance p
      ON p.subject_uuid = g.subject_moiety
     AND p.object_uuid = g.object_condition
    JOIN drugref.ingest_run r ON r.ingest_run_id = p.ingest_run
    GROUP BY g.subject_moiety, g.object_condition, g.display_name, g.condition_name
),
lab_effect_items AS (
    -- One row per (drug, analyte) worklist pair. The analyte is a code, not a UUID, so
    -- object_uuid is NULL and object_code carries it. Roles come from the same open
    -- statements the worklist view reads; releases from the readings' ingest runs.
    SELECT 'lab_effect'::text AS kind,
           g.moiety_uuid AS subject_uuid,
           NULL::uuid AS object_uuid,
           sm.display_name AS subject_name,
           la.display_name AS object_name,
           g.analyte_code AS object_code,
           sec.section AS strongest_section,
           (SELECT array_agg(DISTINCT st.role_read ORDER BY st.role_read)
            FROM drugref.lab_effect_open_label_statement st
            WHERE st.subject_moiety = g.moiety_uuid
              AND st.analyte_code = g.analyte_code) AS relationships,
           ARRAY['SPL_LAB']::text[] AS candidate_sources,
           (SELECT array_agg(DISTINCT r.upstream_release ORDER BY r.upstream_release)
            FROM drugref.lab_effect_label_evidence ev
            JOIN drugref.ingest_run r ON r.ingest_run_id = ev.ingest_run
            WHERE ev.subject_moiety = g.moiety_uuid
              AND ev.analyte_code = g.analyte_code
              AND ev.role_read <> 'not_an_effect') AS upstream_releases,
           g.label_count::bigint AS impact_count
    FROM drugref.gap_unconfirmed_label_lab_effect g
    JOIN drugref.substance_moiety sm ON sm.moiety_uuid = g.moiety_uuid
    JOIN drugref.lab_analyte la ON la.analyte_code = g.analyte_code
    -- section_rank is UNIQUE (db/089), so the strongest rank names one section.
    JOIN drugref.lab_effect_section sec ON sec.section_rank = g.section_rank
),
reviewed_pair_count AS MATERIALIZED (
    -- Preserve curated_ddi_pair's row count without expanding its pair-level UNION.
    -- Both reach views count the exact effective pairs for one candidate-source rule;
    -- joining only live, applying judgements reproduces the two read-path grains.
    SELECT coalesce(sum(pair_count), 0)::bigint AS reviewed_pairs
    FROM (
        SELECT sum(CASE
                     WHEN rr.expands_descendants
                      AND coalesce(policy.decision, 'allow') <> 'deny'
                     THEN rr.subtree_partner_count
                     ELSE rr.direct_partner_count
                   END)::bigint AS pair_count
        FROM drugref.ci_rule_partner_reach rr
        JOIN drugref.substance_class sc
          ON sc.class_uuid = rr.object_class_uuid
        LEFT JOIN drugref.class_expansion_policy_current policy
          ON policy.source = sc.source
         AND policy.source_code = sc.source_code
        JOIN drugref.curated_interaction curated
          ON curated.subject_moiety_uuid = rr.subject_moiety_uuid
         AND curated.object_class_uuid = rr.object_class_uuid
         AND curated.relationship = rr.relationship
         AND curated.superseded_by IS NULL
         AND curated.applies

        UNION ALL

        SELECT sum(reach.max_pair_count)::bigint AS pair_count
        FROM drugref.class_pair_rule_reach reach
        JOIN drugref.curated_class_interaction curated
          ON curated.subject_class_uuid = reach.subject_class_uuid
         AND curated.object_class_uuid = reach.object_class_uuid
         AND curated.relationship = reach.relationship
         AND curated.superseded_by IS NULL
         AND curated.applies
    ) pair_counts
),
base AS MATERIALIZED (
    SELECT * FROM interaction_items
    UNION ALL
    SELECT * FROM condition_items
    UNION ALL
    SELECT * FROM lab_effect_items
),
filtered AS (
    SELECT *
    FROM base
    WHERE ($1::text IS NULL OR kind = $1)
      AND ($2::text IS NULL OR $2 = ANY(candidate_sources))
      AND ($3::text IS NULL OR $3 = ANY(relationships))
      AND ($4::text IS NULL OR strpos(
            lower(subject_name || ' ' || object_name || ' ' || coalesce(object_code, '') || ' ' || array_to_string(relationships, ' ')),
            lower($4)
          ) > 0)
),
metadata AS (
    SELECT transaction_timestamp() AS generated_at,
           count(*) FILTER (WHERE kind = 'interaction_rule')::bigint AS interaction_rules,
           count(*) FILTER (WHERE kind = 'condition_contradiction')::bigint AS condition_contradictions,
           count(*) FILTER (WHERE kind = 'lab_effect')::bigint AS lab_effects,
           (SELECT reviewed_pairs FROM reviewed_pair_count) AS reviewed_pairs,
           coalesce(array_agg(DISTINCT kind ORDER BY kind), ARRAY[]::text[]) AS kinds,
           coalesce((
               SELECT array_agg(DISTINCT source ORDER BY source)
               FROM base b CROSS JOIN LATERAL unnest(b.candidate_sources) AS source
           ), ARRAY[]::text[]) AS sources,
           coalesce((
               SELECT array_agg(DISTINCT relationship ORDER BY relationship)
               FROM base b CROSS JOIN LATERAL unnest(b.relationships) AS relationship
           ), ARRAY[]::text[]) AS filter_relationships,
           (SELECT count(*)::bigint FROM filtered) AS total_items
    FROM base
),
page_rows AS (
    SELECT *
    FROM filtered
    ORDER BY impact_count DESC, lower(subject_name), lower(object_name),
             subject_uuid, object_uuid, relationships
    LIMIT $5 OFFSET $6
)
SELECT m.generated_at, m.interaction_rules, m.condition_contradictions,
       m.lab_effects, m.reviewed_pairs, m.kinds, m.sources, m.filter_relationships, m.total_items,
       p.kind, p.subject_uuid, p.object_uuid, p.subject_name, p.object_name, p.object_code,
       p.strongest_section, p.relationships, p.candidate_sources, p.upstream_releases, p.impact_count
FROM metadata m
LEFT JOIN page_rows p ON true
ORDER BY p.impact_count DESC NULLS LAST, lower(p.subject_name), lower(p.object_name),
         p.subject_uuid, p.object_uuid, p.relationships
"#;
