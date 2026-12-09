//! Live (`#[ignore]`) tests of the decision write path, moved out of `decisions.rs`
//! to keep that module under the ~500-line cap (#331).

use ed25519_dalek::{Signer, SigningKey};
use reviewer_domain::{
    ApiErrorCode, CreateReviewDecisionRequest, EnrolSigningKeyRequest, EvidenceGrade,
    PendingReviewSignature, ReviewDecision, ReviewDecisionRecord, ReviewKind, ReviewRecordQuery,
    ReviewSignatureQuery, Severity, SignatureStatus, SubmitReviewSignatureRequest,
};
use sha2::{Digest, Sha256};
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::Uuid;

use crate::decisions::{create, load};
use crate::signing::{challenge, pending, submit};
use crate::signing_core::encode_hex;
use crate::signing_keys::enrol_key;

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
    let stale = create(&pool, &first_input, "Stale Reviewer")
        .await
        .expect_err("a stale decision form is refused");
    assert_eq!(stale.code(), Some(ApiErrorCode::StaleForm));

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
            target_key: condition_target_key.clone(),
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
    sign_condition(&pool, condition_target_key, &condition).await;
}

/// A condition ruling signed through the GUI path verifies (#299): the pending list's
/// `condition_contradiction` arm and the history both find the signature, through the
/// condition payload columns. A wrong kind or column would read `bad_signature`.
async fn sign_condition(pool: &PgPool, target_key: String, record: &ReviewDecisionRecord) {
    let reviewer_uuid = Uuid::new_v4();
    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(reviewer_uuid)
        .bind(format!("t{}", reviewer_uuid.simple()))
        .execute(pool)
        .await
        .expect("condition signing reviewer");
    sqlx::query(
        "INSERT INTO drugref.reviewer_profile \
         (reviewer_uuid, full_name, role, active, recorded_by) \
         VALUES ($1, 'Condition Signer', 'reviewer', true, $1)",
    )
    .bind(reviewer_uuid)
    .execute(pool)
    .await
    .expect("condition signing reviewer profile");
    let seed: [u8; 32] = Sha256::digest(reviewer_uuid.as_bytes()).into();
    let key = SigningKey::from_bytes(&seed);
    let enrolled = enrol_key(
        pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Condition Signer",
    )
    .await
    .expect("condition signing key");
    let revision_id = record.current_revision_id.expect("live condition revision");
    let is_pending = |items: Vec<PendingReviewSignature>| {
        items.iter().any(|item| {
            item.kind == ReviewKind::ConditionContradiction && item.revision_id == revision_id
        })
    };
    assert!(is_pending(pending(pool).await.expect("pending")));
    let query = ReviewSignatureQuery {
        kind: ReviewKind::ConditionContradiction,
        target_key: target_key.clone(),
        revision_id,
        key_fingerprint: enrolled.key_fingerprint,
    };
    let issued = challenge(pool, &query, reviewer_uuid)
        .await
        .expect("condition challenge");
    let payload = issued.canonical_payload().expect("condition payload");
    submit(
        pool,
        &SubmitReviewSignatureRequest {
            query,
            signed_at: issued.signed_at,
            payload_digest: issued.payload_digest,
            signature_hex: encode_hex(&key.sign(&payload).to_bytes()),
        },
        reviewer_uuid,
    )
    .await
    .expect("verified condition signature");
    assert!(!is_pending(
        pending(pool).await.expect("pending after signing")
    ));
    let history = load(
        pool,
        &ReviewRecordQuery {
            kind: ReviewKind::ConditionContradiction,
            target_key,
        },
    )
    .await
    .expect("signed condition history");
    assert_eq!(history.history[0].signature_status, SignatureStatus::Signed);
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
