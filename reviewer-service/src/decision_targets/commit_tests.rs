//! Live (`#[ignore]`) tests of a ruling write that loses a race at COMMIT (#322).
//!
//! The service serialises its own writes with `lock_target`, but the Python CLI takes no
//! such lock. On a key with no live ruling, both can read "nothing is live" and insert;
//! the second COMMIT then fails in the database's deferred single-live trigger. Each test
//! runs the real write while a rival (standing in for the CLI) holds the table, so the
//! write has already read "nothing is live" when the rival's row lands.

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CreateLabEffectRulingRequest, CreateReviewDecisionRequest,
    EvidenceGrade, LabEffectDirection, LabEffectRole, LabEffectVerdict, ReviewDecision, ReviewKind,
    Severity,
};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    class_lab_effect_write::create_class,
    class_lab_effect_write_tests::holds,
    decisions, lab_effects,
    live_class_seed::{insert_ruling, seed_class},
    live_graded_seed::{live_pool, seed_gui_moiety_ruling},
    live_lab_seed::seed_lab_effect_pair,
    AppError,
};

/// Start the rival's transaction and take a lock on `table` that lets everyone else read
/// it but makes their INSERT wait until the rival commits.
async fn rival_on(pool: &PgPool, table: &str) -> Transaction<'static, Postgres> {
    let mut rival = pool.begin().await.expect("rival transaction");
    sqlx::query(&format!("LOCK TABLE {table} IN SHARE ROW EXCLUSIVE MODE"))
        .execute(&mut *rival)
        .await
        .expect("rival lock");
    rival
}

/// Commit the rival once another session is waiting for `table`, i.e. once the write
/// under test has done its reads and stands at its INSERT. Polls on the rival's own
/// connection, because the test pool has only two.
async fn commit_once_awaited(mut rival: Transaction<'static, Postgres>, table: &str) {
    for _ in 0..200 {
        let awaited: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM pg_locks \
                            WHERE relation = to_regclass($1) AND NOT granted)",
        )
        .bind(table)
        .fetch_one(&mut *rival)
        .await
        .expect("lock state");
        if awaited {
            rival.commit().await.expect("rival commit");
            return;
        }
        sqlx::query("SELECT pg_sleep(0.05)")
            .execute(&mut *rival)
            .await
            .expect("poll pause");
    }
    panic!("the write under test never reached its INSERT on {table}");
}

/// The lost race is the stale-form 409 the GUI reloads on, not a 500.
fn assert_stale<T: std::fmt::Debug>(result: Result<T, AppError>) {
    let error = result.expect_err("the rival's row must refuse this write");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
}

#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_drug_ruling_that_loses_the_commit_race_is_stale() {
    const TABLE: &str = "drugref.curated_lab_effect";
    let pool = live_pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let input = CreateLabEffectRulingRequest {
        target_key: seed.target_key.clone(),
        direction: LabEffectDirection::High,
        role: LabEffectRole::Causes,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::Holds,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
    };
    let mut rival = rival_on(&pool, TABLE).await;
    let subject = (None, Some(seed.moiety_uuid));
    insert_ruling(&mut *rival, subject, "potassium", "holds").await;
    let (result, ()) = tokio::join!(
        lab_effects::create(&pool, &input, "tester"),
        commit_once_awaited(rival, TABLE)
    );
    assert_stale(result);
}

#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_ruling_that_loses_the_commit_race_is_stale() {
    const TABLE: &str = "drugref.curated_lab_effect";
    let pool = live_pool().await;
    let seed = seed_class(&pool).await;
    let input = holds(&pool, seed.class_uuid).await;
    let mut rival = rival_on(&pool, TABLE).await;
    let subject = (Some(seed.class_uuid), None);
    insert_ruling(&mut *rival, subject, "potassium", "holds").await;
    let (result, ()) = tokio::join!(
        create_class(&pool, &input, "tester"),
        commit_once_awaited(rival, TABLE)
    );
    assert_stale(result);
}

/// An `applies` / `major` decision on an interaction target.
fn decision(target_key: String, expected: Option<i64>) -> CreateReviewDecisionRequest {
    CreateReviewDecisionRequest {
        kind: ReviewKind::InteractionRule,
        target_key,
        decision: ReviewDecision::Applies,
        severity: Some(Severity::Major),
        mechanism: Some("Test mechanism".into()),
        management: Some("Avoid combination".into()),
        evidence_grade: Some(EvidenceGrade::Probable),
        expected_revision_id: expected,
    }
}

/// The rival's own decision on `subject` against `class`; returns its revision id.
async fn insert_decision(
    rival: &mut Transaction<'static, Postgres>,
    subject: Uuid,
    class: Uuid,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO drugref.curated_interaction \
         (subject_moiety_uuid, object_class_uuid, relationship, applies, severity, \
          mechanism, management, evidence_grade, source, reviewed_by, reviewed_against) \
         VALUES ($1, $2, 'CI_MoA', true, 'major', 'm', 'm', 'probable', 'DRUGREF', \
                 'rival', 'test-release') RETURNING curated_interaction_id",
    )
    .bind(subject)
    .bind(class)
    .fetch_one(&mut **rival)
    .await
    .expect("rival decision")
}

#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_decision_that_loses_the_commit_race_is_stale() {
    const TABLE: &str = "drugref.curated_interaction";
    let pool = live_pool().await;
    // The seed's own key already has a ruling, so register a second, unruled one: the
    // seeded class against the drug that is its second member.
    let seed = seed_gui_moiety_ruling(&pool).await;
    let (subject, class) = (seed.stayer, seed.object_class);
    let target_key = format!("MOIETY:{subject}/CLASS:{class}/CI_AXIS:CI_MoA");
    for sql in [
        "INSERT INTO drugref.class_contraindication \
         (subject_moiety_uuid, object_class_uuid, relationship, source, ingest_run) \
         SELECT $1, $2, 'CI_MoA', 'MED-RT', first_seen_ingest \
         FROM drugref.substance_moiety WHERE moiety_uuid = $1 AND $3 <> '' AND $4 IS NOT NULL",
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) \
         SELECT $4, 'uncurated_interaction_rule', $3, 'Race test?', first_seen_ingest, \
                first_seen_ingest \
         FROM drugref.substance_moiety WHERE moiety_uuid = $1 AND $2 IS NOT NULL",
    ] {
        sqlx::query(sql)
            .bind(subject)
            .bind(class)
            .bind(&target_key)
            .bind(Uuid::new_v4())
            .execute(&pool)
            .await
            .expect("second key");
    }
    let input = decision(target_key, None);
    let mut rival = rival_on(&pool, TABLE).await;
    insert_decision(&mut rival, subject, class).await;
    let (result, ()) = tokio::join!(
        decisions::create(&pool, &input, "tester"),
        commit_once_awaited(rival, TABLE)
    );
    assert_stale(result);
}

/// The same race on a key that HAS a live ruling: the rival revises it first, so the
/// service's own revision finds nothing left to supersede.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_decision_revised_by_a_rival_first_is_stale() {
    const TABLE: &str = "drugref.curated_interaction";
    let pool = live_pool().await;
    let seed = seed_gui_moiety_ruling(&pool).await;
    let (subject, class) = (seed.subject, seed.object_class);
    let live: i64 = sqlx::query_scalar(
        "SELECT curated_interaction_id FROM drugref.curated_interaction \
         WHERE subject_moiety_uuid = $1 AND superseded_by IS NULL",
    )
    .bind(subject)
    .fetch_one(&pool)
    .await
    .expect("seeded ruling");
    let target_key = format!("MOIETY:{subject}/CLASS:{class}/CI_AXIS:CI_MoA");
    let input = decision(target_key, Some(live));
    let mut rival = rival_on(&pool, TABLE).await;
    let revision = insert_decision(&mut rival, subject, class).await;
    sqlx::query(
        "UPDATE drugref.curated_interaction SET superseded_by = $1 \
         WHERE curated_interaction_id = $2",
    )
    .bind(revision)
    .bind(live)
    .execute(&mut *rival)
    .await
    .expect("rival supersede");
    let (result, ()) = tokio::join!(
        decisions::create(&pool, &input, "tester"),
        commit_once_awaited(rival, TABLE)
    );
    assert_stale(result);
}
