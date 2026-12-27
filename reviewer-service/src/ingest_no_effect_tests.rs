//! Tests of the ingest-made "no effect" list and its confirmation (#406).
//!
//! The live (`#[ignore]`) tests need a database migrated to `db/110`. Each makes its own
//! finding the way `db/105` route 3 does: a drug's four roles are ruled out while a class
//! "holds" masks them, then an ingest run takes the drug out of the class. The list is the
//! whole database's, so every test looks up its own drug and leaves nothing unseen.

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use reviewer_domain::{
    ApiErrorCode, CoMedication, ConfirmIngestNoEffectRequest, IngestNoEffectConfirmation,
    IngestNoEffectFinding, IngestNoEffectList, LabEffectDirection, LabEffectRole, LabEffectVerdict,
};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{confirm, digest_of, list};
use crate::{
    lab_effect_rows::{insert_ruling, RulingSubject, RulingValues},
    live_class_seed::{insert_class, insert_membership, insert_moiety},
    live_graded_seed::live_pool,
    router,
    router_session_tests::{seed_reviewer, seed_session},
    store, AppState,
};

/// The digest names the set: order-free, and another set has another digest. The first
/// value is `printf 7,12 | sha256sum`, so the spelling is pinned, not only compared.
#[test]
fn the_digest_names_the_set_of_findings() {
    let digest = digest_of([12, 7]);
    assert_eq!(
        digest,
        "49c11943dc5b88d723add19ca56e0a634750413725f69aaae154d7d3a5ee2b59"
    );
    assert_eq!(digest, digest_of([7, 12]));
    assert_ne!(digest, digest_of([7]));
    assert_ne!(digest_of([1, 23]), digest_of([12, 3]));
}

/// Open an ingest run and return its id (its "before" record is taken now, `db/105`).
async fn open_run(pool: &PgPool) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) \
         VALUES ('MED-RT', $1, 'deadbeef', 'medrt_run') RETURNING ingest_run_id",
    )
    .bind(format!("live-no-effect-{}", Uuid::new_v4().simple()))
    .fetch_one(pool)
    .await
    .expect("ingest run")
}

/// Stamp the run finished; `db/105` writes its findings at this commit.
async fn finish_run(pool: &PgPool, run_id: i64) {
    sqlx::query("UPDATE drugref.ingest_run SET finished_at = now() WHERE ingest_run_id = $1")
        .bind(run_id)
        .execute(pool)
        .await
        .expect("finish run");
}

/// Make one drug read "no effect" on potassium/high by an ingest and nothing else.
/// Returns the drug and the run that did it.
async fn seed_finding(pool: &PgPool) -> (Uuid, i64) {
    let first = open_run(pool).await;
    let name = format!("live-no-effect-{}", Uuid::new_v4().simple());
    let drug = insert_moiety(pool, first, &name).await;
    let class = insert_class(pool, first, &name).await;
    insert_membership(pool, first, drug, class).await;
    let mut transaction = pool.begin().await.expect("transaction");
    let own = [
        LabEffectRole::Causes,
        LabEffectRole::MoreDangerous,
        LabEffectRole::Monitoring,
        LabEffectRole::Interferes,
    ]
    .map(|role| {
        let no = LabEffectVerdict::DoesNotHold;
        (
            RulingSubject::Moiety(drug),
            LabEffectDirection::High,
            role,
            no,
        )
    });
    let mask = (
        RulingSubject::Class(class),
        LabEffectDirection::Unspecified,
        LabEffectRole::Causes,
        LabEffectVerdict::Holds,
    );
    for (subject, direction, role, verdict) in own.into_iter().chain([mask]) {
        let values = RulingValues {
            analyte_code: "potassium",
            direction,
            role,
            co_medication: CoMedication::None,
            verdict,
            onset_min_days: None,
            onset_max_days: None,
            method: None,
        };
        insert_ruling(&mut transaction, subject, &values, None, "t", "r", None)
            .await
            .expect("ruling");
    }
    transaction.commit().await.expect("commit rulings");
    finish_run(pool, first).await;

    let leaving = open_run(pool).await;
    sqlx::query("DELETE FROM drugref.class_membership WHERE moiety_uuid = $1")
        .bind(drug)
        .execute(pool)
        .await
        .expect("the drug leaves the class");
    finish_run(pool, leaving).await;
    (drug, leaving)
}

/// The findings of one drug in the whole database's list.
fn of_drug(list: &IngestNoEffectList, drug: Uuid) -> Vec<&IngestNoEffectFinding> {
    list.findings
        .iter()
        .filter(|finding| finding.moiety_uuid == drug)
        .collect()
}

/// Who a drug's findings were recorded as seen by: (name, account).
async fn seen_by(pool: &PgPool, drug: Uuid) -> Vec<(String, Option<Uuid>)> {
    sqlx::query_as(
        "SELECT s.seen_by, s.reviewer_uuid FROM drugref.ingest_no_effect_seen s \
         JOIN drugref.ingest_no_effect_finding f USING (finding_id) \
         WHERE f.moiety_uuid = $1",
    )
    .bind(drug)
    .fetch_all(pool)
    .await
    .expect("seen records")
}

/// Send one authenticated request through the real router.
async fn send(
    pool: &PgPool,
    method: Method,
    path: &str,
    token: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or_else(Body::empty, |json| Body::from(json.to_string())))
        .expect("request");
    let response = router(AppState::new(pool.clone()))
        .oneshot(request)
        .await
        .expect("the router never fails");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 16 * 1024 * 1024)
        .await
        .expect("body");
    (status, bytes.to_vec())
}

/// The whole path as the app takes it: the finding is listed with its run, a reviewer
/// confirms the list, and the record names the ACCOUNT OF THE SESSION, although the
/// request also carries somebody else's name. Afterwards nothing is unseen, and the drug
/// still reads "no effect": seeing is not ruling.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/110"]
async fn live_the_list_is_confirmed_under_the_login() {
    let pool = live_pool().await;
    let (drug, run_id) = seed_finding(&pool).await;
    let reviewer = seed_reviewer(&pool, "reviewer", true).await;
    let token = seed_session(&pool, reviewer, 1).await;

    let (status, body) = send(&pool, Method::GET, "/v1/ingest-no-effect", &token, None).await;
    assert_eq!(status, StatusCode::OK);
    let shown: IngestNoEffectList = serde_json::from_slice(&body).expect("list");
    let ours = of_drug(&shown, drug);
    assert_eq!(ours.len(), 1);
    assert_eq!(ours[0].ingest_run_id, run_id);
    assert_eq!(ours[0].source, "MED-RT");
    assert_eq!(ours[0].analyte_code, "potassium");
    assert_eq!(ours[0].direction, LabEffectDirection::High);
    // No label was read and no question was ever registered for this drug.
    assert!(!ours[0].label_read);
    assert_eq!(ours[0].drug_target_key, None);

    let body = serde_json::json!({"expectedDigest": shown.digest, "seenBy": "Dr Somebody Else"});
    let path = "/v1/ingest-no-effect/confirmations";
    let (status, body) = send(&pool, Method::POST, path, &token, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    let done: IngestNoEffectConfirmation = serde_json::from_slice(&body).expect("confirmation");
    assert_eq!(done.recorded as usize, shown.findings.len());
    assert_eq!(done.seen_by, "Session Test Reviewer");
    assert_eq!(
        seen_by(&pool, drug).await,
        [("Session Test Reviewer".to_owned(), Some(reviewer))]
    );
    assert!(of_drug(&list(&pool).await.expect("list"), drug).is_empty());
    let state: String = sqlx::query_scalar(
        "SELECT state FROM drugref.lab_effect_coverage \
         WHERE moiety_uuid = $1 AND analyte_code = 'potassium' AND direction = 'high'",
    )
    .bind(drug)
    .fetch_one(&pool)
    .await
    .expect("coverage");
    assert_eq!(state, "ruled_no_effect");
}

/// Nobody can vouch for a list they were not shown: an ingest that finishes after the list
/// was read makes the confirmation a `stale_form` refusal that writes nothing. Confirming
/// the new list passes, and confirming it again is refused.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/110"]
async fn live_a_list_that_changed_is_refused() {
    let pool = live_pool().await;
    let reviewer_uuid = seed_reviewer(&pool, "reviewer", true).await;
    let token = seed_session(&pool, reviewer_uuid, 1).await;
    let reviewer = store::authenticate(&pool, &token)
        .await
        .expect("session")
        .reviewer;
    let naming = |digest: String| ConfirmIngestNoEffectRequest {
        expected_digest: digest,
    };
    let (first, _) = seed_finding(&pool).await;
    let shown = naming(list(&pool).await.expect("list").digest);
    let (second, _) = seed_finding(&pool).await;

    let refused = confirm(&pool, &shown, &reviewer)
        .await
        .expect_err("changed");
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert_eq!(refused.code(), Some(ApiErrorCode::StaleForm));
    let now = list(&pool).await.expect("list");
    for drug in [first, second] {
        assert!(seen_by(&pool, drug).await.is_empty());
        assert_eq!(of_drug(&now, drug).len(), 1);
    }

    let now = naming(now.digest);
    confirm(&pool, &now, &reviewer).await.expect("confirmed");
    let again = confirm(&pool, &now, &reviewer)
        .await
        .expect_err("nothing left");
    assert_eq!(again.code(), Some(ApiErrorCode::StaleForm));
}

/// Two reviewers confirm the same list at the same moment: one record per finding, all
/// under the one who is told so, and the other is refused rather than told "recorded".
/// The race is forced: a transaction holds the finding's key until both have started.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/110"]
async fn live_two_reviewers_confirming_at_once_leave_one_record() {
    let pool = live_pool().await;
    let (drug, _) = seed_finding(&pool).await;
    let shown = list(&pool).await.expect("list");
    let finding_id = of_drug(&shown, drug)[0].finding_id;
    let input = ConfirmIngestNoEffectRequest {
        expected_digest: shown.digest,
    };
    let reviewer_uuid = seed_reviewer(&pool, "reviewer", true).await;
    let token = seed_session(&pool, reviewer_uuid, 1).await;
    let reviewer = store::authenticate(&pool, &token)
        .await
        .expect("session")
        .reviewer;

    // The other reviewer's write, not yet committed: this one's read cannot see it.
    let mut other = pool.begin().await.expect("transaction");
    sqlx::query(
        "INSERT INTO drugref.ingest_no_effect_seen (finding_id, seen_by) VALUES ($1, 'Dr First')",
    )
    .bind(finding_id)
    .execute(&mut *other)
    .await
    .expect("first record");
    let commit_first = async {
        // Commit only once the confirmation waits on the key.
        for _ in 0..200 {
            // `pg_locks` and not `pg_stat_activity`: a transaction sees only its first
            // reading of the latter.
            let waiting: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE NOT granted \
                 AND transactionid = pg_current_xact_id()::xid)",
            )
            .fetch_one(&mut *other)
            .await
            .expect("activity");
            if waiting {
                other.commit().await.expect("commit first");
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the confirmation never waited for the first one");
    };
    let (outcome, ()) = tokio::join!(confirm(&pool, &input, &reviewer), commit_first);

    let refused = outcome.expect_err("the other reviewer was first");
    assert_eq!(refused.code(), Some(ApiErrorCode::StaleForm));
    assert_eq!(seen_by(&pool, drug).await, [("Dr First".to_owned(), None)]);
}
