//! Tests of the "unmasked" list of a "no effect" preview (issue 395, owner ruling
//! 2026-12-22, option 3): a drug whose four roles are ALREADY ruled out reads "no effect"
//! the moment a write removes what masked it, so the preview must name it and the write
//! must be refused when that list is not the one previewed.
//!
//! The pure tests pin the guard. The live (`#[ignore]`) tests need a database migrated to
//! `db/103` and seed their own fresh rows; each runs `change` inside a transaction that
//! is dropped, so nothing is committed. One test per way a mask can go: the four the
//! issue and its comment name.

use std::collections::BTreeSet;

use reviewer_domain::{
    ApiErrorCode, CoverageState, LabEffectDirection, LabEffectRole, LabEffectVerdict, NoEffectGain,
    NoEffectPreview, RoleSource,
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::tests::{no, pool, EMPTY_DIGEST};
use super::{change, digest_of_pairs, guard, read_before, throwaway_id, Pair};
use crate::{
    lab_effect_rows::{insert_ruling, supersede, RulingSubject, RulingValues},
    live_class_seed::{seed_class, ClassSeed},
};

const HIGH: LabEffectDirection = LabEffectDirection::High;
const UNSPECIFIED: LabEffectDirection = LabEffectDirection::Unspecified;

/// The four roles, in the fixed order.
const ROLES: [LabEffectRole; 4] = [
    LabEffectRole::Causes,
    LabEffectRole::MoreDangerous,
    LabEffectRole::Monitoring,
    LabEffectRole::Interferes,
];

/// A preview that gains nothing and unmasks `unmasked` drugs (`None`: the list is absent).
fn unmasking(unmasked: Option<usize>, digest: &str) -> NoEffectPreview {
    let drug = NoEffectGain {
        moiety_uuid: Uuid::nil(),
        display_name: "drug".into(),
        direction: HIGH,
        state_after: CoverageState::RuledNoEffect,
        label_read: true,
        roles: Vec::new(),
    };
    NoEffectPreview {
        counts: false,
        unchanged: false,
        standing: None,
        gains: Vec::new(),
        unmasked: unmasked.map(|count| vec![drug; count]),
        losses: Vec::new(),
        digest: digest.into(),
    }
}

/// An unmasked drug is guarded exactly as a gain is: no digest, or another one, is a
/// refusal; the previewed digest passes. Nothing unmasked (or no list) needs no digest.
#[test]
fn the_guard_lets_an_unmasking_through_only_with_the_previewed_digest() {
    assert!(guard(&unmasking(Some(1), "abc"), Some("abc")).is_ok());
    for sent in [None, Some(EMPTY_DIGEST)] {
        let error = guard(&unmasking(Some(1), "abc"), sent).expect_err("refused");
        assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
    }
    for none in [Some(0), None] {
        assert!(guard(&unmasking(none, EMPTY_DIGEST), None).is_ok());
    }
}

/// One digest spelling, pinned: md5 of the sorted `uuid:direction` pairs joined by `,`
/// (moved here from `no_effect_tests.rs`, which is at its size cap). An unmasked pair is
/// spelled `uuid:direction:unmasked`, so the same pair digests differently as a gain and
/// as an unmasked drug, and a preview that unmasks nothing digests as it always did.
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
    let none = BTreeSet::new();
    let digest = digest_of_pairs(&mut connection, &forward, &none)
        .await
        .expect("digest");
    assert_eq!(digest, "e594a657af860261e3c822904f6adb22");
    assert_eq!(
        digest_of_pairs(&mut connection, &backward, &none)
            .await
            .expect("digest"),
        digest
    );
    let mut fewer = forward.clone();
    fewer.remove(&(one, LabEffectDirection::Low));
    assert_ne!(
        digest_of_pairs(&mut connection, &fewer, &none)
            .await
            .expect("digest"),
        digest
    );
    let empty = digest_of_pairs(&mut connection, &none, &none)
        .await
        .expect("digest");
    assert_eq!(empty, EMPTY_DIGEST);
    // The same pairs as unmasked drugs: another digest, and order-free too.
    let unmasked = digest_of_pairs(&mut connection, &none, &forward)
        .await
        .expect("digest");
    assert_ne!(unmasked, digest);
    assert_ne!(unmasked, EMPTY_DIGEST);
    assert_eq!(
        digest_of_pairs(&mut connection, &none, &backward)
            .await
            .expect("digest"),
        unmasked
    );
    // One pair moved from "gained" to "unmasked" changes the digest.
    let moved: BTreeSet<Pair> = [(one, LabEffectDirection::Low)].into();
    assert_ne!(
        digest_of_pairs(&mut connection, &fewer, &moved)
            .await
            .expect("digest"),
        digest
    );
}

/// Insert one ruling of `subject` on potassium with a sequence id, or with `id`.
async fn rule(
    tx: &mut Transaction<'_, Postgres>,
    subject: RulingSubject,
    direction: LabEffectDirection,
    role: LabEffectRole,
    verdict: LabEffectVerdict,
    id: Option<i64>,
) -> i64 {
    let values = RulingValues {
        verdict,
        ..no(direction, role)
    };
    insert_ruling(tx, subject, &values, None, "t", "r", id)
        .await
        .expect("ruling")
}

/// The drug's own "no" on all four roles, high: `drug` is ruled out on all four.
async fn four_own_nos(tx: &mut Transaction<'_, Postgres>, drug: Uuid) {
    for role in ROLES {
        let subject = RulingSubject::Moiety(drug);
        rule(tx, subject, HIGH, role, LabEffectVerdict::DoesNotHold, None).await;
    }
}

/// Supersede `old` with a new ruling of `verdict` on the same key (a revision, or a
/// withdrawal), as the write under test, then read what it changed for `drug`.
async fn revise(
    tx: &mut Transaction<'_, Postgres>,
    drug: Uuid,
    (subject, direction, role, old): (RulingSubject, LabEffectDirection, LabEffectRole, i64),
    verdict: LabEffectVerdict,
) -> NoEffectPreview {
    let concerned = [drug];
    let before = read_before(tx, &concerned, "potassium")
        .await
        .expect("before");
    assert_eq!(before.ruled_out, [(drug, HIGH)].into(), "four roles before");
    assert!(before.no_effect.is_empty(), "masked before");
    let new_id = throwaway_id();
    rule(tx, subject, direction, role, verdict, Some(new_id)).await;
    supersede(tx, old, new_id).await.expect("supersede");
    change(tx, &before, &concerned, "potassium", new_id, None, false)
        .await
        .expect("change")
}

/// The preview names exactly `drug` (high) as unmasked, with its four roles, and as
/// nothing else; its digest is the one of that unmasked pair.
async fn assert_unmasked(tx: &mut Transaction<'_, Postgres>, shown: &NoEffectPreview, drug: Uuid) {
    assert!(shown.gains.is_empty(), "four roles stood before: no gain");
    assert!(shown.losses.is_empty());
    let unmasked = shown.unmasked.as_ref().expect("this service lists them");
    assert_eq!(unmasked.len(), 1);
    assert_eq!(
        (unmasked[0].moiety_uuid, unmasked[0].direction),
        (drug, HIGH)
    );
    assert_eq!(unmasked[0].state_after, CoverageState::RuledNoEffect);
    let roles: BTreeSet<LabEffectRole> = unmasked[0].roles.iter().map(|r| r.role).collect();
    assert_eq!(roles.len(), 4, "the ruling behind each role is named");
    let pair: BTreeSet<Pair> = [(drug, HIGH)].into();
    let digest = digest_of_pairs(tx, &BTreeSet::new(), &pair)
        .await
        .expect("digest");
    assert_eq!(shown.digest, digest);
    assert_ne!(shown.digest, EMPTY_DIGEST);
}

/// Issue 395's "done when": taking back the drug's own "holds" (or "cannot be
/// established") that masked four ruled-out roles is reported, with the drug's name.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_withdrawing_the_drugs_own_mask_is_reported_as_unmasked() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    for mask in [LabEffectVerdict::Holds, LabEffectVerdict::CannotEstablish] {
        let mut tx = pool.begin().await.expect("tx");
        four_own_nos(&mut tx, drug).await;
        // The mask sits on its own key (direction `unspecified`), beside the four "no".
        let subject = RulingSubject::Moiety(drug);
        let role = LabEffectRole::Causes;
        let old = rule(&mut tx, subject, UNSPECIFIED, role, mask, None).await;
        let key = (subject, UNSPECIFIED, role, old);
        let shown = revise(&mut tx, drug, key, LabEffectVerdict::Withdrawn).await;
        assert_unmasked(&mut tx, &shown, drug).await;
    }
}

/// A mask on `unspecified` masks both directions, so withdrawing it unmasks the drug on
/// each direction it rules out all four roles on: two entries, each with its four roles,
/// under one digest of two unmasked pairs (a lost or merged direction would fail here).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_withdrawing_a_mask_unmasks_both_directions() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    let mut tx = pool.begin().await.expect("tx");
    let subject = RulingSubject::Moiety(drug);
    let no = LabEffectVerdict::DoesNotHold;
    for direction in [HIGH, LabEffectDirection::Low] {
        for role in ROLES {
            rule(&mut tx, subject, direction, role, no, None).await;
        }
    }
    let role = LabEffectRole::Causes;
    let old = rule(
        &mut tx,
        subject,
        UNSPECIFIED,
        role,
        LabEffectVerdict::Holds,
        None,
    )
    .await;
    let concerned = [drug];
    let before = read_before(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    assert!(
        before.no_effect.is_empty(),
        "masked on both directions before"
    );
    let new_id = throwaway_id();
    rule(
        &mut tx,
        subject,
        UNSPECIFIED,
        role,
        LabEffectVerdict::Withdrawn,
        Some(new_id),
    )
    .await;
    supersede(&mut tx, old, new_id).await.expect("supersede");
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
    assert!(shown.gains.is_empty() && shown.losses.is_empty());
    let unmasked = shown.unmasked.as_ref().expect("this service lists them");
    let both: BTreeSet<Pair> = [(drug, HIGH), (drug, LabEffectDirection::Low)].into();
    let listed: BTreeSet<Pair> = unmasked
        .iter()
        .map(|g| (g.moiety_uuid, g.direction))
        .collect();
    assert_eq!(listed, both);
    assert_eq!(unmasked.len(), 2);
    for entry in unmasked {
        let roles: BTreeSet<LabEffectRole> = entry.roles.iter().map(|r| r.role).collect();
        assert_eq!(roles.len(), 4, "{:?} names its four roles", entry.direction);
    }
    let digest = digest_of_pairs(&mut tx, &BTreeSet::new(), &both)
        .await
        .expect("digest");
    assert_eq!(shown.digest, digest);
}

/// The issue comment's second path: the drug's own "holds" or "cannot be established"
/// revised to "does not hold".
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_revising_the_drugs_own_mask_to_a_no_is_reported_as_unmasked() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    for mask in [LabEffectVerdict::Holds, LabEffectVerdict::CannotEstablish] {
        let mut tx = pool.begin().await.expect("tx");
        four_own_nos(&mut tx, drug).await;
        let subject = RulingSubject::Moiety(drug);
        let role = LabEffectRole::Causes;
        let old = rule(&mut tx, subject, UNSPECIFIED, role, mask, None).await;
        let key = (subject, UNSPECIFIED, role, old);
        let shown = revise(&mut tx, drug, key, LabEffectVerdict::DoesNotHold).await;
        assert_unmasked(&mut tx, &shown, drug).await;
        // The revision itself is named among the rulings behind `causes`.
        let unmasked = &shown.unmasked.as_ref().expect("listed")[0];
        assert!(unmasked.roles.contains(&reviewer_domain::RoleRuledOut {
            role,
            source: RoleSource::ThisRuling
        }));
    }
}

/// The issue's second path: the drug's own "does not hold" on its last open label
/// reading. The reading member's label states "high, causes"; a class "no" on every role
/// rules all four out but never answers a drug's reading, so the reading masks it.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_answering_the_last_label_reading_is_reported_as_unmasked() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.reading_member;
    let mut tx = pool.begin().await.expect("tx");
    class_nos_covering(&mut tx, &seed, drug).await;
    let concerned = [drug];
    let before = read_before(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    assert_eq!(before.ruled_out, [(drug, HIGH)].into());
    assert!(before.no_effect.is_empty(), "the open reading masks it");
    let new_id = throwaway_id();
    let subject = RulingSubject::Moiety(drug);
    let no = LabEffectVerdict::DoesNotHold;
    rule(
        &mut tx,
        subject,
        HIGH,
        LabEffectRole::Causes,
        no,
        Some(new_id),
    )
    .await;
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
    assert_unmasked(&mut tx, &shown, drug).await;
}

/// The issue comment's first path: a class "holds" that was the only thing stating an
/// effect for a member, taken back or revised to "does not hold".
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_holds_taken_back_or_revised_is_reported_as_unmasked() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    for verdict in [LabEffectVerdict::Withdrawn, LabEffectVerdict::DoesNotHold] {
        let mut tx = pool.begin().await.expect("tx");
        four_own_nos(&mut tx, drug).await;
        // A class "holds" follows current members, so it reaches the drug and masks it.
        let subject = RulingSubject::Class(seed.class_uuid);
        let role = LabEffectRole::Causes;
        let holds = LabEffectVerdict::Holds;
        let old = rule(&mut tx, subject, UNSPECIFIED, role, holds, None).await;
        let shown = revise(&mut tx, drug, (subject, UNSPECIFIED, role, old), verdict).await;
        assert_unmasked(&mut tx, &shown, drug).await;
    }
}

/// A drug that newly has all four roles ruled out is a gain and only a gain, even when
/// it reads "no effect" at once: the two lists never name the same (drug, direction).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_gain_is_never_also_listed_as_unmasked() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.silent_member;
    let mut tx = pool.begin().await.expect("tx");
    let subject = RulingSubject::Moiety(drug);
    let no = LabEffectVerdict::DoesNotHold;
    for role in &ROLES[..3] {
        rule(&mut tx, subject, HIGH, *role, no, None).await;
    }
    let concerned = [drug];
    let before = read_before(&mut tx, &concerned, "potassium")
        .await
        .expect("before");
    let new_id = throwaway_id();
    rule(&mut tx, subject, HIGH, ROLES[3], no, Some(new_id)).await;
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
    assert_eq!(shown.gains[0].state_after, CoverageState::RuledNoEffect);
    assert_eq!(shown.unmasked, Some(Vec::new()));
}

/// A class "no" (high, potassium) on each of the four roles, each with a reach snapshot
/// holding only `drug`, so all four cover it.
async fn class_nos_covering(tx: &mut Transaction<'_, Postgres>, seed: &ClassSeed, drug: Uuid) {
    for role in ROLES {
        let subject = RulingSubject::Class(seed.class_uuid);
        let id = rule(tx, subject, HIGH, role, LabEffectVerdict::DoesNotHold, None).await;
        sqlx::query(
            "INSERT INTO drugref.curated_lab_effect_reach \
             (curated_lab_effect_id, members, captured) \
             VALUES ($1, ARRAY[$2]::uuid[], 'at_ruling')",
        )
        .bind(id)
        .bind(drug)
        .execute(&mut **tx)
        .await
        .expect("reach snapshot");
    }
}
