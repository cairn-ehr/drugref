//! Live (`#[ignore]`) tests of the decision write path, moved out of `decisions.rs`
//! to keep that module under the ~500-line cap (#331).

use reviewer_domain::{
    CreateReviewDecisionRequest, EvidenceGrade, ReviewDecision, ReviewKind, ReviewRecordQuery,
    Severity,
};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use crate::decisions::{create, load};

/// Exercise initial write, correction, history, and stale-form refusal in PostgreSQL.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_decision_revision_round_trip() {
    let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("review decision test database");
    let subject_uuid = Uuid::new_v4();
    let object_uuid = Uuid::new_v4();
    let question_uuid = Uuid::new_v4();
    let target_key = format!("MOIETY:{subject_uuid}/CLASS:{object_uuid}/CI_AXIS:CI_MoA");
    let release = format!("review-decision-test-{question_uuid}");
    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run \
         (source, upstream_release, source_checksum, writer) \
         VALUES ('MED-RT', $1, 'deadbeef', 'medrt_run') \
         RETURNING ingest_run_id",
    )
    .bind(&release)
    .fetch_one(&pool)
    .await
    .expect("test ingest run");
    sqlx::query(
        "INSERT INTO drugref.substance_moiety \
         (moiety_uuid, display_name, first_seen_ingest) VALUES ($1, 'Test moiety', $2)",
    )
    .bind(subject_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test moiety");
    sqlx::query(
        "INSERT INTO drugref.substance_class \
         (class_uuid, source, source_code, class_name, concept_type, first_seen_ingest) \
         VALUES ($1, 'MED-RT', $2, 'Test class', 'MoA', $3)",
    )
    .bind(object_uuid)
    .bind(format!("N{}", object_uuid.simple()))
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test class");
    sqlx::query(
        "INSERT INTO drugref.class_contraindication \
         (subject_moiety_uuid, object_class_uuid, relationship, source, ingest_run) \
         VALUES ($1, $2, 'CI_MoA', 'MED-RT', $3)",
    )
    .bind(subject_uuid)
    .bind(object_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test candidate");
    sqlx::query(
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) VALUES ($1, 'uncurated_interaction_rule', $2, \
          'Test decision?', $3, $3)",
    )
    .bind(question_uuid)
    .bind(&target_key)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test question");

    let first_input = CreateReviewDecisionRequest {
        kind: ReviewKind::InteractionRule,
        target_key: target_key.clone(),
        decision: ReviewDecision::Applies,
        severity: Some(Severity::Major),
        mechanism: Some("Test mechanism".into()),
        management: Some("Avoid combination".into()),
        evidence_grade: Some(EvidenceGrade::Probable),
        expected_revision_id: None,
    };
    let first = create(&pool, &first_input, "Test Reviewer")
        .await
        .expect("initial revision");
    assert_eq!(first.history.len(), 1);
    assert_eq!(first.history[0].reviewed_against, release);
    let first_id = first.current_revision_id.expect("live first revision");

    let correction = CreateReviewDecisionRequest {
        severity: Some(Severity::Moderate),
        expected_revision_id: Some(first_id),
        ..first_input.clone()
    };
    let second = create(&pool, &correction, "Test Reviewer")
        .await
        .expect("corrected revision");
    assert_eq!(second.history.len(), 2);
    assert_eq!(second.history[0].superseded_by, second.current_revision_id);
    assert!(create(&pool, &first_input, "Stale Reviewer").await.is_err());

    let loaded = load(
        &pool,
        &ReviewRecordQuery {
            kind: ReviewKind::InteractionRule,
            target_key,
        },
    )
    .await
    .expect("decision history");
    assert_eq!(loaded.history.len(), 2);

    let condition_uuid = Uuid::new_v4();
    let condition_question_uuid = Uuid::new_v4();
    let condition_target_key = format!("MOIETY:{subject_uuid}/CONDITION:{condition_uuid}");
    sqlx::query(
        "INSERT INTO drugref.condition \
         (condition_uuid, source, source_code, name, record_kind, first_seen_ingest) \
         VALUES ($1, 'MeSH', $2, 'Test condition', 'DESCRIPTOR', $3)",
    )
    .bind(condition_uuid)
    .bind(format!("D{}", condition_uuid.simple()))
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test condition");
    sqlx::query(
        "INSERT INTO drugref.moiety_condition_contraindication \
         (subject_moiety_uuid, object_condition_uuid, relationship, source, ingest_run) \
         VALUES ($1, $2, 'CI_with', 'MED-RT', $3)",
    )
    .bind(subject_uuid)
    .bind(condition_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test condition contraindication");
    sqlx::query(
        "INSERT INTO drugref.moiety_condition_indication \
         (subject_moiety_uuid, object_condition_uuid, relationship, source, ingest_run) \
         VALUES ($1, $2, 'may_treat', 'MED-RT', $3)",
    )
    .bind(subject_uuid)
    .bind(condition_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test condition indication");
    sqlx::query(
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) VALUES ($1, 'uncurated_condition_contradiction', $2, \
          'Test condition decision?', $3, $3)",
    )
    .bind(condition_question_uuid)
    .bind(&condition_target_key)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test condition question");
    let condition = create(
        &pool,
        &CreateReviewDecisionRequest {
            kind: ReviewKind::ConditionContradiction,
            target_key: condition_target_key,
            decision: ReviewDecision::ContextDependent,
            severity: Some(Severity::Major),
            mechanism: Some("Clinical context changes the balance".into()),
            management: Some("Assess the current clinical state".into()),
            evidence_grade: Some(EvidenceGrade::Established),
            expected_revision_id: None,
        },
        "Test Reviewer",
    )
    .await
    .expect("condition revision");
    assert_eq!(condition.history.len(), 1);
    assert_eq!(
        condition.history[0].decision,
        ReviewDecision::ContextDependent
    );
}

/// A GUI ruling is observed at its own COMMIT by db/083's deferred trigger, with no
/// Python involved (#281, #279): the Rust write path inserts a moiety-grain ruling
/// and a `graded_pair_observation` row must exist once `create` returns.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_decision_is_observed_as_a_graded_pair() {
    let pool = crate::live_graded_seed::live_pool().await;
    let seeded = crate::live_graded_seed::seed_gui_moiety_ruling(&pool).await;
    let observed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM drugref.graded_pair_observation \
         WHERE rule_grain = 'moiety_rule' AND subject_key = $1 AND partner_moiety = $2",
    )
    .bind(seeded.subject)
    .bind(seeded.partner)
    .fetch_one(&pool)
    .await
    .expect("observation count");
    assert_eq!(observed, 1);
}
