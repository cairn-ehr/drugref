//! Tests of the "no effect" dry-run module (issue 321). The pure tests pin the throwaway
//! id's range and the guard's rule; the live (`#[ignore]`) tests run against a database
//! migrated to `db/103` and seed their own fresh rows (`live_class_seed`).

use std::collections::BTreeSet;

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CoverageState, LabEffectDirection, LabEffectRole, LabEffectVerdict,
    NoEffectGain, NoEffectPreview, RoleSource,
};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{change, digest_of_pairs, guard, ruled_out_pairs, throwaway_id, Pair};
use crate::{
    decision_targets::run_deferred_checks,
    lab_effect_rows::{insert_ruling, RulingSubject, RulingValues},
    live_class_seed::{insert_ruling as seed_ruling, seed_class},
};

/// md5 of the empty string: the digest of "no gain".
pub(super) const EMPTY_DIGEST: &str = "d41d8cd98f00b204e9800998ecf8427e";

/// A preview with the given gains (any drug) and digest; nothing else matters to `guard`.
fn preview(gains: usize, digest: &str) -> NoEffectPreview {
    let gain = NoEffectGain {
        moiety_uuid: Uuid::nil(),
        display_name: "drug".into(),
        direction: LabEffectDirection::High,
        state_after: CoverageState::RuledNoEffect,
        label_read: true,
        roles: Vec::new(),
    };
    NoEffectPreview {
        counts: true,
        unchanged: false,
        standing: None,
        gains: vec![gain; gains],
        losses: Vec::new(),
        digest: digest.into(),
    }
}

#[test]
fn a_throwaway_id_is_always_in_the_top_half_of_bigint() {
    for _ in 0..1_000 {
        // An i64 is below 2^63 by construction; the floor is what keeps it off real ids.
        assert!(throwaway_id() >= 1_i64 << 62);
    }
}

#[test]
fn the_guard_lets_a_write_without_gains_through_without_a_digest() {
    assert!(guard(&preview(0, EMPTY_DIGEST), None).is_ok());
    assert!(guard(&preview(0, EMPTY_DIGEST), Some(EMPTY_DIGEST)).is_ok());
}

#[test]
fn the_guard_lets_gains_through_only_with_the_previewed_digest() {
    assert!(guard(&preview(2, "abc"), Some("abc")).is_ok());
    for sent in [None, Some("other")] {
        let error = guard(&preview(2, "abc"), sent).expect_err("refused");
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
    }
}

/// The stricter rule: a digest that was sent must match, even when nothing is gained
/// (the reviewer was shown gains that are no longer there).
#[test]
fn the_guard_refuses_a_sent_digest_that_does_not_match_even_without_gains() {
    let error = guard(&preview(0, EMPTY_DIGEST), Some("abc")).expect_err("refused");
    assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
}

/// Connect to the migrated live test database.
pub(super) async fn pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a database migrated to db/103");
    PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("no-effect test database")
}

/// A co-medication-free `does_not_hold` on `role` and `direction` for potassium.
pub(super) fn no(direction: LabEffectDirection, role: LabEffectRole) -> RulingValues<'static> {
    RulingValues {
        analyte_code: "potassium",
        direction,
        role,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::DoesNotHold,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
    }
}

/// The identity sequence's `last_value` behind `curated_lab_effect_id`.
async fn sequence_value(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "SELECT last_value FROM drugref.curated_lab_effect_curated_lab_effect_id_seq",
    )
    .fetch_one(pool)
    .await
    .expect("sequence value")
}

/// A class "no" on high / causes whose reach snapshot holds only `drug`; its revision id.
pub(super) async fn class_causes_no(
    tx: &mut Transaction<'_, Postgres>,
    class: Uuid,
    drug: Uuid,
) -> i64 {
    let values = no(LabEffectDirection::High, LabEffectRole::Causes);
    let subject = RulingSubject::Class(class);
    let id = insert_ruling(tx, subject, &values, None, "t", "r", None)
        .await
        .expect("class no");
    sqlx::query(
        "INSERT INTO drugref.curated_lab_effect_reach (curated_lab_effect_id, members, captured) \
         VALUES ($1, ARRAY[$2]::uuid[], 'at_ruling')",
    )
    .bind(id)
    .bind(drug)
    .execute(&mut **tx)
    .await
    .expect("reach snapshot");
    id
}

#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_four_unspecified_nos_rule_out_both_directions() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    let mut tx = pool.begin().await.expect("tx");
    for role in [
        LabEffectRole::Causes,
        LabEffectRole::MoreDangerous,
        LabEffectRole::Monitoring,
        LabEffectRole::Interferes,
    ] {
        let values = no(LabEffectDirection::Unspecified, role);
        insert_ruling(
            &mut tx,
            RulingSubject::Moiety(drug),
            &values,
            None,
            "t",
            "r",
            None,
        )
        .await
        .expect("ruling");
    }
    let concerned = [drug, seed.reading_member];
    let pairs = ruled_out_pairs(&mut tx, &concerned, "potassium")
        .await
        .expect("pairs");
    let expected: BTreeSet<Pair> = [
        (drug, LabEffectDirection::High),
        (drug, LabEffectDirection::Low),
    ]
    .into();
    assert_eq!(pairs, expected);
    // Another analyte is not ruled out.
    let sodium = ruled_out_pairs(&mut tx, &concerned, "sodium")
        .await
        .expect("pairs");
    assert!(sodium.is_empty());
}

/// One digest spelling, pinned: md5 of the sorted `uuid:direction` pairs joined by `,`.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_digest_is_order_free_and_changes_with_the_pairs() {
    let pool = pool().await;
    let mut connection = pool.acquire().await.expect("connection");
    let one: Uuid = "00000000-0000-0000-0000-000000000001".parse().unwrap();
    let two: Uuid = "00000000-0000-0000-0000-000000000002".parse().unwrap();
    let pairs = [
        (two, LabEffectDirection::Low),
        (one, LabEffectDirection::Low),
        (one, LabEffectDirection::High),
    ];
    let forward: BTreeSet<Pair> = pairs.into_iter().collect();
    let backward: BTreeSet<Pair> = pairs.into_iter().rev().collect();
    let digest = digest_of_pairs(&mut connection, &forward)
        .await
        .expect("digest");
    assert_eq!(digest, "e594a657af860261e3c822904f6adb22");
    assert_eq!(
        digest_of_pairs(&mut connection, &backward)
            .await
            .expect("digest"),
        digest
    );
    let mut fewer = forward.clone();
    fewer.remove(&(one, LabEffectDirection::Low));
    assert_ne!(
        digest_of_pairs(&mut connection, &fewer)
            .await
            .expect("digest"),
        digest
    );
    let none = digest_of_pairs(&mut connection, &BTreeSet::new())
        .await
        .expect("digest");
    assert_eq!(none, EMPTY_DIGEST);
}

#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_a_throwaway_insert_leaves_no_row_and_the_same_sequence() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let before = sequence_value(&pool).await;
    let id = throwaway_id();
    let mut tx = pool.begin().await.expect("tx");
    let values = no(LabEffectDirection::High, LabEffectRole::Causes);
    let subject = RulingSubject::Moiety(seed.silent_member);
    let written = insert_ruling(&mut tx, subject, &values, None, "t", "r", Some(id))
        .await
        .expect("throwaway insert");
    assert_eq!(written, id);
    tx.rollback().await.expect("rollback");
    assert_eq!(sequence_value(&pool).await, before);
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM drugref.curated_lab_effect WHERE curated_lab_effect_id = $1",
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .expect("count");
    assert_eq!(rows, 0);
}

/// `change` names the ruling behind each role (this one, the drug's own, a class's whose
/// snapshot covers the drug) and the class's standing after the write.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_change_reports_a_gain_with_its_sources_and_standing() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let (class, drug) = (seed.class_uuid, seed.silent_member);
    let mut tx = pool.begin().await.expect("tx");
    let class_no = class_causes_no(&mut tx, class, drug).await;
    let mut own = Vec::new();
    for role in [LabEffectRole::MoreDangerous, LabEffectRole::Interferes] {
        let values = no(LabEffectDirection::High, role);
        let id = insert_ruling(
            &mut tx,
            RulingSubject::Moiety(drug),
            &values,
            None,
            "t",
            "r",
            None,
        )
        .await
        .expect("own no");
        own.push(id);
    }
    let concerned = [drug, seed.reading_member];
    let before = ruled_out_pairs(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    assert!(before.is_empty());
    let new_id = throwaway_id();
    let values = no(LabEffectDirection::High, LabEffectRole::Monitoring);
    insert_ruling(
        &mut tx,
        RulingSubject::Moiety(drug),
        &values,
        None,
        "t",
        "r",
        Some(new_id),
    )
    .await
    .expect("this ruling");
    let preview = change(
        &mut tx,
        &before,
        &concerned,
        "potassium",
        new_id,
        Some(class),
        true,
    )
    .await
    .expect("change");
    assert!(preview.counts && !preview.unchanged);
    assert!(preview.losses.is_empty());
    assert_eq!(preview.gains.len(), 1);
    let gain = &preview.gains[0];
    assert_eq!(
        (gain.moiety_uuid, gain.direction),
        (drug, LabEffectDirection::High)
    );
    assert_eq!(gain.state_after, CoverageState::RuledNoEffect);
    assert!(gain.label_read);
    let sources: Vec<_> = gain
        .roles
        .iter()
        .map(|r| (r.role, r.source.clone()))
        .collect();
    assert_eq!(
        sources,
        vec![
            (
                LabEffectRole::Causes,
                RoleSource::ClassRuling {
                    revision_id: class_no,
                    class_uuid: class,
                    class_name: seed.class_name.clone(),
                }
            ),
            (
                LabEffectRole::MoreDangerous,
                RoleSource::OwnRuling {
                    revision_id: own[0]
                }
            ),
            (LabEffectRole::Monitoring, RoleSource::ThisRuling),
            (
                LabEffectRole::Interferes,
                RoleSource::OwnRuling {
                    revision_id: own[1]
                }
            ),
        ]
    );
    let gained: BTreeSet<Pair> = [(drug, LabEffectDirection::High)].into();
    assert_eq!(
        preview.digest,
        digest_of_pairs(&mut tx, &gained).await.expect("digest")
    );
    let standing = preview.standing.expect("class standing");
    assert_eq!(standing.len(), 2);
    assert_eq!(standing[0].direction, LabEffectDirection::High);
    assert_eq!(standing[0].ruled_out_roles, vec![LabEffectRole::Causes]);
    assert_eq!(standing[1].direction, LabEffectDirection::Low);
    assert!(standing[1].ruled_out_roles.is_empty());
    // Read against the "after" set as "before", the same pair is now a loss-free no-op.
    let after = ruled_out_pairs(&mut tx, &concerned, "potassium")
        .await
        .expect("after");
    let again = change(&mut tx, &after, &concerned, "potassium", new_id, None, true)
        .await
        .expect("change");
    assert!(again.gains.is_empty() && again.losses.is_empty() && again.standing.is_none());
    assert_eq!(again.digest, EMPTY_DIGEST);
}

/// A preview runs the commit-time checks early: two live rows on one key are refused
/// as the stale-form 409, exactly as `commit_ruling` maps them.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_deferred_checks_map_a_second_live_row_to_stale() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut tx = pool.begin().await.expect("tx");
    let subject = (None, Some(seed.silent_member));
    seed_ruling(&mut *tx, subject, "potassium", "holds").await;
    seed_ruling(&mut *tx, subject, "potassium", "holds").await;
    let error = run_deferred_checks(&mut tx, "stale")
        .await
        .expect_err("single-live refuses");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
}

/// With nothing pending, the deferred checks pass.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_deferred_checks_pass_on_one_live_row() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut tx = pool.begin().await.expect("tx");
    seed_ruling(
        &mut *tx,
        (None, Some(seed.silent_member)),
        "potassium",
        "holds",
    )
    .await;
    run_deferred_checks(&mut tx, "stale")
        .await
        .expect("one live row passes");
}

/// A role ruled out by two rulings is listed once per ruling, the drug's own before the
/// class's even when the class ruling is older; the pair is still one gain.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_a_role_with_two_sources_is_listed_once_per_ruling() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let (class, drug) = (seed.class_uuid, seed.silent_member);
    let mut tx = pool.begin().await.expect("tx");
    let high = LabEffectDirection::High;
    // The class "no" on causes is written first, so its revision id is the lower one.
    let class_no = class_causes_no(&mut tx, class, drug).await;
    let mut own = Vec::new();
    for role in [
        LabEffectRole::Causes,
        LabEffectRole::MoreDangerous,
        LabEffectRole::Interferes,
    ] {
        let id = insert_ruling(
            &mut tx,
            RulingSubject::Moiety(drug),
            &no(high, role),
            None,
            "t",
            "r",
            None,
        )
        .await
        .expect("own no");
        own.push(id);
    }
    let concerned = [drug];
    let before = ruled_out_pairs(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    assert!(before.is_empty());
    let new_id = throwaway_id();
    let values = no(high, LabEffectRole::Monitoring);
    insert_ruling(
        &mut tx,
        RulingSubject::Moiety(drug),
        &values,
        None,
        "t",
        "r",
        Some(new_id),
    )
    .await
    .expect("this ruling");
    let preview = change(
        &mut tx,
        &before,
        &concerned,
        "potassium",
        new_id,
        None,
        true,
    )
    .await
    .expect("change");
    assert_eq!(preview.gains.len(), 1);
    let sources: Vec<_> = preview.gains[0]
        .roles
        .iter()
        .map(|r| (r.role, r.source.clone()))
        .collect();
    assert_eq!(
        sources,
        vec![
            (
                LabEffectRole::Causes,
                RoleSource::OwnRuling {
                    revision_id: own[0]
                }
            ),
            (
                LabEffectRole::Causes,
                RoleSource::ClassRuling {
                    revision_id: class_no,
                    class_uuid: class,
                    class_name: seed.class_name.clone(),
                }
            ),
            (
                LabEffectRole::MoreDangerous,
                RoleSource::OwnRuling {
                    revision_id: own[1]
                }
            ),
            (LabEffectRole::Monitoring, RoleSource::ThisRuling),
            (
                LabEffectRole::Interferes,
                RoleSource::OwnRuling {
                    revision_id: own[2]
                }
            ),
        ]
    );
}
