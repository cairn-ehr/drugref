//! Live (`#[ignore]`) tests for `class_lab_effect_write`: each seeds its own fresh class.

use crate::class_lab_effect_write::create_class;
use crate::class_lab_effects::load_class;
use crate::class_lab_effects_tests::{digest, pool};
use crate::live_class_seed::{
    insert_class, insert_membership, insert_ruling, seed_class, ClassSeed,
};
use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, ClassLabEffectRecord, ClassLabEffectTarget, CoMedication,
    CreateClassLabEffectRulingRequest, LabEffectDirection, LabEffectRole, LabEffectRuling,
    LabEffectVerdict,
};
use sqlx::PgPool;
use uuid::Uuid;

/// A `holds` / `causes` / `high` potassium ruling on `class_uuid`, no co-medication,
/// carrying the class's current digest and no expected revision (a new key). Shared with
/// the other class tests.
pub(crate) async fn holds(pool: &PgPool, class_uuid: Uuid) -> CreateClassLabEffectRulingRequest {
    CreateClassLabEffectRulingRequest {
        class_uuid,
        analyte_code: "potassium".into(),
        direction: LabEffectDirection::High,
        role: LabEffectRole::Causes,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::Holds,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
        expected_reach_digest: Some(digest(pool, class_uuid).await),
    }
}

/// The withdrawal of the live ruling `revision_id` on the same key as `holds`.
async fn withdraw(pool: &PgPool, class_uuid: Uuid, revision_id: i64) -> ClassLabEffectRecord {
    let mut input = holds(pool, class_uuid).await;
    input.verdict = LabEffectVerdict::Withdrawn;
    input.expected_revision_id = Some(revision_id);
    input.expected_reach_digest = None;
    create_class(pool, &input, "tester")
        .await
        .expect("withdraw")
}

/// The record's one live ruling.
fn live(record: &ClassLabEffectRecord) -> &LabEffectRuling {
    let live: Vec<_> = record
        .rulings
        .iter()
        .filter(|r| r.superseded_by.is_none())
        .collect();
    assert_eq!(live.len(), 1, "exactly one live ruling");
    live[0]
}

/// The four seeded members, sorted as the reach snapshot sorts them.
fn sorted_members(seed: &ClassSeed) -> Vec<Uuid> {
    let mut members = vec![
        seed.reading_member,
        seed.silent_member,
        seed.unread_member,
        seed.both_paths_member,
    ];
    members.sort();
    members
}

/// The members `lab_effect` lists as confirmed through `class_uuid` on potassium.
async fn confirmed_via(pool: &PgPool, class_uuid: Uuid) -> Vec<Uuid> {
    sqlx::query_scalar(
        "SELECT DISTINCT subject_uuid FROM drugref.lab_effect \
         WHERE reached_via_class_uuid = $1 AND analyte_code = 'potassium' AND confirmed \
         ORDER BY subject_uuid",
    )
    .bind(class_uuid)
    .fetch_all(pool)
    .await
    .expect("lab_effect rows")
}

/// The reach snapshot of one ruling, if any.
async fn reach(pool: &PgPool, revision_id: i64) -> Option<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT members FROM drugref.curated_lab_effect_reach WHERE curated_lab_effect_id = $1",
    )
    .bind(revision_id)
    .fetch_optional(pool)
    .await
    .expect("reach row")
}

/// How many rulings (live or not) exist on a class subject.
async fn class_rows(pool: &PgPool, class_uuid: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM drugref.curated_lab_effect WHERE subject_class_uuid = $1",
    )
    .bind(class_uuid)
    .fetch_one(pool)
    .await
    .expect("ruling count")
}

/// A `holds` creates one live class ruling (no question, the drug path's provenance),
/// confirms every member in `lab_effect`, and snapshots the four members.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_holds_confirms_every_member() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    assert_eq!(
        record.target_key,
        format!("LABCLASS:{}:potassium", seed.class_uuid)
    );
    assert_eq!(record.rulings.len(), 1);
    let ruling = live(&record);
    assert_eq!(ruling.verdict, LabEffectVerdict::Holds);
    assert_eq!(ruling.reviewed_by, "tester");
    assert_eq!(ruling.reviewed_against, seed.release);
    let (moiety, question, source): (Option<Uuid>, Option<Uuid>, String) = sqlx::query_as(
        "SELECT subject_moiety_uuid, question_uuid, source FROM drugref.curated_lab_effect \
         WHERE curated_lab_effect_id = $1",
    )
    .bind(ruling.revision_id)
    .fetch_one(&pool)
    .await
    .expect("row");
    assert_eq!((moiety, question, source.as_str()), (None, None, "DRUGREF"));
    assert_eq!(
        confirmed_via(&pool, seed.class_uuid).await,
        sorted_members(&seed)
    );
    assert_eq!(
        reach(&pool, ruling.revision_id).await,
        Some(sorted_members(&seed))
    );
}

/// A class ruling never answers a member's label reading (db/092 rule 4): the reading
/// member's own record still lists its reading as open.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_holds_leaves_member_readings_open() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    let key = format!("LABEFFECT:{}:potassium", seed.reading_member);
    let drug = crate::lab_effects::load(&pool, &key)
        .await
        .expect("drug record");
    assert!(drug.open_readings.iter().any(|r| r.role_read == "causes"));
}

/// A withdrawal takes the members' class rows away, marks nobody "no effect", and is
/// itself snapshotted.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_withdraw_removes_member_rows() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let first = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    let record = withdraw(&pool, seed.class_uuid, live(&first).revision_id).await;
    let ruling = live(&record);
    assert_eq!(ruling.verdict, LabEffectVerdict::Withdrawn);
    assert_eq!(record.rulings.len(), 2);
    assert!(confirmed_via(&pool, seed.class_uuid).await.is_empty());
    // One ruled-out role is never "no effect" (that needs all four), so the state alone
    // would prove nothing: no role may be ruled out by the withdrawal.
    let nothing_ruled_out: Option<bool> = sqlx::query_scalar(
        "SELECT bool_and(ruled_out_roles = '{}') FROM drugref.lab_effect_coverage \
         WHERE moiety_uuid = $1 AND analyte_code = 'potassium'",
    )
    .bind(seed.unread_member)
    .fetch_one(&pool)
    .await
    .expect("coverage");
    assert_eq!(nothing_ruled_out, Some(true));
    assert_eq!(
        reach(&pool, ruling.revision_id).await,
        Some(sorted_members(&seed))
    );
}

/// Withdraw, then assert `holds` again: a third row is live, with a fresh snapshot, and
/// the members are confirmed again.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_withdraw_then_reassert() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let first = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    let withdrawn = withdraw(&pool, seed.class_uuid, live(&first).revision_id).await;
    // A withdrawn key has nothing left to take back: no second withdrawal to sign.
    let mut twice = holds(&pool, seed.class_uuid).await;
    twice.verdict = LabEffectVerdict::Withdrawn;
    twice.expected_revision_id = Some(live(&withdrawn).revision_id);
    twice.expected_reach_digest = None;
    let error = create_class(&pool, &twice, "another reviewer")
        .await
        .expect_err("already withdrawn");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    let mut again = holds(&pool, seed.class_uuid).await;
    again.expected_revision_id = Some(live(&withdrawn).revision_id);
    let record = create_class(&pool, &again, "tester")
        .await
        .expect("reassert");
    assert_eq!(record.rulings.len(), 3);
    let ruling = live(&record);
    assert_eq!(ruling.verdict, LabEffectVerdict::Holds);
    assert_eq!(record.rulings[2].revision_id, ruling.revision_id);
    assert_eq!(
        reach(&pool, ruling.revision_id).await,
        Some(sorted_members(&seed))
    );
    assert_eq!(
        confirmed_via(&pool, seed.class_uuid).await,
        sorted_members(&seed)
    );
}

/// A class that reaches no drug is refused with the Python writer's message.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_without_members_is_refused() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let error = create_class(&pool, &holds(&pool, seed.empty_class_uuid).await, "tester")
        .await
        .expect_err("no members");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        error.message(),
        format!(
            "class {} reaches no drug (lab_effect_class_member): rule on its members instead",
            seed.empty_class_uuid
        )
    );
    assert_eq!(class_rows(&pool, seed.empty_class_uuid).await, 0);
}

/// A digest the membership no longer matches is a conflict.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_digest_mismatch_is_a_conflict() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut input = holds(&pool, seed.class_uuid).await;
    input.expected_reach_digest = Some("stale".into());
    let error = create_class(&pool, &input, "tester")
        .await
        .expect_err("digest");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(
        error.message(),
        "the class's members changed since this record was loaded; reload it"
    );
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 0);
}

/// The subclass's members have no potassium reading (one has none, the other only a
/// `not_an_effect` occurrence), so a new ruling there has no evidence to cite.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_without_evidence_is_a_conflict() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let error = create_class(&pool, &holds(&pool, seed.subclass_uuid).await, "tester")
        .await
        .expect_err("no evidence");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(
        error.message(),
        "no member has a label reading on this analyte; a new class ruling needs evidence"
    );
    assert_eq!(error.code(), None);
    assert_eq!(class_rows(&pool, seed.subclass_uuid).await, 0);
}

/// Taking a ruling back is allowed after the class lost every member; it cites what the
/// withdrawn ruling cited and snapshots an empty reach.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_withdraw_on_emptied_class_succeeds() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = insert_class(&pool, seed.run_id, &format!("{}-emptied", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, seed.reading_member, class).await;
    let first = create_class(&pool, &holds(&pool, class).await, "tester")
        .await
        .expect("holds");
    sqlx::query("DELETE FROM drugref.class_membership WHERE class_uuid = $1")
        .bind(class)
        .execute(&pool)
        .await
        .expect("empty the class");
    let record = withdraw(&pool, class, live(&first).revision_id).await;
    assert_eq!(record.member_count, 0);
    let ruling = live(&record);
    assert_eq!(ruling.verdict, LabEffectVerdict::Withdrawn);
    assert_eq!(ruling.reviewed_against, seed.release);
    assert_eq!(reach(&pool, ruling.revision_id).await, Some(Vec::new()));
}

/// The same ruling twice writes one row and one snapshot.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_ruling_is_idempotent() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let first = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("first");
    let mut again = holds(&pool, seed.class_uuid).await;
    again.expected_revision_id = Some(live(&first).revision_id);
    let second = create_class(&pool, &again, "tester").await.expect("second");
    assert_eq!(second.rulings.len(), 1);
    assert_eq!(live(&second).revision_id, live(&first).revision_id);
    let snapshots: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM drugref.curated_lab_effect_reach r \
         JOIN drugref.curated_lab_effect c USING (curated_lab_effect_id) \
         WHERE c.subject_class_uuid = $1",
    )
    .bind(seed.class_uuid)
    .fetch_one(&pool)
    .await
    .expect("snapshots");
    assert_eq!(snapshots, 1);
}

/// A stale form at step 3 (it expected no live row, but one exists) is the drug path's
/// stale-revision 409; the supersede-lost branch shares that code in `lab_effect_rows`.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_stale_revision_is_a_conflict() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("first");
    let error = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect_err("stale");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(
        error.message(),
        "ruling changed since this form was loaded; reload the record"
    );
    assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 1);
}

/// A stale form the other way round is the same 409, for a withdrawal too: it names a
/// revision that is no longer live, or one on a key with no ruling at all. "Taking a
/// ruling back is always allowed" skips the membership checks (step 2), never the
/// revision check (step 3). The revise also pins that a class ruling stores its onset.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_withdraw_with_stale_revision_is_a_conflict() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let first = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    let first_id = live(&first).revision_id;
    let mut revise = holds(&pool, seed.class_uuid).await;
    revise.expected_revision_id = Some(first_id);
    revise.onset_max_days = Some(14);
    let second = create_class(&pool, &revise, "tester")
        .await
        .expect("revise");
    let second_id = live(&second).revision_id;
    assert_ne!(second_id, first_id);

    // The superseded revision on its own key, then on a key with nothing to withdraw.
    for class_uuid in [seed.class_uuid, seed.subclass_uuid] {
        let mut stale = holds(&pool, class_uuid).await;
        stale.verdict = LabEffectVerdict::Withdrawn;
        stale.expected_revision_id = Some(first_id);
        stale.expected_reach_digest = None;
        let error = create_class(&pool, &stale, "tester")
            .await
            .expect_err("stale withdrawal");
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert_eq!(
            error.message(),
            "ruling changed since this form was loaded; reload the record"
        );
        assert_eq!(error.code(), Some(ApiErrorCode::StaleForm));
    }
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 2);
    assert_eq!(class_rows(&pool, seed.subclass_uuid).await, 0);
    let target = ClassLabEffectTarget {
        class_uuid: seed.class_uuid,
        analyte_code: "potassium".into(),
    };
    let record = load_class(&pool, &target).await.expect("record");
    let ruling = live(&record);
    assert_eq!(
        (ruling.revision_id, ruling.verdict, ruling.onset_max_days),
        (second_id, LabEffectVerdict::Holds, Some(14))
    );
}

/// The write itself refuses what the request's `validate()` refuses, whoever calls it:
/// the database allows a class `does_not_hold` (the Python CLI writes one), which would
/// give every member with no statement of its own "no effect" (#321).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_does_not_hold_is_refused() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut input = holds(&pool, seed.class_uuid).await;
    input.verdict = LabEffectVerdict::DoesNotHold;
    let error = create_class(&pool, &input, "tester")
        .await
        .expect_err("does_not_hold");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    assert_eq!(error.message(), "class rulings are holds or withdrawn");
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 0);
}

/// The reach snapshot is the class's membership, a carved-out member included (what
/// Python `snapshot_reach` stores and the replay compares); `lab_effect` leaves that
/// member out, and the record shows the ruling of its own that carves it out.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_holds_snapshots_a_carved_out_member() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let carved = seed.silent_member;
    insert_ruling(&pool, (None, Some(carved)), "potassium", "does_not_hold").await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "tester")
        .await
        .expect("holds");
    assert_eq!(
        reach(&pool, live(&record).revision_id).await,
        Some(sorted_members(&seed))
    );
    let mut reached = sorted_members(&seed);
    reached.retain(|member| *member != carved);
    assert_eq!(confirmed_via(&pool, seed.class_uuid).await, reached);
    let own: Vec<_> = record
        .members
        .iter()
        .find(|m| m.moiety_uuid == carved)
        .expect("member row")
        .own_rulings
        .iter()
        .map(|r| (r.verdict, r.direction, r.role, r.co_medication))
        .collect();
    assert_eq!(
        own,
        [(
            LabEffectVerdict::DoesNotHold,
            LabEffectDirection::High,
            LabEffectRole::Causes,
            CoMedication::None
        )]
    );
}

/// A co-medication naming no moiety is a 400 naming the foreign key, not a 500.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_unknown_co_medication_is_a_bad_request() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut input = holds(&pool, seed.class_uuid).await;
    input.co_medication = CoMedication::Moiety {
        uuid: Uuid::new_v4(),
    };
    let error = create_class(&pool, &input, "tester")
        .await
        .expect_err("foreign key violation");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    assert!(error
        .message()
        .contains("curated_lab_effect_co_medication_moiety_uuid_fkey"));
    assert_eq!(class_rows(&pool, seed.class_uuid).await, 0);
}
