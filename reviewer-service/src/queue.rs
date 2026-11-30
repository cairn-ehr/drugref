//! Read-only projection of unresolved clinical gaps into paginated review targets.

use chrono::{DateTime, Utc};
use reviewer_domain::{
    Pagination, ReviewKind, ReviewQueueFilters, ReviewQueueItem, ReviewQueuePage,
    ReviewQueueSummary, ValidatedReviewQueueQuery,
};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::queue_sql::REVIEW_QUEUE_SQL;
use crate::AppError;

const EMPTY_ITEM_COUNT: i64 = 0;
const PARTIAL_PAGE_INCREMENT: i64 = 1;

/// One denormalised SQL result row containing snapshot metadata and an optional item.
#[derive(Clone, FromRow)]
struct QueueRow {
    generated_at: DateTime<Utc>,
    interaction_rules: i64,
    condition_contradictions: i64,
    lab_effects: i64,
    reviewed_pairs: i64,
    kinds: Vec<String>,
    sources: Vec<String>,
    filter_relationships: Vec<String>,
    total_items: i64,
    kind: Option<String>,
    subject_uuid: Option<Uuid>,
    object_uuid: Option<Uuid>,
    object_code: Option<String>,
    /// Lab effects only: the strongest label section among the pair's open readings.
    strongest_section: Option<String>,
    subject_name: Option<String>,
    object_name: Option<String>,
    relationships: Option<Vec<String>>,
    candidate_sources: Option<Vec<String>>,
    upstream_releases: Option<Vec<String>>,
    impact_count: Option<i64>,
}

/// Execute the queue projection and build its typed API response.
pub async fn load(
    pool: &PgPool,
    query: &ValidatedReviewQueueQuery,
) -> Result<ReviewQueuePage, AppError> {
    let mut connection = pool.acquire().await?;
    load_in(&mut connection, query).await
}

/// Load one queue page on a caller-owned connection (so a test can read the page and
/// the authoritative counts in one snapshot).
pub(crate) async fn load_in(
    connection: &mut PgConnection,
    query: &ValidatedReviewQueueQuery,
) -> Result<ReviewQueuePage, AppError> {
    // Class rulings answer no worklist question, so the queue never holds one.
    if query.kind == Some(ReviewKind::ClassLabEffect) {
        return Err(AppError::bad_request(
            "class_lab_effect is not a queue kind",
        ));
    }
    let rows = sqlx::query_as::<_, QueueRow>(REVIEW_QUEUE_SQL)
        .bind(query.kind.map(ReviewKind::as_str))
        .bind(query.source.as_deref())
        .bind(query.relationship.as_deref())
        .bind(query.search.as_deref())
        .bind(i64::from(query.page_size))
        .bind(query.offset())
        .fetch_all(connection)
        .await?;
    build_page(rows, query)
}

/// Convert denormalised SQL rows into one queue page and its snapshot metadata.
fn build_page(
    rows: Vec<QueueRow>,
    query: &ValidatedReviewQueueQuery,
) -> Result<ReviewQueuePage, AppError> {
    let first = rows
        .first()
        .cloned()
        .ok_or_else(|| AppError::internal("review queue query returned no metadata row"))?;
    let total_pages = page_count(first.total_items, query.page_size);
    let filters = ReviewQueueFilters {
        kinds: first
            .kinds
            .iter()
            .map(|value| parse_kind(value))
            .collect::<Result<_, _>>()?,
        sources: first.sources.clone(),
        relationships: first.filter_relationships.clone(),
    };
    let items = rows
        .into_iter()
        .filter(|row| row.kind.is_some())
        .map(build_item)
        .collect::<Result<_, _>>()?;

    Ok(ReviewQueuePage {
        generated_at: first.generated_at.to_rfc3339(),
        summary: ReviewQueueSummary {
            interaction_rules: first.interaction_rules,
            condition_contradictions: first.condition_contradictions,
            lab_effects: first.lab_effects,
            reviewed_pairs: first.reviewed_pairs,
        },
        filters,
        pagination: Pagination {
            page: query.page,
            page_size: query.page_size,
            total_items: first.total_items,
            total_pages,
        },
        items,
    })
}

/// Return the number of pages needed for a non-negative filtered record count.
fn page_count(total_items: i64, page_size: u16) -> u32 {
    let page_size = i64::from(page_size);
    let complete_pages = total_items / page_size;
    let partial_page = if total_items % page_size == EMPTY_ITEM_COUNT {
        EMPTY_ITEM_COUNT
    } else {
        PARTIAL_PAGE_INCREMENT
    };
    (complete_pages + partial_page) as u32
}

/// Convert one complete queue row into a stable, human-readable review target.
fn build_item(row: QueueRow) -> Result<ReviewQueueItem, AppError> {
    let kind = parse_kind(required(row.kind, "kind")?.as_str())?;
    let subject_uuid = required(row.subject_uuid, "subject UUID")?;
    let object_uuid = row.object_uuid;
    let object_code = row.object_code;
    let subject_name = required(row.subject_name, "subject name")?;
    let object_name = required(row.object_name, "object name")?;
    let relationships = required(row.relationships, "relationships")?;
    let candidate_sources = required(row.candidate_sources, "candidate sources")?;
    let upstream_releases = required(row.upstream_releases, "upstream releases")?;
    let impact_count = required(row.impact_count, "impact count")?;

    let (id, target_key, question, provenance) = match kind {
        ReviewKind::InteractionRule => {
            let object_uuid = required(object_uuid, "object UUID")?;
            let relationship = relationships
                .first()
                .ok_or_else(|| AppError::internal("interaction queue row has no relationship"))?;
            (
                format!("interaction-{subject_uuid}-{object_uuid}-{relationship}"),
                format!(
                    "MOIETY:{subject_uuid}/CLASS:{object_uuid}/CI_AXIS:{relationship}"
                ),
                format!(
                    "Does {subject_name} have a clinically actionable interaction with members of {object_name}?"
                ),
                format!(
                    "A source rule expanded through the Drugref class graph to {impact_count} candidate drug pairs."
                ),
            )
        }
        ReviewKind::ConditionContradiction => {
            let object_uuid = required(object_uuid, "object UUID")?;
            (
            format!("condition-{subject_uuid}-{object_uuid}"),
            format!("MOIETY:{subject_uuid}/CONDITION:{object_uuid}"),
            format!(
                "How should Drugref rule when {subject_name} is projected as both indicated and contraindicated for {object_name}?"
            ),
            "The same stable drug-condition pair is reached by indication and contraindication projections."
                .into(),
        )
        }
        // `parse_kind` never yields it: the queue SQL emits no class rows.
        ReviewKind::ClassLabEffect => {
            return Err(AppError::internal("class_lab_effect is not a queue kind"))
        }
        ReviewKind::LabEffect => {
            let code = required(object_code.as_deref(), "object code")?;
            let section = required(row.strongest_section, "strongest section")?.replace('_', " ");
            (
                format!("lab-effect-{subject_uuid}-{code}"),
                format!("LABEFFECT:{subject_uuid}:{code}"),
                format!(
                    "Do {subject_name}'s labels state an effect on {object_name}, and in which role?"
                ),
                format!(
                    "Machine-read from {impact_count} openFDA label(s), strongest in {section}; not confirmed."
                ),
            )
        }
    };

    Ok(ReviewQueueItem {
        id,
        target_key,
        kind,
        subject_uuid,
        object_uuid,
        object_code,
        subject_name,
        object_name,
        relationships,
        candidate_sources,
        upstream_releases,
        impact_count,
        question,
        provenance,
    })
}

/// Parse the closed database vocabulary for review target kinds.
fn parse_kind(value: &str) -> Result<ReviewKind, AppError> {
    match value {
        "interaction_rule" => Ok(ReviewKind::InteractionRule),
        "condition_contradiction" => Ok(ReviewKind::ConditionContradiction),
        "lab_effect" => Ok(ReviewKind::LabEffect),
        value => Err(AppError::internal(format!(
            "unknown review queue kind {value}"
        ))),
    }
}

/// Require one field that is optional only because metadata rows use a left join.
fn required<T>(value: Option<T>, label: &str) -> Result<T, AppError> {
    value.ok_or_else(|| AppError::internal(format!("review queue row has no {label}")))
}

#[cfg(test)]
mod tests {
    use super::{load, page_count, parse_kind};
    use reviewer_domain::{ReviewKind, ReviewQueueQuery};
    use sqlx::postgres::PgPoolOptions;

    const DEFAULT_PAGE_SIZE: usize = 25;
    const FILTERED_PAGE_SIZE: u16 = 5;

    /// Pin every review-kind spelling emitted by the database query.
    #[test]
    fn database_kind_values_are_exhaustive() {
        assert_eq!(
            parse_kind("interaction_rule").expect("interaction kind"),
            ReviewKind::InteractionRule
        );
        assert_eq!(
            parse_kind("condition_contradiction").expect("condition kind"),
            ReviewKind::ConditionContradiction
        );
        assert_eq!(
            parse_kind("lab_effect").expect("lab kind"),
            ReviewKind::LabEffect
        );
        assert!(parse_kind("future_kind").is_err());
        assert!(parse_kind("class_lab_effect").is_err());
    }

    /// Verify page-count arithmetic at empty, exact, and partial page boundaries.
    #[test]
    fn page_count_rounds_up_only_for_partial_pages() {
        assert_eq!(page_count(0, FILTERED_PAGE_SIZE), 0);
        assert_eq!(
            page_count(i64::from(FILTERED_PAGE_SIZE), FILTERED_PAGE_SIZE),
            1
        );
        assert_eq!(
            page_count(i64::from(FILTERED_PAGE_SIZE) + 1, FILTERED_PAGE_SIZE),
            2
        );
    }

    /// Exercise paging, filters, and metadata against an explicitly supplied live database.
    #[tokio::test]
    #[ignore = "requires a migrated Drugref PostgreSQL database"]
    async fn live_queue_query_reads_pages_filters_and_metadata() {
        let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
            .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("review queue test database");
        crate::live_queue_seed::seed_queue(
            &pool,
            DEFAULT_PAGE_SIZE as i32,
            i32::from(FILTERED_PAGE_SIZE),
        )
        .await;
        let query = ReviewQueueQuery::default()
            .validate()
            .expect("default queue query");
        // One REPEATABLE READ snapshot for the page and the counts, so tests seeding
        // concurrently cannot move the counts between the two reads.
        let mut snapshot = pool.begin().await.expect("snapshot");
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *snapshot)
            .await
            .expect("snapshot isolation");
        let page = super::load_in(&mut snapshot, &query)
            .await
            .expect("live review queue");

        // The queue deliberately uses ci_rule_partner_reach instead of enumerating
        // ddi_candidate_pair. Keep its row population pinned to the authoritative
        // gap views so a future policy/count rewrite cannot make the fast projection
        // quietly disagree with the registry that mints open questions.
        let authoritative_interactions: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM drugref.gap_uncurated_interaction_rule",
        )
        .fetch_one(&mut *snapshot)
        .await
        .expect("authoritative interaction gap count");
        let authoritative_conditions: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM drugref.gap_uncurated_condition_contradiction",
        )
        .fetch_one(&mut *snapshot)
        .await
        .expect("authoritative condition gap count");
        let authoritative_reviewed_pairs: i64 =
            sqlx::query_scalar("SELECT count(*)::bigint FROM drugref.curated_ddi_pair")
                .fetch_one(&mut *snapshot)
                .await
                .expect("authoritative reviewed pair count");

        snapshot.rollback().await.expect("end snapshot");

        assert!(page.summary.interaction_rules > 0);
        assert!(page.summary.condition_contradictions > 0);
        assert_eq!(page.summary.interaction_rules, authoritative_interactions);
        assert_eq!(
            page.summary.condition_contradictions,
            authoritative_conditions
        );
        assert_eq!(page.summary.reviewed_pairs, authoritative_reviewed_pairs);
        assert_eq!(page.items.len(), DEFAULT_PAGE_SIZE);
        assert!(page.filters.sources.iter().any(|source| source == "MED-RT"));
        assert!(page.items.iter().all(|item| !item.target_key.is_empty()));

        let conditions = ReviewQueueQuery {
            page_size: Some(FILTERED_PAGE_SIZE),
            kind: Some(ReviewKind::ConditionContradiction),
            ..Default::default()
        }
        .validate()
        .expect("condition filter");
        let page = load(&pool, &conditions)
            .await
            .expect("filtered condition queue");
        assert_eq!(page.items.len(), usize::from(FILTERED_PAGE_SIZE));
        assert_eq!(
            page.pagination.total_items,
            page.summary.condition_contradictions
        );
        assert!(page
            .items
            .iter()
            .all(|item| item.kind == ReviewKind::ConditionContradiction));
    }

    /// The lab-effect worklist surfaces as one queue row per (drug, analyte) pair, with
    /// the analyte as a code (not a UUID) and the roles read from the open statements.
    #[tokio::test]
    #[ignore = "requires a migrated Drugref PostgreSQL database"]
    async fn live_lab_effect_queue_rows() {
        let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
            .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("review queue test database");
        let seed = crate::live_lab_seed::seed_lab_effect_pair(&pool).await;
        let query = ReviewQueueQuery {
            kind: Some(ReviewKind::LabEffect),
            search: Some(seed.drug_name.clone()),
            ..Default::default()
        }
        .validate()
        .expect("lab-effect query");
        // One snapshot for the page and the authoritative count (see the test above).
        let mut snapshot = pool.begin().await.expect("snapshot");
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *snapshot)
            .await
            .expect("snapshot isolation");
        let page = super::load_in(&mut snapshot, &query)
            .await
            .expect("lab-effect queue");

        assert_eq!(page.items.len(), 1);
        let item = &page.items[0];
        assert_eq!(item.target_key, seed.target_key);
        assert_eq!(item.subject_uuid, seed.moiety_uuid);
        assert_eq!(item.object_uuid, None);
        assert_eq!(item.object_code.as_deref(), Some("potassium"));
        assert_eq!(item.candidate_sources, ["SPL_LAB"]);
        assert_eq!(item.impact_count, 1);
        // The strongest section is named in words, not as a bare rank.
        assert!(
            item.provenance.contains("strongest in warnings"),
            "{}",
            item.provenance
        );
        for role in ["causes", "more_dangerous", "not_read"] {
            assert!(item.relationships.iter().any(|r| r == role), "{role}");
        }
        let authoritative: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM drugref.gap_unconfirmed_label_lab_effect",
        )
        .fetch_one(&mut *snapshot)
        .await
        .expect("authoritative lab-effect count");
        snapshot.rollback().await.expect("end snapshot");
        assert_eq!(page.summary.lab_effects, authoritative);
        // Class rulings have no worklist question: filtering on that kind is a 400.
        let class_kind = ReviewQueueQuery {
            kind: Some(ReviewKind::ClassLabEffect),
            ..Default::default()
        }
        .validate()
        .expect("class query");
        let error = super::load(&pool, &class_kind)
            .await
            .expect_err("class kind");
        assert_eq!(error.status(), axum::http::StatusCode::BAD_REQUEST);
    }
}
