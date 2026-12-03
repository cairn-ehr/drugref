//! Live (`#[ignore]`) test of the GUI ack-signing batch (#284), moved out of
//! `ack_signing.rs` to keep that module under the ~500-line cap.

use axum::http::StatusCode;
use ed25519_dalek::{Signer, SigningKey};
use reviewer_domain::{
    AckSignature, AckSignatureQuery, AcknowledgeDepartureRequest, AdministrativeSigningKeyStatus,
    EnrolSigningKeyRequest, RuleGrain, SignatureStatus, SubmitAckSignaturesRequest,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::ack_signing::{challenges, submit, unsigned};
use crate::live_graded_seed::{live_pool, seed_gui_moiety_ruling};
use crate::signing_core::encode_hex;
use crate::signing_keys::enrol_key;

/// The GUI path end to end (#284): an acknowledged departure is listed unsigned,
/// a batch of two is prepared and signed with an enrolled key, and the acks then
/// read `signed`. A batch with one stale digest or one forged signature records
/// none of its signatures, a signature row copied onto another ack lists that ack
/// as `bad_signature` (#299), and a retried batch is refused. Last, a compromised
/// key's valid signature never confirms an ack, even beside a trusted key's row.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_ack_is_signed_in_a_batch() {
    let pool = live_pool().await;
    let seeded = seed_gui_moiety_ruling(&pool).await;
    sqlx::query("DELETE FROM drugref.class_membership WHERE moiety_uuid = $1")
        .bind(seeded.partner)
        .execute(&pool)
        .await
        .expect("partner leaves");
    let ruling_id: i64 = sqlx::query_scalar(
        "SELECT curated_interaction_id FROM drugref.curated_interaction \
         WHERE subject_moiety_uuid = $1 AND superseded_by IS NULL",
    )
    .bind(seeded.subject)
    .fetch_one(&pool)
    .await
    .expect("ruling");
    crate::departures::acknowledge(
        &pool,
        &AcknowledgeDepartureRequest {
            rule_grain: RuleGrain::MoietyRule,
            ruling_id,
            moiety_uuid: seeded.partner,
            rationale: "Partner reclassified upstream".into(),
        },
        "Ack Signer",
    )
    .await
    .expect("acknowledgement");
    let listed = unsigned(&pool).await.expect("unsigned acks");
    let ours = listed
        .iter()
        .find(|ack| ack.partner_moiety_name == "Partner" && ack.reviewed_by == "Ack Signer")
        .expect("our ack is unsigned");
    assert_eq!(ours.signature_status, SignatureStatus::Unsigned);
    assert_eq!(ours.subject_name, "Subject");
    let ack_id = ours.ack_id;

    let reviewer_uuid = Uuid::new_v4();
    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(reviewer_uuid)
        .bind(format!("t{}", reviewer_uuid.simple()))
        .execute(&pool)
        .await
        .expect("test reviewer");
    sqlx::query(
        "INSERT INTO drugref.reviewer_profile \
         (reviewer_uuid, full_name, role, active, recorded_by) \
         VALUES ($1, 'Ack Signer', 'reviewer', true, $1)",
    )
    .bind(reviewer_uuid)
    .execute(&pool)
    .await
    .expect("test reviewer profile");
    let seed: [u8; 32] = Sha256::digest(reviewer_uuid.as_bytes()).into();
    let key = SigningKey::from_bytes(&seed);
    let enrolled = enrol_key(
        &pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Ack Signer",
    )
    .await
    .expect("enrolled key");

    // The stayer leaves too: a second ack, so the batch can be half bad. A
    // keeper joins first: a memberless class records reviewed_against from a
    // FINISHED run (db/087), which a scratch database lacks.
    let keeper = Uuid::new_v4();
    sqlx::query(
        "WITH run AS (SELECT ingest_run_id FROM drugref.ingest_run \
                      WHERE upstream_release = $3), \
         moiety AS (INSERT INTO drugref.substance_moiety \
                    (moiety_uuid, display_name, first_seen_ingest) \
                    SELECT $1, 'Keeper', ingest_run_id FROM run RETURNING moiety_uuid) \
         INSERT INTO drugref.class_membership \
         (moiety_uuid, class_uuid, relationship, ingest_run) \
         SELECT moiety_uuid, $2, 'has_MoA', ingest_run_id FROM moiety, run",
    )
    .bind(keeper)
    .bind(seeded.object_class)
    .bind(&seeded.release)
    .execute(&pool)
    .await
    .expect("keeper joins");
    sqlx::query("DELETE FROM drugref.class_membership WHERE moiety_uuid = $1")
        .bind(seeded.stayer)
        .execute(&pool)
        .await
        .expect("stayer leaves");
    crate::departures::acknowledge(
        &pool,
        &AcknowledgeDepartureRequest {
            rule_grain: RuleGrain::MoietyRule,
            ruling_id,
            moiety_uuid: seeded.stayer,
            rationale: "Stayer reclassified upstream".into(),
        },
        "Ack Signer",
    )
    .await
    .expect("second acknowledgement");
    let second = unsigned(&pool)
        .await
        .expect("unsigned acks")
        .into_iter()
        .find(|ack| ack.partner_moiety_name == "Stayer" && ack.reviewed_by == "Ack Signer")
        .expect("the second ack is unsigned")
        .ack_id;

    let ids = vec![ack_id, second];
    let query = AckSignatureQuery {
        ack_ids: ids.clone(),
        key_fingerprint: enrolled.key_fingerprint.clone(),
    };
    let prepared = challenges(&pool, &query, reviewer_uuid)
        .await
        .expect("challenges");
    let payloads: Vec<Vec<u8>> = prepared
        .challenges
        .iter()
        .map(|c| c.canonical_payload().expect("payload"))
        .collect();
    let good = |slot: usize| AckSignature {
        ack_id: ids[slot],
        payload_digest: prepared.challenges[slot].payload_digest.clone(),
        signature_hex: encode_hex(&key.sign(&payloads[slot]).to_bytes()),
    };
    let request = |second: AckSignature| SubmitAckSignaturesRequest {
        query: query.clone(),
        signed_at: prepared.signed_at.clone(),
        signatures: vec![good(0), second],
    };
    let recorded = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM drugref.assertion_signature \
             WHERE target_kind = 'graded_pair_departure_ack' AND target_id = ANY($1)",
        )
        .bind(&ids)
        .fetch_one(&pool)
        .await
        .expect("signature count")
    };

    // One bad slot after a good one records NOTHING: the batch is all or none.
    let stale = submit(
        &pool,
        &request(AckSignature {
            payload_digest: "0".repeat(64),
            ..good(1)
        }),
        reviewer_uuid,
    )
    .await
    .expect_err("a stale digest is refused");
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(recorded().await, 0);
    let forged = submit(
        &pool,
        &request(AckSignature {
            signature_hex: encode_hex(&key.sign(&payloads[0]).to_bytes()),
            ..good(1)
        }),
        reviewer_uuid,
    )
    .await
    .expect_err("a signature over other bytes is refused");
    assert_eq!(forged.status(), StatusCode::BAD_REQUEST);
    assert_eq!(recorded().await, 0);

    // #299: a writer with database access copies the first ack's signature onto the
    // second. The registry now reads the second `signed` (an active key signed it);
    // the list checks the mathematics and shows it as `bad_signature`.
    sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) \
         VALUES ('graded_pair_departure_ack', $1, 'graded_pair_departure_ack/v1', $2, $3, \
                 'Ed25519', $4, $5::timestamptz)",
    )
    .bind(second)
    .bind(Sha256::digest(&payloads[0]).to_vec())
    .bind(&enrolled.key_fingerprint)
    .bind(key.sign(&payloads[0]).to_bytes().to_vec())
    .bind(&prepared.signed_at)
    .execute(&pool)
    .await
    .expect("a copied signature row");
    let listed = unsigned(&pool).await.expect("unsigned acks");
    let status_of = |id: i64| {
        listed
            .iter()
            .find(|ack| ack.ack_id == id)
            .map(|ack| ack.signature_status)
    };
    assert_eq!(status_of(second), Some(SignatureStatus::BadSignature));
    assert_eq!(status_of(ack_id), Some(SignatureStatus::Unsigned));

    let done = submit(&pool, &request(good(1)), reviewer_uuid)
        .await
        .expect("signed");
    assert_eq!(done.recorded, 2);
    let again = submit(&pool, &request(good(1)), reviewer_uuid)
        .await
        .expect_err("a retried batch is refused");
    assert_eq!(again.status(), StatusCode::CONFLICT);
    // The batch's two plus the copied row, which stays on file (insert-only).
    assert_eq!(recorded().await, 3);
    let status: String = sqlx::query_scalar(
        "SELECT signature_status FROM drugref.departure_ack_signature WHERE ack_id = $1",
    )
    .bind(ack_id)
    .fetch_one(&pool)
    .await
    .expect("status");
    assert_eq!(status, "signed");
    assert!(!unsigned(&pool)
        .await
        .expect("unsigned acks")
        .iter()
        .any(|ack| ids.contains(&ack.ack_id)));

    // The threat db/098 exists for. The key that signed both acks is compromised, so
    // the registry objects to its (still mathematically valid) signatures...
    let administrator_uuid = Uuid::new_v4();
    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(administrator_uuid)
        .bind(format!(
            "{}{}",
            crate::live_accounts::TEST_ADMIN_PREFIX,
            administrator_uuid.simple()
        ))
        .execute(&pool)
        .await
        .expect("test administrator");
    sqlx::query(
        "INSERT INTO drugref.reviewer_profile \
         (reviewer_uuid, full_name, role, active, recorded_by) \
         VALUES ($1, 'Ack Administrator', 'administrator', true, $1)",
    )
    .bind(administrator_uuid)
    .execute(&pool)
    .await
    .expect("test administrator profile");
    crate::trust::administer(
        &pool,
        &enrolled.key_fingerprint,
        AdministrativeSigningKeyStatus::Compromised,
        administrator_uuid,
        "Ack Administrator",
    )
    .await
    .expect("compromised");
    let listed = unsigned(&pool).await.expect("unsigned acks");
    let status_of = |id: i64| {
        listed
            .iter()
            .find(|ack| ack.ack_id == id)
            .map(|ack| ack.signature_status)
    };
    assert_eq!(status_of(ack_id), Some(SignatureStatus::SignedByRevokedKey));

    // ...and a writer adds a row under a trusted (active) key that verifies over
    // nothing here. The registry reads the ack `signed` again; the only signature
    // that verifies is the compromised one, which must not confirm it.
    let trusted_seed: [u8; 32] = Sha256::digest(administrator_uuid.as_bytes()).into();
    let trusted = SigningKey::from_bytes(&trusted_seed);
    let trusted_fingerprint = enrol_key(
        &pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(trusted.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Ack Signer",
    )
    .await
    .expect("a second, active key")
    .key_fingerprint;
    sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) \
         VALUES ('graded_pair_departure_ack', $1, 'graded_pair_departure_ack/v1', $2, $3, \
                 'Ed25519', $4, $5::timestamptz)",
    )
    .bind(ack_id)
    .bind(Sha256::digest(&payloads[1]).to_vec())
    .bind(&trusted_fingerprint)
    .bind(trusted.sign(&payloads[1]).to_bytes().to_vec())
    .bind(&prepared.signed_at)
    .execute(&pool)
    .await
    .expect("a forged row under a trusted key");
    let listed = unsigned(&pool).await.expect("unsigned acks");
    assert_eq!(
        listed
            .iter()
            .find(|ack| ack.ack_id == ack_id)
            .map(|ack| ack.signature_status),
        Some(SignatureStatus::BadSignature)
    );
}
