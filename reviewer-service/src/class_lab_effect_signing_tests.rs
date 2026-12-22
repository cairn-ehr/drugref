//! Live (`#[ignore]`) tests for `class_lab_effect_signing`: each seeds its own fresh
//! class, so they rerun safely on one scratch database. The drug arm's wrong-key refusal
//! (`lab_effect_signing::lab_effect_fields`) sits here too, beside the class one, moved
//! out of `lab_effect_signing.rs` to keep that file under the 500-line cap.

use axum::http::StatusCode;
use ed25519_dalek::{Signer, SigningKey};
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectTarget, CoMedication, CreateClassLabEffectRulingRequest,
    EnrolSigningKeyRequest, LabEffectDirection, LabEffectRole, LabEffectRuling, LabEffectVerdict,
    PendingReviewSignature, PendingSignatureReason, ReviewKind, ReviewSignatureChallenge,
    ReviewSignatureQuery, SignatureStatus, SignedRevisionRecord, SubmitReviewSignatureRequest,
};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::class_lab_effect_write::create_class;
use crate::class_lab_effects_tests::{digest, pool};
use crate::lab_effect_signing::tests::seed_reviewer;
use crate::live_class_seed::{insert_class, insert_membership, insert_ruling, seed_class};
use crate::signing::{challenge, pending, submit};
use crate::signing_core::encode_hex;
use crate::signing_keys::enrol_key;

/// The message both lab-effect arms give a revision that is not the key's live row.
const NOT_CURRENT: &str = "only the current lab-effect ruling may be signed";

/// A `holds` / `causes` / `high` potassium ruling on `class_uuid` with its current digest.
async fn holds(pool: &PgPool, class_uuid: Uuid) -> CreateClassLabEffectRulingRequest {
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
        expected_no_effect_digest: None,
    }
}

/// Withdraw the live ruling `revision_id` on `class_uuid`'s potassium key.
async fn withdraw(pool: &PgPool, class_uuid: Uuid, revision_id: i64) -> ClassLabEffectRecord {
    let mut input = holds(pool, class_uuid).await;
    input.verdict = LabEffectVerdict::Withdrawn;
    input.expected_revision_id = Some(revision_id);
    input.expected_reach_digest = None;
    create_class(pool, &input, "Signer")
        .await
        .expect("withdraw")
}

/// The record's one live ruling.
fn live(record: &ClassLabEffectRecord) -> &LabEffectRuling {
    record
        .rulings
        .iter()
        .find(|r| r.superseded_by.is_none())
        .expect("a live ruling")
}

/// The pending item for one class revision, if listed.
async fn pending_item(pool: &PgPool, revision_id: i64) -> Option<PendingReviewSignature> {
    pending(pool)
        .await
        .expect("pending")
        .into_iter()
        .find(|item| item.kind == ReviewKind::ClassLabEffect && item.revision_id == revision_id)
}

/// Enrol a fresh key for a fresh reviewer; return both and the key's fingerprint.
async fn enrolled_reviewer(pool: &PgPool) -> (Uuid, SigningKey, String) {
    let reviewer_uuid = seed_reviewer(pool).await;
    // A fresh key per run: the registry refuses a second enrolment of one key.
    let key = SigningKey::from_bytes(&Sha256::digest(Uuid::new_v4().as_bytes()).into());
    let enrolled = enrol_key(
        pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Lab Signing Reviewer",
    )
    .await
    .expect("enrolled key");
    (reviewer_uuid, key, enrolled.key_fingerprint)
}

/// What db/104's view must compute for one class revision: SHA-256 (hex) of the member
/// snapshot written beside it, the members sorted and comma-joined. Computed here from
/// the snapshot row, independently of the view.
async fn snapshot_sha256(pool: &PgPool, revision_id: i64) -> String {
    let mut members: Vec<String> = sqlx::query_scalar::<_, Vec<Uuid>>(
        "SELECT members FROM drugref.curated_lab_effect_reach WHERE curated_lab_effect_id = $1",
    )
    .bind(revision_id)
    .fetch_one(pool)
    .await
    .expect("the revision's member snapshot")
    .iter()
    .map(Uuid::to_string)
    .collect();
    members.sort();
    encode_hex(&Sha256::digest(members.join(",").as_bytes()))
}

/// Challenge, sign and submit one class revision; return the class record it gives back.
/// Every class signature is made under version two and names the revision's member
/// snapshot (issue 394).
async fn sign(pool: &PgPool, target_key: &str, revision_id: i64) -> ClassLabEffectRecord {
    let (reviewer_uuid, key, key_fingerprint) = enrolled_reviewer(pool).await;
    let query = ReviewSignatureQuery {
        kind: ReviewKind::ClassLabEffect,
        target_key: target_key.into(),
        revision_id,
        key_fingerprint,
    };
    let prepared = challenge(pool, &query, reviewer_uuid)
        .await
        .expect("challenge");
    assert_eq!(prepared.target_kind, "curated_lab_effect");
    assert_eq!(prepared.payload_context, "curated_lab_effect/v2");
    let field = |name: &str| {
        prepared
            .fields
            .iter()
            .find(|field| field.name == name)
            .expect(name)
            .value
            .clone()
    };
    assert_eq!(field("subject_kind").as_deref(), Some("class"));
    assert_eq!(
        field("reach_members_sha256"),
        Some(snapshot_sha256(pool, revision_id).await),
        "the signature covers the member snapshot"
    );
    assert_eq!(field("subject_moiety_uuid"), None);
    assert_eq!(
        field("question_uuid"),
        None,
        "a class ruling cites no question"
    );
    let payload = prepared.canonical_payload().expect("payload");
    let signed = submit(
        pool,
        &SubmitReviewSignatureRequest {
            query,
            signed_at: prepared.signed_at,
            payload_digest: prepared.payload_digest,
            signature_hex: encode_hex(&key.sign(&payload).to_bytes()),
        },
        reviewer_uuid,
    )
    .await
    .expect("signature accepted");
    let SignedRevisionRecord::ClassLabEffect(record) = signed else {
        panic!("a class signature returns the class record");
    };
    record
}

/// A class `holds` is pending under its `LABCLASS:` key (class name, analyte name,
/// `holds · causes · high`), signs through challenge and submit, comes back as the class
/// record with the ruling `signed`, and leaves pending; once withdrawn, the old revision
/// may no longer be signed (409).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_ruling_is_pending_and_signs_round_trip() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "Signer")
        .await
        .expect("holds");
    let revision_id = live(&record).revision_id;
    let item = pending_item(&pool, revision_id).await.expect("pending");
    assert_eq!(
        item.target_key,
        format!("LABCLASS:{}:potassium", seed.class_uuid)
    );
    assert_eq!(item.subject_name, seed.class_name);
    assert_eq!(item.object_name, "Potassium");
    assert_eq!(item.decision, "holds · causes · high");

    let signed = sign(&pool, &item.target_key, revision_id).await;
    assert_eq!(signed.target_key, item.target_key);
    assert_eq!(live(&signed).revision_id, revision_id);
    assert_eq!(live(&signed).signature_status, SignatureStatus::Signed);
    assert!(pending_item(&pool, revision_id).await.is_none());

    // Withdraw it; the superseded `holds` row can no longer be signed.
    withdraw(&pool, seed.class_uuid, revision_id).await;
    let (reviewer_uuid, _, key_fingerprint) = enrolled_reviewer(&pool).await;
    let query = ReviewSignatureQuery {
        kind: ReviewKind::ClassLabEffect,
        target_key: item.target_key.clone(),
        revision_id,
        key_fingerprint,
    };
    let refused = challenge(&pool, &query, reviewer_uuid)
        .await
        .expect_err("superseded revision");
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert_eq!(refused.message(), NOT_CURRENT);
}

/// A class `does_not_hold` (issue 321) is pending as `does_not_hold · causes · high`,
/// signs through challenge and submit like a `holds` (the same `curated_lab_effect/v2`
/// payload; its bytes are pinned by the published class `does_not_hold` vector), and the
/// record it gives back reads it `signed`, which means the signature verified.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/104"]
async fn live_class_no_is_pending_and_signs_round_trip() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut input = holds(&pool, seed.class_uuid).await;
    input.verdict = LabEffectVerdict::DoesNotHold;
    let record = create_class(&pool, &input, "Signer")
        .await
        .expect("class no");
    let revision_id = live(&record).revision_id;
    let item = pending_item(&pool, revision_id).await.expect("pending");
    assert_eq!(item.decision, "does_not_hold · causes · high");

    let signed = sign(&pool, &item.target_key, revision_id).await;
    assert_eq!(live(&signed).verdict, LabEffectVerdict::DoesNotHold);
    assert_eq!(live(&signed).signature_status, SignatureStatus::Signed);
    assert!(pending_item(&pool, revision_id).await.is_none());
}

/// Issue 394: a class ruling signed BEFORE db/104 carries a version-one signature, which
/// does not cover the member snapshot. It must keep reading `signed` (it is checked
/// under the context recorded beside it) and must not come back as pending.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/104"]
async fn live_a_class_ruling_signed_under_v1_still_reads_signed() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "Signer")
        .await
        .expect("holds");
    let revision_id = live(&record).revision_id;
    let (reviewer_uuid, key, key_fingerprint) = enrolled_reviewer(&pool).await;
    let query = ReviewSignatureQuery {
        kind: ReviewKind::ClassLabEffect,
        target_key: record.target_key.clone(),
        revision_id,
        key_fingerprint: key_fingerprint.clone(),
    };
    // Today's challenge without the member digest is exactly the version-one payload.
    let prepared = challenge(&pool, &query, reviewer_uuid)
        .await
        .expect("challenge");
    let v1 = ReviewSignatureChallenge {
        payload_context: "curated_lab_effect/v1".into(),
        fields: prepared
            .fields
            .iter()
            .filter(|field| field.name != "reach_members_sha256")
            .cloned()
            .collect(),
        ..prepared.clone()
    };
    let payload = v1.canonical_payload().expect("a version-one payload");
    sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) \
         VALUES ('curated_lab_effect', $1, 'curated_lab_effect/v1', $2, $3, 'Ed25519', \
                 $4, $5::timestamptz)",
    )
    .bind(revision_id)
    .bind(Sha256::digest(&payload).to_vec())
    .bind(&key_fingerprint)
    .bind(key.sign(&payload).to_bytes().to_vec())
    .bind(&prepared.signed_at)
    .execute(&pool)
    .await
    .expect("a version-one signature row");

    assert!(pending_item(&pool, revision_id).await.is_none());
    let loaded = crate::class_lab_effects::load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("class record");
    assert_eq!(live(&loaded).signature_status, SignatureStatus::Signed);
}

/// #299 option 2: a signature row by an ACTIVE key over other bytes (copied from
/// another ruling, or the ruling altered under it) makes the registry read `signed`.
/// The pending list and the class record check the mathematics: both read
/// `bad_signature` until a genuine signature is added, which then confirms it.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_ruling_with_a_forged_signature_reads_bad_signature() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "Signer")
        .await
        .expect("holds");
    let revision_id = live(&record).revision_id;
    let (_, key, key_fingerprint) = enrolled_reviewer(&pool).await;
    let other_bytes = b"another ruling's payload";
    sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) \
         VALUES ('curated_lab_effect', $1, 'curated_lab_effect/v1', $2, $3, 'Ed25519', \
                 $4, now())",
    )
    .bind(revision_id)
    .bind(Sha256::digest(other_bytes).to_vec())
    .bind(&key_fingerprint)
    .bind(key.sign(other_bytes).to_bytes().to_vec())
    .execute(&pool)
    .await
    .expect("a forged signature row");

    let item = pending_item(&pool, revision_id)
        .await
        .expect("still pending");
    assert_eq!(item.pending_reason, PendingSignatureReason::BadSignature);
    assert_eq!(item.objected_signature_count, 0);
    let loaded = crate::class_lab_effects::load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("class record");
    assert_eq!(
        live(&loaded).signature_status,
        SignatureStatus::BadSignature
    );

    let signed = sign(&pool, &item.target_key, revision_id).await;
    assert_eq!(live(&signed).signature_status, SignatureStatus::Signed);
    assert!(pending_item(&pool, revision_id).await.is_none());
}

/// A withdrawal on a class that has since lost every member is pending as
/// `withdrawn · causes · high` and signs: signing is never gated on membership.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_withdrawal_signs_after_class_emptied() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = insert_class(&pool, seed.run_id, &format!("{}-emptied", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, seed.reading_member, class).await;
    let first = create_class(&pool, &holds(&pool, class).await, "Signer")
        .await
        .expect("holds");
    sqlx::query("DELETE FROM drugref.class_membership WHERE class_uuid = $1")
        .bind(class)
        .execute(&pool)
        .await
        .expect("empty the class");
    let withdrawn = withdraw(&pool, class, live(&first).revision_id).await;
    let revision_id = live(&withdrawn).revision_id;
    let item = pending_item(&pool, revision_id).await.expect("pending");
    assert_eq!(item.decision, "withdrawn · causes · high");

    let signed = sign(&pool, &item.target_key, revision_id).await;
    assert_eq!(signed.member_count, 0);
    assert_eq!(live(&signed).verdict, LabEffectVerdict::Withdrawn);
    assert_eq!(live(&signed).signature_status, SignatureStatus::Signed);
    assert!(pending_item(&pool, revision_id).await.is_none());
}

/// A live class revision asked for under ANOTHER class's key or another analyte's key,
/// and a live drug revision asked for under a class key, are refused (409), never
/// signed as if they belonged there; a class key under the drug kind is a 400.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_revision_of_another_class_is_refused() {
    let pool = pool().await;
    let class_a = seed_class(&pool).await;
    let class_b = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, class_a.class_uuid).await, "Signer")
        .await
        .expect("class A ruling");
    let revision_id = live(&record).revision_id;
    let drug_revision = insert_ruling(
        &pool,
        (None, Some(class_a.reading_member)),
        "potassium",
        "holds",
    )
    .await;
    let (reviewer_uuid, _, key_fingerprint) = enrolled_reviewer(&pool).await;
    for (class_uuid, analyte_code, revision_id) in [
        (class_b.class_uuid, "potassium", revision_id),
        (class_a.class_uuid, "sodium", revision_id),
        (class_a.class_uuid, "potassium", drug_revision),
    ] {
        let target = ClassLabEffectTarget {
            class_uuid,
            analyte_code: analyte_code.into(),
        };
        let query = ReviewSignatureQuery {
            kind: ReviewKind::ClassLabEffect,
            target_key: target.target_key(),
            revision_id,
            key_fingerprint: key_fingerprint.clone(),
        };
        let refused = challenge(&pool, &query, reviewer_uuid)
            .await
            .expect_err("not this key's live class row");
        assert_eq!(refused.status(), StatusCode::CONFLICT);
        assert_eq!(refused.message(), NOT_CURRENT);
    }

    // The class key under the drug kind does not parse as a drug key.
    let query = ReviewSignatureQuery {
        kind: ReviewKind::LabEffect,
        target_key: record.target_key.clone(),
        revision_id,
        key_fingerprint,
    };
    let refused = challenge(&pool, &query, reviewer_uuid)
        .await
        .expect_err("class key under the drug kind");
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
}

/// A live revision id asked for under ANOTHER pair's target key is refused (409),
/// never signed as if it belonged there.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_lab_effect_revision_of_another_pair_is_refused() {
    use crate::{
        lab_effect_signing::lab_effect_fields, lab_effect_write::create,
        live_lab_seed::seed_lab_effect_pair,
    };
    use reviewer_domain::{
        CoMedication, CreateLabEffectRulingRequest, LabEffectDirection, LabEffectRole,
        LabEffectVerdict,
    };
    use sqlx::postgres::PgPoolOptions;

    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("lab signing test database");
    let pair_a = seed_lab_effect_pair(&pool).await;
    let pair_b = seed_lab_effect_pair(&pool).await;
    let ruling = CreateLabEffectRulingRequest {
        target_key: pair_a.target_key.clone(),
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
    let record = create(&pool, &ruling, "Lab Signing Reviewer")
        .await
        .expect("pair A ruling");
    // Pair B's key, pair A's live revision: the row read must refuse it.
    let target =
        reviewer_domain::LabEffectTarget::parse_target_key(&pair_b.target_key).expect("pair B key");
    let mut connection = pool.acquire().await.expect("connection");
    let refused = lab_effect_fields(
        &mut connection,
        record.rulings[0].revision_id,
        &target,
        "fp",
        "2026-11-29T00:00:00.000000Z",
    )
    .await
    .expect_err("wrong pair");
    assert_eq!(refused.status(), axum::http::StatusCode::CONFLICT);
    assert_eq!(
        refused.message(),
        "only the current lab-effect ruling may be signed"
    );
}

#[path = "class_lab_effect_tamper_tests.rs"]
mod tamper_tests;
