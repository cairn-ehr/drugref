//! Live (`#[ignore]`) tests (issue 321) of two promises, both needing a database migrated
//! to `db/103`; they seed their own fresh classes. Run them with `--test-threads=1`:
//! `footprint` reads the table-wide identity sequence, and the race counts lock waiters.
//!
//! 1. A class preview leaves nothing behind: no ruling row, no reach row, the same
//!    sequence value, the same live ruling. On a new key, a revision, a withdrawal and an
//!    extension (spec 2026-12-19-drugref-class-no-effect-design.md, 5.7).
//! 2. Two overlapping writes on different targets cannot complete a drug's four roles
//!    without a preview having named it (spec 5.3). Both writes, the drug's
//!    (`lab_effect_write.rs`) and the class's (`class_lab_effect_write.rs`), must run the
//!    deferred checks (which take `db/100`'s table-wide lock) BEFORE their second
//!    coverage read. Each order is written once per write, so there is one race test per
//!    write going second: each fails if THAT write reads coverage before the lock.
//!
//! A child of `class_no_effect_tests.rs`, so it uses that file's private helpers (`no`,
//! `rule_out`, `live_on`) without widening them. That file was at its 500-line cap, so its
//! `footprint` helper and its new-key / revision footprint test moved here, verbatim.

use axum::http::StatusCode;
use reviewer_domain::{
    ApiErrorCode, CoMedication, CreateLabEffectRulingRequest, LabEffectDirection, LabEffectRole,
    LabEffectVerdict,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    create_class, live_on, no, preview_class, rule_out, Causes, Interferes, Monitoring,
    MoreDangerous,
};
use crate::{
    class_lab_effect_write_tests::{class_rows, live},
    class_lab_effects::load_class,
    class_lab_effects_tests::pool,
    decision_targets::commit_tests::live_pool,
    lab_effect_write,
    live_class_seed::{insert_membership, insert_moiety, insert_ruling_as, seed_class},
    AppError,
};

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

/// A class preview of a WITHDRAWAL leaves nothing behind. The class has all four roles
/// ruled out, so every member reads "no effect"; the preview of taking the fourth back
/// reports the losses, and the database is exactly as before: the ruling is still live.
/// (If a preview's supersede or its reach row survived, the members would silently lose
/// "no effect" or the next write's revision would be refused as stale.)
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_preview_of_a_withdrawal_leaves_nothing_behind() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let all = [Causes, MoreDangerous, Monitoring, Interferes];
    rule_out(&pool, seed.class_uuid, &all).await;
    let current = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("record");
    let mut withdraw = no(&pool, seed.class_uuid, Interferes).await;
    withdraw.verdict = LabEffectVerdict::Withdrawn;
    withdraw.expected_revision_id = Some(live_on(&current, Interferes));
    withdraw.expected_reach_digest = None;
    let before = footprint(&pool, seed.class_uuid).await;
    assert_eq!((before.0.len(), before.1.len()), (4, 4));
    let shown = preview_class(&pool, &withdraw, "tester")
        .await
        .expect("withdrawal");
    assert!(!shown.unchanged && !shown.losses.is_empty());
    assert_eq!(footprint(&pool, seed.class_uuid).await, before);
}

/// A class preview of an EXTENSION leaves nothing behind. After a drug joins the class,
/// an identical class "no" is written again to cover it (a new revision, a new reach
/// snapshot); its preview runs those steps and rolls them back: the old ruling is still
/// live, with its old snapshot that does not hold the joiner. (A surviving snapshot
/// would cover the joiner on a ruling no reviewer confirmed for it.)
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_preview_of_an_extension_leaves_nothing_behind() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    rule_out(&pool, seed.class_uuid, &[Causes]).await;
    let joiner = insert_moiety(&pool, seed.run_id, &format!("{}-f-joiner", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, joiner, seed.class_uuid).await;
    let current = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("record");
    let mut extend = no(&pool, seed.class_uuid, Causes).await; // the new reach digest
    extend.expected_revision_id = Some(live_on(&current, Causes));
    let before = footprint(&pool, seed.class_uuid).await;
    assert_eq!((before.0.len(), before.1.len()), (1, 1));
    assert!(
        !before.1[0].1.contains(&joiner),
        "the old snapshot lacks the joiner"
    );
    let shown = preview_class(&pool, &extend, "tester")
        .await
        .expect("extension");
    assert!(!shown.unchanged, "an extension would be written");
    assert_eq!(footprint(&pool, seed.class_uuid).await, before);
}

/// Which of the two overlapping writes is started second, and so commits second.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Second {
    /// The class's "no" goes second: the test bites `class_lab_effect_write.rs`'s order.
    ClassNo,
    /// The drug's own "no" goes second: the test bites `lab_effect_write.rs`'s order.
    DrugNo,
}

/// How many sessions of the pool named `app` are waiting for `db/100`'s table-wide lock.
/// That lock takes one bigint key (`objsubid = 1`); `lock_target`'s per-target advisory
/// lock takes two int keys (`objsubid = 2`), so it is never counted. Ask on a pool, NOT
/// inside the lock holder's transaction: `pg_stat_activity` is read once per transaction,
/// so a session that connected after the first poll would never be seen there.
async fn waiting_for_the_table_lock(pool: &PgPool, app: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a USING (pid) \
         WHERE l.locktype = 'advisory' AND l.objsubid = 1 AND NOT l.granted \
           AND a.application_name = $1",
    )
    .bind(app)
    .fetch_one(pool)
    .await
    .expect("lock waiters")
}

/// Poll until `count` sessions of `app` wait for the table-wide lock (about 10 s at most).
async fn until_waiting(pool: &PgPool, app: &str, count: i64) {
    for _ in 0..200 {
        if waiting_for_the_table_lock(pool, app).await == count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    panic!("{count} write(s) never reached the table-wide lock");
}

/// The race behind both tests below. The drug (the seed's reading member) has its own
/// "no" on `more_dangerous` and `monitoring`. Two writes, both without a digest (their
/// reviewers were shown no gain), would each add one more role: the class's "no" on
/// `interferes` (its snapshot holds the drug) and the drug's own "no" on `causes`.
/// Together they make four. In order:
///
/// 1. The test holds `db/100`'s table-wide lock on its own connection.
/// 2. It starts the write that goes first and waits until it is blocked on that lock
///    (it has inserted its row and stands at its deferred checks).
/// 3. It starts the `second` write and waits until it is blocked behind the first.
/// 4. It releases the lock. PostgreSQL grants a contended lock in queue order, so the
///    first write runs its coverage read, sees three roles (the second's row is not
///    committed), finds no gain and commits. Only then does the second get the lock; its
///    coverage read now sees the first's row, finds the drug gains "no effect", and its
///    missing digest makes it the `no_effect_changed` 409, writing nothing.
///
/// If the second write read coverage BEFORE the lock (the wrong order), it would have
/// read while the first was uncommitted, found three roles, and committed too: the drug
/// would read "no effect" to a patient-facing reader although no preview ever named it.
async fn overlapping_writes(second: Second) {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.reading_member;
    for role in ["more_dangerous", "monitoring"] {
        insert_ruling_as(
            &pool,
            (None, Some(drug)),
            "potassium",
            role,
            "does_not_hold",
        )
        .await;
    }
    let class_no = no(&pool, seed.class_uuid, Interferes).await;
    let drug_no = CreateLabEffectRulingRequest {
        target_key: format!("LABEFFECT:{drug}:potassium"),
        direction: LabEffectDirection::High,
        role: LabEffectRole::Causes,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::DoesNotHold,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
        expected_no_effect_digest: None,
    };
    assert_eq!(class_no.expected_no_effect_digest, None);

    // The writes share a two-session pool with a name of its own, so only they are counted.
    let writers = live_pool().await;
    let app = writers
        .connect_options()
        .get_application_name()
        .map(str::to_owned);
    let app = app.expect("the writers' application_name");
    let mut holder = pool.begin().await.expect("holder transaction");
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('drugref.single_live.curated_lab_effect', 0))",
    )
    .execute(&mut *holder)
    .await
    .expect("table-wide lock");
    let class_write = {
        let writers = writers.clone();
        async move {
            create_class(&writers, &class_no, "tester")
                .await
                .map(|_| ())
        }
    };
    let drug_write = {
        let writers = writers.clone();
        async move {
            lab_effect_write::create(&writers, &drug_no, "tester")
                .await
                .map(|_| ())
        }
    };
    let (first, later) = match second {
        Second::ClassNo => {
            let first = tokio::spawn(drug_write);
            until_waiting(&pool, &app, 1).await;
            (first, tokio::spawn(class_write))
        }
        Second::DrugNo => {
            let first = tokio::spawn(class_write);
            until_waiting(&pool, &app, 1).await;
            (first, tokio::spawn(drug_write))
        }
    };
    until_waiting(&pool, &app, 2).await;
    holder.commit().await.expect("release the table-wide lock");
    let first: Result<(), AppError> = first.await.expect("first write task");
    let later: Result<(), AppError> = later.await.expect("second write task");

    first.expect("the first write sees three roles and commits");
    let error = later.expect_err("the second write must see the first's role and be refused");
    assert_eq!(error.status(), StatusCode::CONFLICT);
    assert_eq!(error.code(), Some(ApiErrorCode::NoEffectChanged));
    // Exactly the first write's row was added: the drug's own two plus one, or the class's.
    let own: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM drugref.curated_lab_effect WHERE subject_moiety_uuid = $1",
    )
    .bind(drug)
    .fetch_one(&pool)
    .await
    .expect("own rulings");
    let class = class_rows(&pool, seed.class_uuid).await;
    let expected = match second {
        Second::ClassNo => (3, 0),
        Second::DrugNo => (2, 1),
    };
    assert_eq!((own, class), expected, "only the first write committed");
    let ruled_out: bool = sqlx::query_scalar(
        "SELECT all_roles_ruled_out FROM drugref.lab_effect_coverage \
         WHERE moiety_uuid = $1 AND analyte_code = 'potassium' AND direction = 'high'",
    )
    .bind(drug)
    .fetch_one(&pool)
    .await
    .expect("coverage");
    assert!(!ruled_out, "no drug reaches four roles unseen");
}

/// The drug's own "no" commits first; the class's "no", started second, sees it and is
/// refused. Fails if `class_lab_effect_write.rs` reads coverage before the table-wide
/// lock: then every member it completes would read "no effect" with no preview naming it.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_overlapping_writes_refuse_the_class_no_that_goes_second() {
    overlapping_writes(Second::ClassNo).await;
}

/// The class's "no" commits first; the drug's own "no", started second, sees it and is
/// refused. Fails if `lab_effect_write.rs` reads coverage before the table-wide lock:
/// then the drug would read "no effect" with no preview naming it.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_overlapping_writes_refuse_the_drug_no_that_goes_second() {
    overlapping_writes(Second::DrugNo).await;
}
