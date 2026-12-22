//! Live (`#[ignore]`) tests of `no_effect::change`'s two branches that only the drug and
//! class write tests reached before (a loss, and a gain that stays masked), and of which
//! rows `role_sources` reads. They need a database migrated to `db/103` and seed their own
//! fresh rows; nothing is committed (each test's transaction is dropped).

use std::collections::BTreeSet;

use reviewer_domain::{CoverageState, LabEffectDirection, LabEffectRole, NoEffectGain};
use uuid::Uuid;

use super::tests::{class_causes_no, no, pool, EMPTY_DIGEST};
use super::{change, read_before, role_sources, throwaway_id, Pair};
use crate::{
    lab_effect_rows::{insert_ruling, supersede, RulingSubject},
    live_class_seed::seed_class,
};

const HIGH: LabEffectDirection = LabEffectDirection::High;

/// The four roles, in the fixed order.
const ROLES: [LabEffectRole; 4] = [
    LabEffectRole::Causes,
    LabEffectRole::MoreDangerous,
    LabEffectRole::Monitoring,
    LabEffectRole::Interferes,
];

/// The drug's own co-medication-free "no" on potassium, `direction` and `role`, with a
/// sequence id, or with `id` when one is given (the "new" ruling of a dry run).
async fn own_no(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    drug: Uuid,
    direction: LabEffectDirection,
    role: LabEffectRole,
    id: Option<i64>,
) -> i64 {
    let subject = RulingSubject::Moiety(drug);
    insert_ruling(tx, subject, &no(direction, role), None, "t", "r", id)
        .await
        .expect("own no")
}

/// A drug ruled out on all four roles before the write, and on three after it (one "no"
/// is revised to a `holds`), is a loss, never a gain; a loss has no digest of its own.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_change_reports_a_loss() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    let mut tx = pool.begin().await.expect("tx");
    let mut causes = 0;
    for role in ROLES {
        let id = own_no(&mut tx, drug, HIGH, role, None).await;
        if role == LabEffectRole::Causes {
            causes = id;
        }
    }
    let concerned = [drug];
    let before = read_before(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    let ruled_out: BTreeSet<Pair> = [(drug, HIGH)].into();
    assert_eq!(before.ruled_out, ruled_out);

    // The write: the `causes` "no" becomes a `holds`.
    let mut holds = no(HIGH, LabEffectRole::Causes);
    holds.verdict = reviewer_domain::LabEffectVerdict::Holds;
    let new_id = throwaway_id();
    let subject = RulingSubject::Moiety(drug);
    insert_ruling(&mut tx, subject, &holds, None, "t", "r", Some(new_id))
        .await
        .expect("holds");
    supersede(&mut tx, causes, new_id).await.expect("supersede");

    let shown = change(
        &mut tx,
        &before,
        &concerned,
        "potassium",
        new_id,
        None,
        false,
    )
    .await
    .expect("change");
    assert!(shown.gains.is_empty());
    let lost: Vec<Pair> = shown
        .losses
        .iter()
        .map(|l| (l.moiety_uuid, l.direction))
        .collect();
    assert_eq!(lost, [(drug, HIGH)]);
    assert_eq!(shown.digest, EMPTY_DIGEST);
}

/// A gain under an open label reading is still a gain, reported with the state the drug
/// will read (`stated`), so the caller can show it as "not yet".
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_change_reports_a_masked_gain() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    // The reading member's label states "high, causes"; a class "no" on `causes` rules the
    // role out but never answers a drug's reading, so the reading stays open.
    let drug = seed.reading_member;
    let mut tx = pool.begin().await.expect("tx");
    class_causes_no(&mut tx, seed.class_uuid, drug).await;
    for role in [LabEffectRole::MoreDangerous, LabEffectRole::Interferes] {
        own_no(&mut tx, drug, HIGH, role, None).await;
    }
    let concerned = [drug];
    let before = read_before(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    assert!(before.ruled_out.is_empty());
    let new_id = throwaway_id();
    own_no(&mut tx, drug, HIGH, LabEffectRole::Monitoring, Some(new_id)).await;

    let shown = change(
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
    assert_eq!(shown.gains.len(), 1);
    assert_eq!(shown.gains[0].state_after, CoverageState::Stated);
    assert!(shown.gains[0].label_read);
    assert!(shown.losses.is_empty());
}

/// `role_sources` reads the roles of the gained direction only: a drug gaining on `high`
/// that also has a "no" on `low` gets no entry for `low`.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_no_effect_role_sources_reads_only_the_gained_directions() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    let mut tx = pool.begin().await.expect("tx");
    for role in ROLES {
        own_no(&mut tx, drug, HIGH, role, None).await;
    }
    let low = LabEffectDirection::Low;
    own_no(&mut tx, drug, low, LabEffectRole::Causes, None).await;
    let gain = NoEffectGain {
        moiety_uuid: drug,
        display_name: "drug".into(),
        direction: HIGH,
        state_after: CoverageState::RuledNoEffect,
        label_read: true,
        roles: Vec::new(),
    };
    let sources = role_sources(&mut tx, &[gain], "potassium", 0)
        .await
        .expect("sources");
    let pairs: Vec<Pair> = sources.keys().copied().collect();
    assert_eq!(pairs, [(drug, HIGH)]);
    assert_eq!(sources[&(drug, HIGH)].len(), 4);
}
