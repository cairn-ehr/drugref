//! Live (`#[ignore]`) tests of a ruling write that loses a race at COMMIT (#322).
//!
//! The service serialises its own writes with `lock_target`, but the Python CLI takes no
//! such lock. On a key with no live ruling, both can read "nothing is live" and insert;
//! the second COMMIT then fails in the database's deferred single-live trigger. Each race
//! test runs the real write while a rival (standing in for the CLI) holds the table, so
//! the write has already read "nothing is live" when the rival's row lands. The last race
//! test is the second race: a rival revises a live ruling first, and the write fails at
//! its supersede rather than at COMMIT. The final two tests pin that any other commit
//! failure stays a 500.

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CreateLabEffectRulingRequest, CreateReviewDecisionRequest,
    EvidenceGrade, LabEffectDirection, LabEffectRole, LabEffectVerdict, ReviewDecision, ReviewKind,
    Severity,
};
use sqlx::{
    postgres::{PgConnectOptions, PgPoolOptions},
    PgPool, Postgres, Transaction,
};
use uuid::Uuid;

use crate::{
    class_lab_effect_write::create_class,
    class_lab_effect_write_tests::holds,
    decisions, lab_effect_write,
    live_class_seed::{insert_ruling, seed_class},
    live_graded_seed::seed_gui_moiety_ruling,
    live_lab_seed::seed_lab_effect_pair,
    AppError,
};

use super::commit_ruling;

/// A two-connection pool whose sessions all carry one `application_name` unique to this
/// test, so `commit_once_awaited` can tell the write under test from any other session.
pub(crate) async fn live_pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    let options: PgConnectOptions = url.parse().expect("database url");
    let options = options.application_name(&format!("race-{}", Uuid::new_v4()));
    PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .expect("live test database")
}

/// Start the rival's transaction and take a lock on `table` that lets everyone else read
/// it but makes their INSERT wait until the rival commits.
pub(crate) async fn rival_on(pool: &PgPool, table: &str) -> Transaction<'static, Postgres> {
    let mut rival = pool.begin().await.expect("rival transaction");
    sqlx::query(&format!("LOCK TABLE {table} IN SHARE ROW EXCLUSIVE MODE"))
        .execute(&mut *rival)
        .await
        .expect("rival lock");
    rival
}

/// A one-session pool on the live test database, apart from every session a test
/// watches: each statement on it runs in its own autocommit transaction, so it reads the
/// lock table and `pg_stat_activity` as they are at that moment.
async fn observer_pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("observer pool")
}

/// Poll until exactly `count` sessions named `app` wait (not yet granted) for a lock that
/// `lock` describes, about 10 s at most. `lock` is an SQL condition on `pg_locks l`, taken
/// from a test's own constants (never from input). Ask on `observer`, a pool apart from
/// the sessions watched, NEVER inside one of their transactions: PostgreSQL reads
/// `pg_stat_activity` once per transaction, so a session that connected after the first
/// poll would never be seen there and the test would fail or pass by timing.
pub(crate) async fn until_waiting(observer: &PgPool, app: &str, lock: &str, count: i64) {
    let sql = format!(
        "SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid) \
         WHERE NOT l.granted AND a.application_name = $1 AND ({lock})"
    );
    for _ in 0..200 {
        let waiting: i64 = sqlx::query_scalar(&sql)
            .bind(app)
            .fetch_one(observer)
            .await
            .expect("lock waiters");
        if waiting == count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{count} session(s) of {app} never waited for a lock where {lock}");
}

/// Commit the rival once the write under test is waiting for `table`, i.e. once it has
/// done its reads and stands at its INSERT. Only the pool's other session counts (same
/// `application_name`, not the rival's own pid), so another test's waiter cannot release
/// the rival early and let the write fail at its pre-check instead. The rival's
/// transaction only names its session; the waiting is watched from `observer_pool`
/// (see `until_waiting` for why never from inside the rival's transaction).
pub(crate) async fn commit_once_awaited(mut rival: Transaction<'static, Postgres>, table: &str) {
    let (app, pid): (String, i32) =
        sqlx::query_as("SELECT current_setting('application_name'), pg_backend_pid()")
            .fetch_one(&mut *rival)
            .await
            .expect("rival session");
    let lock = format!("l.relation = to_regclass('{table}') AND l.pid <> {pid}");
    until_waiting(&observer_pool().await, &app, &lock, 1).await;
    rival.commit().await.expect("rival commit");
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
        expected_no_effect_digest: None,
    };
    let mut rival = rival_on(&pool, TABLE).await;
    let subject = (None, Some(seed.moiety_uuid));
    insert_ruling(&mut *rival, subject, "potassium", "holds").await;
    let (result, ()) = tokio::join!(
        lab_effect_write::create(&pool, &input, "tester"),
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

/// Only the single-live check's refusal is a stale form. Any other deferred failure at
/// COMMIT stays a 500, even one whose message (not context) names that check.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_other_commit_failure_stays_internal() {
    let pool = live_pool().await;
    let mut transaction = pool.begin().await.expect("transaction");
    for sql in [
        "CREATE TEMP TABLE commit_probe (id int)",
        "CREATE FUNCTION pg_temp.refuse_probe() RETURNS trigger LANGUAGE plpgsql AS \
         $$BEGIN RAISE EXCEPTION 'forbid_multiple_live_assertions lookalike'; END$$",
        "CREATE CONSTRAINT TRIGGER commit_probe_refuse AFTER INSERT ON commit_probe \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION pg_temp.refuse_probe()",
        "INSERT INTO commit_probe VALUES (1)",
    ] {
        sqlx::query(sql)
            .execute(&mut *transaction)
            .await
            .expect("probe setup");
    }
    let error = commit_ruling(transaction, "stale")
        .await
        .expect_err("the probe trigger refuses the COMMIT");
    assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_ne!(error.code(), Some(ApiErrorCode::StaleForm));
}

/// Since `db/100` the single-live check waits for a rival's COMMIT, so it can also fail
/// WITHOUT having refused anything (a timeout, a deadlock, a cancelled statement). The
/// error's context names the check all the same, but nothing was found stale: a 500.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_commit_that_fails_waiting_for_a_rival_stays_internal() {
    let pool = live_pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut rival = pool.begin().await.expect("rival transaction");
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('drugref.single_live.curated_lab_effect', 0))",
    )
    .execute(&mut *rival)
    .await
    .expect("rival lock");
    let mut transaction = pool.begin().await.expect("transaction");
    let subject = (None, Some(seed.moiety_uuid));
    insert_ruling(&mut *transaction, subject, "potassium", "holds").await;
    // Set after the INSERT, so only the COMMIT's wait can time out: another test may
    // hold the table.
    sqlx::query("SET LOCAL lock_timeout = '100ms'")
        .execute(&mut *transaction)
        .await
        .expect("lock timeout");
    let error = commit_ruling(transaction, "stale")
        .await
        .expect_err("the wait for the rival times out");
    assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_ne!(error.code(), Some(ApiErrorCode::StaleForm));
}
