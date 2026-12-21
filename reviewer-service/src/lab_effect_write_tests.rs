//! Live (`#[ignore]`) tests of the drug ruling write's "no effect" preview and guard
//! (issue 321): `preview` reports what `create` would give "no effect" and leaves nothing
//! behind; `create` refuses a gain whose digest was not previewed. They need a database
//! migrated to `db/103` and seed their own fresh rows (`live_class_seed`, `live_lab_seed`).
//! Run them with `--test-threads=1`: `footprint` reads the table-wide identity sequence.

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CoverageState, CreateLabEffectRulingRequest, LabEffectDirection,
    LabEffectRole, LabEffectVerdict, RoleSource,
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::Uuid;

use super::{create, preview};
use crate::{
    decision_targets::commit_tests::{commit_once_awaited, live_pool, rival_on},
    lab_effect_rows::{insert_ruling, RulingSubject, RulingValues},
    lab_effects::load,
    live_class_seed::{insert_ruling as seed_ruling, seed_class, ClassSeed},
    live_lab_seed::seed_lab_effect_pair,
};

/// md5 of the empty string: the digest of "no gain".
const EMPTY_DIGEST: &str = "d41d8cd98f00b204e9800998ecf8427e";

/// Connect to the migrated live test database.
async fn pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a database migrated to db/103");
    PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("lab-effect write test database")
}

/// A co-medication-free `does_not_hold` / `high` on `role` for the drug of `target_key`.
fn no(target_key: &str, role: LabEffectRole) -> CreateLabEffectRulingRequest {
    CreateLabEffectRulingRequest {
        target_key: target_key.into(),
        direction: LabEffectDirection::High,
        role,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::DoesNotHold,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
        expected_no_effect_digest: None,
    }
}

/// Commit a class "no" (high, potassium) on each of `roles`, each with a reach snapshot
/// holding only the seed's reading member, so all of them cover that drug. Returns the
/// rulings' revision ids, in `roles` order.
async fn class_nos(pool: &PgPool, seed: &ClassSeed, roles: &[LabEffectRole]) -> Vec<i64> {
    let mut tx = pool.begin().await.expect("tx");
    let mut ids = Vec::new();
    for &role in roles {
        let values = RulingValues {
            analyte_code: "potassium",
            direction: LabEffectDirection::High,
            role,
            co_medication: CoMedication::None,
            verdict: LabEffectVerdict::DoesNotHold,
            onset_min_days: None,
            onset_max_days: None,
            method: None,
        };
        let subject = RulingSubject::Class(seed.class_uuid);
        let id = insert_ruling(&mut tx, subject, &values, None, "t", "r", None)
            .await
            .expect("class no");
        sqlx::query(
            "INSERT INTO drugref.curated_lab_effect_reach \
             (curated_lab_effect_id, members, captured) \
             VALUES ($1, ARRAY[$2]::uuid[], 'at_ruling')",
        )
        .bind(id)
        .bind(seed.reading_member)
        .execute(&mut *tx)
        .await
        .expect("reach snapshot");
        ids.push(id);
    }
    tx.commit().await.expect("commit class nos");
    ids
}

/// The reading member's (drug, potassium) target key, registered by `seed_class`.
fn reading_key(seed: &ClassSeed) -> String {
    format!("LABEFFECT:{}:potassium", seed.reading_member)
}

/// What a preview must not change: the drug's row count, the identity sequence's
/// `last_value`, and every ruling on the drug as (id, verdict, superseded_by).
async fn footprint(pool: &PgPool, drug: Uuid) -> (i64, i64, Vec<(i64, String, Option<i64>)>) {
    let rows: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT curated_lab_effect_id, verdict, superseded_by FROM drugref.curated_lab_effect \
         WHERE subject_moiety_uuid = $1 ORDER BY curated_lab_effect_id",
    )
    .bind(drug)
    .fetch_all(pool)
    .await
    .expect("rulings");
    let sequence: i64 = sqlx::query_scalar(
        "SELECT last_value FROM drugref.curated_lab_effect_curated_lab_effect_id_seq",
    )
    .fetch_one(pool)
    .await
    .expect("sequence value");
    (rows.len() as i64, sequence, rows)
}

/// The class supplies three roles and the drug's own "no" the fourth: one gain, read
/// "no effect" at once (the drug's only reading is the `causes` one this ruling answers).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_drug_preview_reports_the_gain_a_class_completes() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let roles = [
        LabEffectRole::MoreDangerous,
        LabEffectRole::Monitoring,
        LabEffectRole::Interferes,
    ];
    let class = class_nos(&pool, &seed, &roles).await;
    let input = no(&reading_key(&seed), LabEffectRole::Causes);
    let shown = preview(&pool, &input, "tester").await.expect("preview");
    assert!(shown.counts && !shown.unchanged);
    assert_eq!(shown.standing, None);
    assert!(shown.losses.is_empty());
    assert_eq!(shown.gains.len(), 1);
    let gain = &shown.gains[0];
    assert_eq!(
        (gain.moiety_uuid, gain.direction),
        (seed.reading_member, LabEffectDirection::High)
    );
    assert_eq!(gain.state_after, CoverageState::RuledNoEffect);
    let sources: Vec<_> = gain.roles.iter().map(|r| r.source.clone()).collect();
    let by_class = |revision_id| RoleSource::ClassRuling {
        revision_id,
        class_uuid: seed.class_uuid,
        class_name: seed.class_name.clone(),
    };
    assert_eq!(
        sources,
        vec![
            RoleSource::ThisRuling,
            by_class(class[0]),
            by_class(class[1]),
            by_class(class[2]),
        ]
    );
    assert_ne!(shown.digest, EMPTY_DIGEST);
}

/// A preview leaves no row, the same sequence value and the same live ruling, on a new
/// key and on a key with a live row (a revision).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_preview_leaves_nothing_behind() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = no(&seed.target_key, LabEffectRole::Causes);
    let before = footprint(&pool, seed.moiety_uuid).await;
    preview(&pool, &input, "tester").await.expect("new key");
    assert_eq!(footprint(&pool, seed.moiety_uuid).await, before);

    let record = create(&pool, &input, "tester").await.expect("create");
    input.verdict = LabEffectVerdict::CannotEstablish;
    input.expected_revision_id = Some(record.rulings[0].revision_id);
    let before = footprint(&pool, seed.moiety_uuid).await;
    assert_eq!(before.0, 1);
    let shown = preview(&pool, &input, "tester").await.expect("revision");
    assert!(!shown.unchanged && !shown.counts);
    assert_eq!(footprint(&pool, seed.moiety_uuid).await, before);
}

/// With a gain, the write needs the digest its preview returned; without one, or with a
/// wrong one, it is the `no_effect_changed` 409 and nothing is written.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_write_with_a_gain_needs_the_previewed_digest() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let roles = [
        LabEffectRole::MoreDangerous,
        LabEffectRole::Monitoring,
        LabEffectRole::Interferes,
    ];
    class_nos(&pool, &seed, &roles).await;
    let mut input = no(&reading_key(&seed), LabEffectRole::Causes);
    for sent in [None, Some(EMPTY_DIGEST.to_string())] {
        input.expected_no_effect_digest = sent;
        let error = create(&pool, &input, "tester")
            .await
            .expect_err("a gain without its digest");
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
        let record = load(&pool, &input.target_key).await.expect("record");
        assert!(record.rulings.is_empty(), "nothing was written");
    }

    let shown = preview(&pool, &input, "tester").await.expect("preview");
    input.expected_no_effect_digest = Some(shown.digest);
    let record = create(&pool, &input, "tester")
        .await
        .expect("guarded write");
    assert_eq!(record.rulings.len(), 1);
    assert_eq!(record.rulings[0].verdict, LabEffectVerdict::DoesNotHold);
}

/// A write that gives nothing "no effect" needs no digest, and its preview says so.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_write_without_a_gain_needs_no_digest() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let input = no(&seed.target_key, LabEffectRole::Causes);
    let shown = preview(&pool, &input, "tester").await.expect("preview");
    assert!(shown.counts && shown.gains.is_empty());
    assert_eq!(shown.digest, EMPTY_DIGEST);
    let record = create(&pool, &input, "tester").await.expect("write");
    assert_eq!(record.rulings.len(), 1);
}

/// All four roles ruled out under an open label reading: the gain is reported, masked
/// (`stated`), because it would read "no effect" if the reading went away.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_masked_gain_is_reported() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    // The class rules out `causes` too, but a class ruling never answers a drug's
    // reading, so the `causes` reading stays open.
    let roles = [
        LabEffectRole::Causes,
        LabEffectRole::MoreDangerous,
        LabEffectRole::Interferes,
    ];
    class_nos(&pool, &seed, &roles).await;
    let input = no(&reading_key(&seed), LabEffectRole::Monitoring);
    let shown = preview(&pool, &input, "tester").await.expect("preview");
    assert_eq!(shown.gains.len(), 1);
    assert_eq!(shown.gains[0].state_after, CoverageState::Stated);
    assert!(shown.gains[0].label_read);
}

/// All four roles ruled out under the drug's own `cannot_establish`: the gain is reported,
/// masked (`cannot_establish`), because it would read "no effect" if that ruling went away.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_gain_masked_by_cannot_establish_is_reported() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let roles = [
        LabEffectRole::Causes,
        LabEffectRole::MoreDangerous,
        LabEffectRole::Interferes,
    ];
    class_nos(&pool, &seed, &roles).await;
    // The drug's own ruling answers its `causes` reading, so nothing is `stated`; it rules
    // nothing out, and the class's `causes` "no" still does.
    let drug = (None, Some(seed.reading_member));
    seed_ruling(&pool, drug, "potassium", "cannot_establish").await;
    let input = no(&reading_key(&seed), LabEffectRole::Monitoring);
    let shown = preview(&pool, &input, "tester").await.expect("preview");
    assert_eq!(shown.gains.len(), 1);
    assert_eq!(shown.gains[0].state_after, CoverageState::CannotEstablish);
    assert!(shown.gains[0].label_read);
}

/// The idempotent repeat writes nothing, so its preview is `unchanged`, with no gains.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_preview_of_an_unchanged_ruling_says_unchanged() {
    let pool = pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let mut input = no(&seed.target_key, LabEffectRole::Causes);
    let record = create(&pool, &input, "tester").await.expect("create");
    input.expected_revision_id = Some(record.rulings[0].revision_id);
    let shown = preview(&pool, &input, "tester").await.expect("preview");
    assert!(shown.unchanged && shown.counts);
    assert!(shown.gains.is_empty() && shown.losses.is_empty());
    assert_eq!(shown.digest, EMPTY_DIGEST);
}

/// A preview runs the commit-time checks, so it fails where the write would: a rival
/// (standing in for the Python CLI) commits a live row on the same key after the
/// preview's live-row read, and the preview answers the write's stale-form 409. Built
/// like `decision_targets/commit_tests.rs`'s lost race; the preview leaves nothing behind.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_preview_fails_where_the_commit_check_would() {
    const TABLE: &str = "drugref.curated_lab_effect";
    let pool = live_pool().await;
    let seed = seed_lab_effect_pair(&pool).await;
    let input = no(&seed.target_key, LabEffectRole::Causes);
    let mut rival = rival_on(&pool, TABLE).await;
    seed_ruling(
        &mut *rival,
        (None, Some(seed.moiety_uuid)),
        "potassium",
        "holds",
    )
    .await;
    // Read on the rival's connection (the pool has two): the rival's insert has already
    // advanced the sequence, which a rollback does not undo.
    let sequence: i64 = sqlx::query_scalar(
        "SELECT last_value FROM drugref.curated_lab_effect_curated_lab_effect_id_seq",
    )
    .fetch_one(&mut *rival)
    .await
    .expect("sequence value");
    let (result, ()) = tokio::join!(
        preview(&pool, &input, "tester"),
        commit_once_awaited(rival, TABLE)
    );
    let error = result.expect_err("the rival's row must refuse this preview");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
    let (rows, after, _) = footprint(&pool, seed.moiety_uuid).await;
    assert_eq!((rows, after), (1, sequence), "only the rival's row is left");
}
