//! Live (`#[ignore]`) tests of the class ruling's `does_not_hold`, its "no effect" preview
//! and its guard (issue 321): `preview_class` reports which members `create_class` would
//! leave ruled out on all four roles and leaves nothing behind; `create_class` refuses a
//! gain whose digest was not previewed, and extends an identical "no" to a joiner. They
//! need a database migrated to `db/103` and seed their own fresh classes.
//! Run them with `--test-threads=1`: `footprint` reads the table-wide identity sequence.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, ClassLabEffectRecord, ClassStanding, CoMedication,
    CreateClassLabEffectRulingRequest, LabEffectDirection, LabEffectRole, LabEffectVerdict,
    RoleSource,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::{create_class, preview_class};
use crate::{
    class_lab_effect_write_tests::{class_rows, holds, live, reach, sorted_members},
    class_lab_effects::load_class,
    class_lab_effects_tests::pool,
    live_class_seed::{
        insert_class, insert_label, insert_membership, insert_moiety, insert_ruling_as, seed_class,
    },
    no_effect::{digest_of_pairs, Pair},
};

use LabEffectRole::{Causes, Interferes, Monitoring, MoreDangerous};

/// A co-medication-free `does_not_hold` / `high` potassium ruling on `role` for the
/// class, with its current reach digest, on a new key. Beside `holds`, which it starts from.
async fn no(
    pool: &PgPool,
    class_uuid: Uuid,
    role: LabEffectRole,
) -> CreateClassLabEffectRulingRequest {
    let mut input = holds(pool, class_uuid).await;
    input.verdict = LabEffectVerdict::DoesNotHold;
    input.role = role;
    input
}

/// Write `input` the way the app does: preview it, then send the previewed digest.
async fn record(
    pool: &PgPool,
    mut input: CreateClassLabEffectRulingRequest,
) -> ClassLabEffectRecord {
    let shown = preview_class(pool, &input, "tester")
        .await
        .expect("preview");
    input.expected_no_effect_digest = Some(shown.digest);
    create_class(pool, &input, "tester")
        .await
        .expect("guarded write")
}

/// Record a class "no" (high) on each of `roles`, in order.
async fn rule_out(pool: &PgPool, class_uuid: Uuid, roles: &[LabEffectRole]) {
    for &role in roles {
        record(pool, no(pool, class_uuid, role).await).await;
    }
}

/// The revision id of the live ruling on `role` in a class record.
fn live_on(record: &ClassLabEffectRecord, role: LabEffectRole) -> i64 {
    let ids: Vec<i64> = record
        .rulings
        .iter()
        .filter(|r| r.role == role && r.superseded_by.is_none())
        .map(|r| r.revision_id)
        .collect();
    assert_eq!(ids.len(), 1, "one live ruling on {role:?}");
    ids[0]
}

/// The (drug, direction) pairs of a preview's gains, as a set.
fn gained(shown: &reviewer_domain::NoEffectPreview) -> BTreeSet<Pair> {
    shown
        .gains
        .iter()
        .map(|g| (g.moiety_uuid, g.direction))
        .collect()
}

/// Every member of `members` paired with `direction`.
fn pairs(members: &[Uuid], direction: LabEffectDirection) -> BTreeSet<Pair> {
    members.iter().map(|m| (*m, direction)).collect()
}

/// What a preview must not change: the class's rulings as (id, verdict, superseded_by),
/// their reach rows, and the identity sequence's `last_value`.
type Footprint = (Vec<(i64, String, Option<i64>)>, Vec<(i64, Vec<Uuid>)>, i64);

/// Read the class's [`Footprint`].
async fn footprint(pool: &PgPool, class_uuid: Uuid) -> Footprint {
    let rulings = sqlx::query_as(
        "SELECT curated_lab_effect_id, verdict, superseded_by FROM drugref.curated_lab_effect \
         WHERE subject_class_uuid = $1 ORDER BY curated_lab_effect_id",
    )
    .bind(class_uuid)
    .fetch_all(pool)
    .await
    .expect("rulings");
    let reach_rows = sqlx::query_as(
        "SELECT r.curated_lab_effect_id, r.members FROM drugref.curated_lab_effect_reach r \
         JOIN drugref.curated_lab_effect c USING (curated_lab_effect_id) \
         WHERE c.subject_class_uuid = $1 ORDER BY 1",
    )
    .bind(class_uuid)
    .fetch_all(pool)
    .await
    .expect("reach rows");
    let sequence = sqlx::query_scalar(
        "SELECT last_value FROM drugref.curated_lab_effect_curated_lab_effect_id_seq",
    )
    .fetch_one(pool)
    .await
    .expect("sequence value");
    (rulings, reach_rows, sequence)
}

/// A class `does_not_hold` is written like a `holds`: one live row, citing the members'
/// release, with a reach snapshot of the members it was recorded against. (It replaces
/// `live_class_does_not_hold_is_refused`: the owner ruled that a class "no" is allowed.)
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_no_is_recorded_and_snapshots_its_members() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let input = no(&pool, seed.class_uuid, Causes).await;
    let shown = preview_class(&pool, &input, "tester")
        .await
        .expect("preview");
    assert!(shown.counts && !shown.unchanged && shown.gains.is_empty());
    let record = create_class(&pool, &input, "tester")
        .await
        .expect("one role, no digest");
    let ruling = live(&record);
    assert_eq!(ruling.verdict, LabEffectVerdict::DoesNotHold);
    assert_eq!(ruling.reviewed_against, seed.release);
    assert_eq!(
        reach(&pool, ruling.revision_id).await,
        Some(sorted_members(&seed))
    );
}

/// A class of 250 members, three roles ruled out: the fourth's preview stands at four
/// high roles and none low, and lists EVERY member as a gain (a name cut from the list
/// would be a drug given "no effect" unseen). A member with no label is marked so.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_the_fourth_class_no_lists_every_member_as_a_gain() {
    const MEMBERS: usize = 250;
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let name = format!("{}-large", seed.class_name);
    let mut tx = pool.begin().await.expect("tx");
    let class = insert_class(&mut *tx, seed.run_id, &name).await;
    let mut members = Vec::new();
    for i in 0..MEMBERS {
        let member = insert_moiety(&mut *tx, seed.run_id, &format!("{name}-{i:03}")).await;
        insert_membership(&mut *tx, seed.run_id, member, class).await;
        members.push(member);
    }
    // One member's label mentions potassium: the evidence a first class ruling needs.
    let read = members[0];
    insert_label(
        &mut tx,
        seed.run_id,
        read,
        ("hyperkalemia", "high", "causes"),
    )
    .await;
    tx.commit().await.expect("commit the large class");

    rule_out(&pool, class, &[Causes, MoreDangerous, Monitoring]).await;
    let shown = preview_class(&pool, &no(&pool, class, Interferes).await, "tester")
        .await
        .expect("preview");
    let high = ClassStanding {
        direction: LabEffectDirection::High,
        ruled_out_roles: vec![Causes, MoreDangerous, Monitoring, Interferes],
    };
    let low = ClassStanding {
        direction: LabEffectDirection::Low,
        ruled_out_roles: Vec::new(),
    };
    assert_eq!(shown.standing, Some(vec![high, low]));
    assert_eq!(shown.gains.len(), MEMBERS);
    assert_eq!(gained(&shown), pairs(&members, LabEffectDirection::High));
    for gain in &shown.gains {
        assert_eq!(
            gain.label_read,
            gain.moiety_uuid == read,
            "{}",
            gain.display_name
        );
    }
}

/// A "no" for a co-medication never counts toward "no effect", even as the fourth role.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_no_with_a_co_medication_does_not_count() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(&pool, seed.class_uuid, &[Causes, MoreDangerous, Monitoring]).await;
    let mut input = no(&pool, seed.class_uuid, Interferes).await;
    input.co_medication = CoMedication::Moiety {
        uuid: seed.silent_member,
    };
    let shown = preview_class(&pool, &input, "tester")
        .await
        .expect("preview");
    assert!(!shown.counts);
    assert!(shown.gains.is_empty());
    create_class(&pool, &input, "tester")
        .await
        .expect("no gain, no digest");
}

/// An `unspecified` "no" speaks to both directions: every member gains high AND low, and
/// the digest is the digest of both pairs of every member.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_an_unspecified_class_no_gains_both_directions() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    for role in [Causes, MoreDangerous, Monitoring] {
        let mut input = no(&pool, seed.class_uuid, role).await;
        input.direction = LabEffectDirection::Unspecified;
        record(&pool, input).await;
    }
    let mut input = no(&pool, seed.class_uuid, Interferes).await;
    input.direction = LabEffectDirection::Unspecified;
    let shown = preview_class(&pool, &input, "tester")
        .await
        .expect("preview");
    let members = sorted_members(&seed);
    let mut expected = pairs(&members, LabEffectDirection::High);
    expected.extend(pairs(&members, LabEffectDirection::Low));
    assert_eq!(gained(&shown), expected);
    assert_eq!(shown.gains.len(), 2 * members.len());
    let mut connection = pool.acquire().await.expect("connection");
    let both = digest_of_pairs(&mut connection, &expected)
        .await
        .expect("digest");
    assert_eq!(shown.digest, both);
}

/// A member's own "no" rulings can supply three roles, so the class's FIRST "no" already
/// completes four for that member (and only for it).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_member_s_own_rulings_can_complete_four_on_the_first_class_no() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let member = seed.silent_member;
    let mut own = Vec::new();
    for role in ["more_dangerous", "monitoring", "interferes"] {
        let subject = (None, Some(member));
        own.push(insert_ruling_as(&pool, subject, "potassium", role, "does_not_hold").await);
    }
    let shown = preview_class(&pool, &no(&pool, seed.class_uuid, Causes).await, "tester")
        .await
        .expect("preview");
    assert_eq!(
        gained(&shown),
        BTreeSet::from([(member, LabEffectDirection::High)])
    );
    let sources: Vec<_> = shown.gains[0]
        .roles
        .iter()
        .map(|r| r.source.clone())
        .collect();
    let mut expected = vec![RoleSource::ThisRuling];
    expected.extend(
        own.into_iter()
            .map(|revision_id| RoleSource::OwnRuling { revision_id }),
    );
    assert_eq!(sources, expected);
}

/// An identical class "no" after a member joined is written again (a new revision whose
/// snapshot holds the joiner): the reviewer's "Extend to current members". Extending the
/// class's four rulings one by one, the last extension's preview names the joiner as the
/// one gain. With the membership unchanged the same request is `unchanged`, writes nothing.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_an_identical_class_no_extends_to_a_joiner() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(
        &pool,
        seed.class_uuid,
        &[Causes, MoreDangerous, Monitoring, Interferes],
    )
    .await;
    let joiner = insert_moiety(&pool, seed.run_id, &format!("{}-e-joiner", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, joiner, seed.class_uuid).await;
    let mut members = sorted_members(&seed);
    members.push(joiner);
    members.sort();

    let mut current = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("record");
    for (role, gains) in [
        (MoreDangerous, BTreeSet::new()),
        (Monitoring, BTreeSet::new()),
        (Interferes, BTreeSet::new()),
        (Causes, BTreeSet::from([(joiner, LabEffectDirection::High)])),
    ] {
        let old = live_on(&current, role);
        let mut extend = no(&pool, seed.class_uuid, role).await; // the new reach digest
        extend.expected_revision_id = Some(old);
        let shown = preview_class(&pool, &extend, "tester")
            .await
            .expect("preview");
        assert!(!shown.unchanged, "{role:?}");
        assert_eq!(gained(&shown), gains, "{role:?}");
        current = record(&pool, extend).await;
        let new = live_on(&current, role);
        assert_ne!(new, old);
        assert_eq!(reach(&pool, new).await.as_ref(), Some(&members));
    }

    let mut again = no(&pool, seed.class_uuid, Causes).await;
    again.expected_revision_id = Some(live_on(&current, Causes));
    let shown = preview_class(&pool, &again, "tester")
        .await
        .expect("preview");
    assert!(shown.unchanged && shown.gains.is_empty());
    let rows = class_rows(&pool, seed.class_uuid).await;
    let record = create_class(&pool, &again, "tester")
        .await
        .expect("idempotent");
    assert_eq!(live_on(&record, Causes), live_on(&current, Causes));
    assert_eq!(class_rows(&pool, seed.class_uuid).await, rows);
}

/// Withdrawing the fourth class "no" reports every member as a loss, needs no digest
/// (losses are the safe direction), and leaves nobody ruled out on all four roles.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_withdrawing_a_class_no_reports_the_losses() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(&pool, seed.class_uuid, &[Causes, MoreDangerous, Monitoring]).await;
    let fourth = record(&pool, no(&pool, seed.class_uuid, Interferes).await).await;
    let mut withdraw = no(&pool, seed.class_uuid, Interferes).await;
    withdraw.verdict = LabEffectVerdict::Withdrawn;
    withdraw.expected_revision_id = Some(live_on(&fourth, Interferes));
    withdraw.expected_reach_digest = None;
    let shown = preview_class(&pool, &withdraw, "tester")
        .await
        .expect("preview");
    assert!(!shown.counts && shown.gains.is_empty());
    let lost: BTreeSet<Pair> = shown
        .losses
        .iter()
        .map(|l| (l.moiety_uuid, l.direction))
        .collect();
    assert_eq!(
        lost,
        pairs(&sorted_members(&seed), LabEffectDirection::High)
    );
    create_class(&pool, &withdraw, "tester")
        .await
        .expect("no digest needed");
    let any_ruled_out: Option<bool> = sqlx::query_scalar(
        "SELECT bool_or(all_roles_ruled_out) FROM drugref.lab_effect_coverage \
         WHERE moiety_uuid = ANY($1) AND analyte_code = 'potassium'",
    )
    .bind(sorted_members(&seed))
    .fetch_one(&pool)
    .await
    .expect("coverage");
    assert_eq!(any_ruled_out, Some(false));
}

/// With a gain, the class write needs the digest its preview returned: without one, or
/// with a wrong one, it is the `no_effect_changed` 409 and nothing is written.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_write_with_a_gain_needs_the_previewed_digest() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(&pool, seed.class_uuid, &[Causes, MoreDangerous, Monitoring]).await;
    let mut input = no(&pool, seed.class_uuid, Interferes).await;
    for sent in [None, Some("d41d8cd98f00b204e9800998ecf8427e".to_string())] {
        input.expected_no_effect_digest = sent;
        let error = create_class(&pool, &input, "tester")
            .await
            .expect_err("a gain without its digest");
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
        assert_eq!(
            class_rows(&pool, seed.class_uuid).await,
            3,
            "nothing was written"
        );
    }
    let record = record(&pool, input).await;
    let fourth = live_on(&record, Interferes);
    let ruling = record.rulings.iter().find(|r| r.revision_id == fourth);
    assert_eq!(
        ruling.map(|r| r.verdict),
        Some(LabEffectVerdict::DoesNotHold)
    );
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 4);
}

/// A class preview leaves no ruling row, no reach row and the same sequence value, on a
/// new key and on a key with a live row (a revision).
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_preview_leaves_nothing_behind() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut input = no(&pool, seed.class_uuid, Causes).await;
    let before = footprint(&pool, seed.class_uuid).await;
    preview_class(&pool, &input, "tester")
        .await
        .expect("new key");
    assert_eq!(footprint(&pool, seed.class_uuid).await, before);

    let first = create_class(&pool, &input, "tester").await.expect("create");
    input.verdict = LabEffectVerdict::Holds;
    input.expected_revision_id = Some(live(&first).revision_id);
    let before = footprint(&pool, seed.class_uuid).await;
    assert_eq!((before.0.len(), before.1.len()), (1, 1));
    let shown = preview_class(&pool, &input, "tester")
        .await
        .expect("revision");
    assert!(!shown.unchanged && !shown.counts);
    assert_eq!(footprint(&pool, seed.class_uuid).await, before);
}

/// The evidence check holds for a class "no" as for a `holds`: on a class whose members
/// have no potassium reading, the first ruling is the `NO_EVIDENCE` 409, in the preview
/// and in the write, and nothing is written.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_first_class_no_still_needs_a_member_reading() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let input = no(&pool, seed.subclass_uuid, Causes).await;
    let message =
        "no member has a label reading on this analyte; a new class ruling needs evidence";
    for error in [
        preview_class(&pool, &input, "tester")
            .await
            .expect_err("preview"),
        create_class(&pool, &input, "tester")
            .await
            .expect_err("write"),
    ] {
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!((error.message(), error.code()), (message, None));
    }
    assert_eq!(class_rows(&pool, seed.subclass_uuid).await, 0);
}

/// A preview of an identical class "no" writes nothing (`unchanged`), but still says where
/// the class stands (owner ruling 1: every class "no" preview does); its digest, the
/// empty-gain one, is accepted by the write, which writes nothing.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_an_unchanged_class_no_preview_still_says_where_the_class_stands() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(&pool, seed.class_uuid, &[Causes, MoreDangerous, Monitoring]).await;
    let current = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("record");
    let mut again = no(&pool, seed.class_uuid, Monitoring).await;
    again.expected_revision_id = Some(live_on(&current, Monitoring));
    let shown = preview_class(&pool, &again, "tester")
        .await
        .expect("preview");
    assert!(shown.unchanged && shown.gains.is_empty() && shown.losses.is_empty());
    let high = ClassStanding {
        direction: LabEffectDirection::High,
        ruled_out_roles: vec![Causes, MoreDangerous, Monitoring],
    };
    let low = ClassStanding {
        direction: LabEffectDirection::Low,
        ruled_out_roles: Vec::new(),
    };
    assert_eq!(shown.standing, Some(vec![high, low]));
    again.expected_no_effect_digest = Some(shown.digest);
    let rows = class_rows(&pool, seed.class_uuid).await;
    create_class(&pool, &again, "tester")
        .await
        .expect("the digest is accepted");
    assert_eq!(class_rows(&pool, seed.class_uuid).await, rows);
}
