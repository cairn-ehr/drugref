//! Live (`#[ignore]`) tests for `lab_effects`: each seeds its own fresh pair.

use crate::lab_effect_rows::{insert_ruling, RulingSubject, RulingValues};
use crate::lab_effect_write::create;
use crate::lab_effects::{load, EVIDENCE_LIMIT};
use crate::live_lab_seed::{seed_extra_occurrences, seed_lab_effect_pair, LabSeed};
use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CreateLabEffectRulingRequest, LabEffectDirection, LabEffectRole,
    LabEffectVerdict, SignatureStatus,
};
use sqlx::{postgres::PgPoolOptions, PgPool};

/// Connect to the migrated live test database.
async fn pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("lab-effect test database")
}

/// A `holds` / `causes` / `high` ruling on the seeded pair, no co-medication.
fn request(seed: &LabSeed) -> CreateLabEffectRulingRequest {
    CreateLabEffectRulingRequest {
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
    }
}

/// The record lists the three seeded readings, the quote, the question and release.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_record_lists_readings_and_quotes() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let record = load(&pool, &seed.target_key).await.expect("record");
    assert_eq!(record.open_readings.len(), 3);
    assert!(record.rulings.is_empty());
    assert_eq!(record.question_uuid, seed.question_uuid);
    assert_eq!(
        record.next_reviewed_against.as_deref(),
        Some(seed.release.as_str())
    );
    assert_eq!(record.analyte_code, "potassium");
    // Every seeded reading sits in the label's `warnings` section.
    assert!(record
        .open_readings
        .iter()
        .all(|r| r.strongest_section == "warnings"));
    let causes = record
        .evidence
        .iter()
        .find(|e| e.role_read == "causes")
        .expect("causes evidence");
    assert_eq!(causes.quote_text.as_deref(), Some(seed.quote_text.as_str()));
    assert_eq!(causes.span_start_in_quote, Some(seed.quote_offset));
    assert_eq!(causes.span_length, 10);
}

/// A `holds` in another role closes the misread and not_read readings (view rule).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_holds_in_other_role_closes_misread_reading() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.role = LabEffectRole::MoreDangerous;
    let record = create(&pool, &input, "tester").await.expect("create");
    let roles: Vec<_> = record
        .open_readings
        .iter()
        .map(|r| r.role_read.as_str())
        .collect();
    assert_eq!(
        roles,
        ["more_dangerous"],
        "only the co-medication reading stays"
    );
    assert!(matches!(
        record.open_readings[0].co_medication,
        CoMedication::Moiety { uuid } if uuid == seed.co_medication_uuid
    ));
    assert_eq!(record.rulings.len(), 1);
    assert_eq!(
        record.rulings[0].signature_status,
        SignatureStatus::Unsigned
    );
}

/// A `does_not_hold` in another role leaves the `causes` reading open (it closes only
/// the `not_read` one), so the pair stays on the worklist.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn ruling_in_other_role_does_not_close_reading() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.role = LabEffectRole::Interferes;
    input.verdict = LabEffectVerdict::DoesNotHold;
    let record = create(&pool, &input, "tester").await.expect("create");
    assert!(record.open_readings.iter().any(|r| r.role_read == "causes"));
    let queue = crate::queue::load(
        &pool,
        &reviewer_domain::ReviewQueueQuery {
            kind: Some(reviewer_domain::ReviewKind::LabEffect),
            search: Some(seed.drug_name.clone()),
            ..Default::default()
        }
        .validate()
        .expect("query"),
    )
    .await
    .expect("queue");
    assert_eq!(queue.items.len(), 1);
}

/// The same request twice writes one row.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_ruling_is_idempotent() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let first = create(&pool, &request(&seed), "tester")
        .await
        .expect("first");
    let mut again = request(&seed);
    again.expected_revision_id = Some(first.rulings[0].revision_id);
    let second = create(&pool, &again, "tester").await.expect("second");
    assert_eq!(second.rulings.len(), 1);
    assert_eq!(second.rulings[0].revision_id, first.rulings[0].revision_id);
}

/// A stale form (expected none, but a live row exists) is a conflict; a changed
/// verdict with the right expectation supersedes.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_ruling_race_is_a_conflict() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let first = create(&pool, &request(&seed), "tester")
        .await
        .expect("first");
    let error = create(&pool, &request(&seed), "tester")
        .await
        .expect_err("stale");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert!(error
        .message()
        .contains("changed since this form was loaded"));
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
    let mut revise = request(&seed);
    revise.verdict = LabEffectVerdict::CannotEstablish;
    revise.expected_revision_id = Some(first.rulings[0].revision_id);
    let record = create(&pool, &revise, "tester").await.expect("revise");
    assert_eq!(record.rulings.len(), 2);
    assert_eq!(
        record
            .rulings
            .iter()
            .filter(|r| r.superseded_by.is_none())
            .count(),
        1
    );
}

/// A co-medication ruling finds its own live row again: revising it supersedes rather
/// than inserting a second live row (a 23505) or refusing as stale (a 409).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_co_medication_ruling_is_revisable() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.role = LabEffectRole::MoreDangerous;
    input.co_medication = CoMedication::Moiety {
        uuid: seed.co_medication_uuid,
    };
    let first = create(&pool, &input, "tester").await.expect("first");
    assert_eq!(first.rulings[0].co_medication, input.co_medication);
    input.verdict = LabEffectVerdict::CannotEstablish;
    input.expected_revision_id = Some(first.rulings[0].revision_id);
    let record = create(&pool, &input, "tester").await.expect("revise");
    assert_eq!(record.rulings.len(), 2);
    let live: Vec<_> = record
        .rulings
        .iter()
        .filter(|r| r.superseded_by.is_none())
        .collect();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].verdict, LabEffectVerdict::CannotEstablish);
}

/// A CHECK violation is a 400 naming the constraint, not a 500.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_check_violation_is_a_bad_request() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.method = Some("x".into());
    let target =
        reviewer_domain::LabEffectTarget::parse_target_key(&seed.target_key).expect("target");
    let mut tx = pool.begin().await.expect("tx");
    let subject = RulingSubject::Moiety(target.moiety_uuid);
    let values = RulingValues::of_drug(&input, &target.analyte_code);
    let error = insert_ruling(
        &mut tx,
        subject,
        &values,
        Some(seed.question_uuid),
        "t",
        "r",
        None,
    )
    .await
    .expect_err("check violation");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    assert!(error
        .message()
        .contains("curated_lab_effect_method_needs_interference"));
}

/// Evidence is capped at `EVIDENCE_LIMIT` rows and says so.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_evidence_is_bounded() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    seed_extra_occurrences(&pool, &seed, EVIDENCE_LIMIT as i32 + 5).await;
    let record = load(&pool, &seed.target_key).await.expect("record");
    assert_eq!(record.evidence.len() as i64, EVIDENCE_LIMIT);
    assert!(record.evidence_truncated);
}

/// With no readings left a new key is refused, but an existing ruling can be revised.
/// Leftover `not_an_effect` occurrences are no reading (the gap view's label_count rule),
/// so they must not keep a `reviewed_against` release alive.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_ruling_without_readings_is_refused() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let first = create(&pool, &request(&seed), "tester")
        .await
        .expect("first");
    sqlx::query(
        "UPDATE drugref.spl_lab_effect_occurrence \
         SET role_read = 'not_an_effect', role_rule = 'test.rule' WHERE ingest_run = $1",
    )
    .bind(seed.run_id)
    .execute(&pool)
    .await
    .expect("leave only not_an_effect occurrences");
    let left = load(&pool, &seed.target_key).await.expect("record");
    assert!(left.open_readings.is_empty());
    assert!(
        !left.evidence.is_empty(),
        "the not_an_effect occurrences stay"
    );
    assert_eq!(left.next_reviewed_against, None);
    let mut other = request(&seed);
    other.role = LabEffectRole::Monitoring;
    let error = create(&pool, &other, "tester")
        .await
        .expect_err("no readings");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert!(error.message().contains("no label readings left"));
    assert_eq!(error.code(), None);
    let mut revise = request(&seed);
    revise.verdict = LabEffectVerdict::CannotEstablish;
    revise.expected_revision_id = Some(first.rulings[0].revision_id);
    let record = create(&pool, &revise, "tester")
        .await
        .expect("revision still allowed");
    // The fallback path: the old live row's citation carries over.
    let live = record
        .rulings
        .iter()
        .find(|r| r.superseded_by.is_none())
        .expect("live");
    assert_eq!(live.reviewed_against, seed.release);
}

/// A co-medication naming no moiety is a 400 naming the foreign key, not a 500.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_unknown_co_medication_is_a_bad_request() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.co_medication = CoMedication::Moiety {
        uuid: uuid::Uuid::new_v4(),
    };
    let target =
        reviewer_domain::LabEffectTarget::parse_target_key(&seed.target_key).expect("target");
    let mut tx = pool.begin().await.expect("tx");
    let subject = RulingSubject::Moiety(target.moiety_uuid);
    let values = RulingValues::of_drug(&input, &target.analyte_code);
    let error = insert_ruling(
        &mut tx,
        subject,
        &values,
        Some(seed.question_uuid),
        "t",
        "r",
        None,
    )
    .await
    .expect_err("foreign key violation");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    assert!(error
        .message()
        .contains("curated_lab_effect_co_medication_moiety_uuid_fkey"));
}

/// db/096 (#302): a ruling filed under the wrong role is TAKEN BACK. The readings it
/// had answered are open again (a withdrawn row answers nothing), the withdrawal is
/// the live row on the key, and it waits for a signature like any other revision.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_withdrawing_a_drug_ruling_reopens_its_readings() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = request(&seed);
    input.role = LabEffectRole::MoreDangerous;
    let ruled = create(&pool, &input, "tester").await.expect("create");
    assert_eq!(
        ruled.open_readings.len(),
        1,
        "the holds closed two readings"
    );
    let ruled_id = ruled.rulings[0].revision_id;

    input.verdict = LabEffectVerdict::Withdrawn;
    input.expected_revision_id = Some(ruled_id);
    // db/097: a withdrawal states nothing, so the database refuses an onset on it even
    // from a caller that skipped the request's `validate()`.
    input.onset_min_days = Some(1);
    let error = create(&pool, &input, "tester")
        .await
        .expect_err("onset on a withdrawal");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    input.onset_min_days = None;
    let record = create(&pool, &input, "tester").await.expect("withdraw");
    assert_eq!(record.open_readings.len(), 3, "all three are open again");
    assert_eq!(record.rulings.len(), 2);
    assert_eq!(
        record.rulings[0].superseded_by,
        Some(record.rulings[1].revision_id)
    );
    let withdrawal = &record.rulings[1];
    assert_eq!(withdrawal.verdict, LabEffectVerdict::Withdrawn);
    assert_eq!(withdrawal.superseded_by, None);
    assert_eq!(withdrawal.reviewed_against, seed.release);
    let pending = crate::signing::pending(&pool).await.expect("pending");
    let item = pending
        .iter()
        .find(|item| item.revision_id == withdrawal.revision_id)
        .expect("the withdrawal is pending a signature");
    assert_eq!(item.decision, "withdrawn · more_dangerous · high");

    // A withdrawn key has nothing left to take back: a second withdrawal (here by
    // another reviewer, so it is not the idempotent repeat) writes no row to sign.
    input.expected_revision_id = Some(withdrawal.revision_id);
    let error = create(&pool, &input, "another reviewer")
        .await
        .expect_err("already withdrawn");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    let unchanged = load(&pool, &seed.target_key).await.expect("record");
    assert_eq!(unchanged.rulings.len(), 2);

    // The key can be ruled on again: the new ruling supersedes the withdrawal.
    input.verdict = LabEffectVerdict::Holds;
    let again = create(&pool, &input, "tester").await.expect("rule again");
    assert_eq!(again.open_readings.len(), 1);
    assert_eq!(again.rulings.len(), 3);
    assert_eq!(
        again.rulings[1].superseded_by,
        Some(again.rulings[2].revision_id)
    );
}

/// A withdrawal aimed at a key no ruling is live on (a slip in the direction) writes
/// nothing and leaves the real ruling live: the form's revision is not that key's.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_withdrawing_another_key_is_refused() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let ruled = create(&pool, &request(&seed), "tester")
        .await
        .expect("create");
    let mut input = request(&seed);
    input.direction = LabEffectDirection::Low;
    input.verdict = LabEffectVerdict::Withdrawn;
    input.expected_revision_id = Some(ruled.rulings[0].revision_id);
    let error = create(&pool, &input, "tester")
        .await
        .expect_err("wrong key");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    // Naming no revision does not get past it either (the route's validation refuses
    // this first; `create` must not depend on every caller validating).
    input.expected_revision_id = None;
    let error = create(&pool, &input, "tester")
        .await
        .expect_err("nothing live");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    let record = load(&pool, &seed.target_key).await.expect("record");
    assert_eq!(record.rulings.len(), 1);
    assert_eq!(record.rulings[0].verdict, LabEffectVerdict::Holds);
}
