//! Live (`#[ignore]`) test of ruling signing end to end, moved out of `signing.rs`
//! to keep that module under the ~500-line cap (#298).

use ed25519_dalek::{Signer, SigningKey};
use reviewer_domain::{
    AdministrativeSigningKeyStatus, CreateReviewDecisionRequest, EnrolSigningKeyRequest,
    EvidenceGrade, PendingSignatureReason, ReviewDecision, ReviewKind, ReviewRecordQuery,
    ReviewSignatureQuery, Severity, SignatureStatus, SubmitReviewSignatureRequest,
};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

use crate::signing::{challenge, pending, submit};
use crate::signing_core::encode_hex;
use crate::signing_keys::{enrol_key, list_keys, replace_key};

/// Exercise enrolment, resume discovery, challenge, verification, and insertion.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_detached_signing_round_trip() {
    let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("review signing test database");
    // Held to the end of the test: its administrator must not appear while the
    // administration test needs none (#282).
    let _serialised = crate::live_accounts::serialise(&database_url).await;
    let reviewer_uuid = Uuid::new_v4();
    let subject_uuid = Uuid::new_v4();
    let object_uuid = Uuid::new_v4();
    let question_uuid = Uuid::new_v4();
    let username = format!("t{}", reviewer_uuid.simple());
    let target_key = format!("MOIETY:{subject_uuid}/CLASS:{object_uuid}/CI_AXIS:CI_PE");
    let release = format!("review-signing-test-{question_uuid}");

    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(reviewer_uuid)
        .bind(username)
        .execute(&pool)
        .await
        .expect("test reviewer");
    sqlx::query(
        "INSERT INTO drugref.reviewer_profile \
         (reviewer_uuid, full_name, role, active, recorded_by) \
         VALUES ($1, 'Signing Reviewer', 'reviewer', true, $1)",
    )
    .bind(reviewer_uuid)
    .execute(&pool)
    .await
    .expect("test reviewer profile");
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
         VALUES ($1, 'Trust Administrator', 'administrator', true, $1)",
    )
    .bind(administrator_uuid)
    .execute(&pool)
    .await
    .expect("test administrator profile");
    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run \
         (source, upstream_release, source_checksum, writer) \
         VALUES ('MED-RT', $1, 'deadbeef', 'medrt_run') RETURNING ingest_run_id",
    )
    .bind(&release)
    .fetch_one(&pool)
    .await
    .expect("test ingest run");
    sqlx::query(
        "INSERT INTO drugref.substance_moiety \
         (moiety_uuid, display_name, first_seen_ingest) VALUES ($1, 'Signing moiety', $2)",
    )
    .bind(subject_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test moiety");
    sqlx::query(
        "INSERT INTO drugref.substance_class \
         (class_uuid, source, source_code, class_name, concept_type, first_seen_ingest) \
         VALUES ($1, 'MED-RT', $2, 'Signing class', 'PE', $3)",
    )
    .bind(object_uuid)
    .bind(format!("N{}", object_uuid.simple()))
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test class");
    sqlx::query(
        "INSERT INTO drugref.class_contraindication \
         (subject_moiety_uuid, object_class_uuid, relationship, source, ingest_run) \
         VALUES ($1, $2, 'CI_PE', 'MED-RT', $3)",
    )
    .bind(subject_uuid)
    .bind(object_uuid)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test candidate");
    sqlx::query(
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) VALUES ($1, 'uncurated_interaction_rule', $2, \
          'Test signing?', $3, $3)",
    )
    .bind(question_uuid)
    .bind(&target_key)
    .bind(run_id)
    .execute(&pool)
    .await
    .expect("test question");
    let decision = crate::decisions::create(
        &pool,
        &CreateReviewDecisionRequest {
            kind: ReviewKind::InteractionRule,
            target_key: target_key.clone(),
            decision: ReviewDecision::Applies,
            severity: Some(Severity::Major),
            mechanism: Some("Test mechanism".into()),
            management: Some("Test management".into()),
            evidence_grade: Some(EvidenceGrade::Established),
            expected_revision_id: None,
        },
        "Signing Reviewer",
    )
    .await
    .expect("test decision");
    let revision_id = decision.current_revision_id.expect("current revision");
    assert!(pending(&pool)
        .await
        .expect("pending queue")
        .iter()
        .any(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id));

    let signing_seed: [u8; 32] = Sha256::digest(reviewer_uuid.as_bytes()).into();
    let signing_key = SigningKey::from_bytes(&signing_seed);
    let public_key_hex = encode_hex(signing_key.verifying_key().as_bytes());
    let enrolled = enrol_key(
        &pool,
        &EnrolSigningKeyRequest { public_key_hex },
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("enrolled key");
    let unused_seed: [u8; 32] = Sha256::digest(question_uuid.as_bytes()).into();
    let unused_key = SigningKey::from_bytes(&unused_seed);
    let unused = enrol_key(
        &pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(unused_key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("unused enrolled key");
    let other_reviewer_uuid = Uuid::new_v4();
    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(other_reviewer_uuid)
        .bind(format!("t{}", other_reviewer_uuid.simple()))
        .execute(&pool)
        .await
        .expect("other test reviewer");
    assert!(replace_key(
        &pool,
        &unused.key_fingerprint,
        other_reviewer_uuid,
        "Other Reviewer",
    )
    .await
    .is_err());
    let unused_replacement = replace_key(
        &pool,
        &unused.key_fingerprint,
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("unused key replacement");
    assert_eq!(unused_replacement.preserved_signature_count, 0);
    assert_eq!(
        replace_key(
            &pool,
            &unused.key_fingerprint,
            reviewer_uuid,
            "Signing Reviewer",
        )
        .await
        .expect("idempotent unused-key replacement")
        .preserved_signature_count,
        0
    );
    // #299 option 2: a row by the ACTIVE key over other bytes (copied from another
    // ruling, or the ruling altered under it). The registry now reads `signed`; the
    // pending list and the history check the mathematics and read `bad_signature`.
    forge(&pool, revision_id, &enrolled.key_fingerprint, &signing_key).await;
    let forged = pending(&pool)
        .await
        .expect("pending with a forged row")
        .into_iter()
        .find(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id)
        .expect("a ruling whose signature does not verify stays pending");
    assert_eq!(forged.pending_reason, PendingSignatureReason::BadSignature);
    assert_eq!(forged.objected_signature_count, 0);
    let record_query = ReviewRecordQuery {
        kind: ReviewKind::InteractionRule,
        target_key: target_key.clone(),
    };
    let history = crate::decisions::load(&pool, &record_query)
        .await
        .expect("history with a forged row");
    assert_eq!(
        history.history[0].signature_status,
        SignatureStatus::BadSignature
    );

    let query = ReviewSignatureQuery {
        kind: ReviewKind::InteractionRule,
        target_key: target_key.clone(),
        revision_id,
        key_fingerprint: enrolled.key_fingerprint.clone(),
    };
    let initial_challenge = challenge(&pool, &query, reviewer_uuid)
        .await
        .expect("signing challenge");
    let payload = initial_challenge
        .canonical_payload()
        .expect("canonical payload");
    let signed = submit(
        &pool,
        &SubmitReviewSignatureRequest {
            query,
            signed_at: initial_challenge.signed_at,
            payload_digest: initial_challenge.payload_digest,
            signature_hex: encode_hex(&signing_key.sign(&payload).to_bytes()),
        },
        reviewer_uuid,
    )
    .await
    .expect("verified detached signature");
    let reviewer_domain::SignedRevisionRecord::Decision(signed) = signed else {
        panic!("an interaction signature returns the decision history");
    };
    // One verifying signature confirms the ruling; the forged row beside it is moot.
    assert_eq!(signed.history[0].signature_status, SignatureStatus::Signed);
    assert!(!pending(&pool)
        .await
        .expect("refreshed pending queue")
        .iter()
        .any(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id));
    let retirement_seed: [u8; 32] = Sha256::digest(object_uuid.as_bytes()).into();
    let retirement_key = SigningKey::from_bytes(&retirement_seed);
    let retirement_enrolment = enrol_key(
        &pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(retirement_key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("retirement test key");
    let retirement = crate::trust::administer(
        &pool,
        &retirement_enrolment.key_fingerprint,
        AdministrativeSigningKeyStatus::Retired,
        administrator_uuid,
        "Trust Administrator",
    )
    .await
    .expect("administrative retirement");
    assert!(retirement.withdrawn_enrolment);
    assert_eq!(retirement.key.status, "retired");
    assert_eq!(retirement.revisions_awaiting_counter_signature, 0);
    let replacement = replace_key(
        &pool,
        &enrolled.key_fingerprint,
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("signed key rotation");
    // The genuine signature and the forged row are both by this key.
    assert_eq!(replacement.preserved_signature_count, 2);
    assert!(list_keys(&pool, reviewer_uuid)
        .await
        .expect("keys after rotation")
        .keys
        .is_empty());
    assert!(!pending(&pool)
        .await
        .expect("rotation preserves queue state")
        .iter()
        .any(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id));

    let compromise = crate::trust::administer(
        &pool,
        &enrolled.key_fingerprint,
        AdministrativeSigningKeyStatus::Compromised,
        administrator_uuid,
        "Trust Administrator",
    )
    .await
    .expect("retrospective compromise");
    assert_eq!(compromise.revisions_awaiting_counter_signature, 1);
    let counter_sign = pending(&pool)
        .await
        .expect("counter-sign queue")
        .into_iter()
        .find(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id)
        .expect("compromised signature is pending");
    assert_eq!(
        counter_sign.pending_reason,
        PendingSignatureReason::NeedsCounterSignature
    );
    assert_eq!(counter_sign.objected_signature_count, 2);
    let compromised_cleanup = replace_key(
        &pool,
        &enrolled.key_fingerprint,
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("device cleanup after administrative compromise");
    assert_eq!(compromised_cleanup.registry_status, "compromised");

    let counter_seed: [u8; 32] = Sha256::digest(target_key.as_bytes()).into();
    let counter_key = SigningKey::from_bytes(&counter_seed);
    let counter_enrolment = enrol_key(
        &pool,
        &EnrolSigningKeyRequest {
            public_key_hex: encode_hex(counter_key.verifying_key().as_bytes()),
        },
        reviewer_uuid,
        "Signing Reviewer",
    )
    .await
    .expect("counter-signing key");
    // db/098's threat: the only verifying signature is by a compromised key, and an
    // insider adds a row under an ACTIVE key that verifies over nothing. The registry
    // reads `signed`; only the verification check (`r.unobjected`) keeps it pending.
    forge(
        &pool,
        revision_id,
        &counter_enrolment.key_fingerprint,
        &counter_key,
    )
    .await;
    let forged = pending(&pool)
        .await
        .expect("pending with a compromised genuine and an active forged signature")
        .into_iter()
        .find(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id)
        .expect("a compromised genuine signature does not confirm the ruling");
    assert_eq!(forged.pending_reason, PendingSignatureReason::BadSignature);
    // Three rows, one unobjected (the forgery): the two by the compromised key are objected.
    assert_eq!(forged.objected_signature_count, 2);
    let history = crate::decisions::load(&pool, &record_query)
        .await
        .expect("history with a compromised genuine and an active forged signature");
    assert_eq!(
        history.history[0].signature_status,
        SignatureStatus::BadSignature
    );
    let counter_query = ReviewSignatureQuery {
        kind: ReviewKind::InteractionRule,
        target_key,
        revision_id,
        key_fingerprint: counter_enrolment.key_fingerprint,
    };
    let counter_challenge = challenge(&pool, &counter_query, reviewer_uuid)
        .await
        .expect("counter-signing challenge");
    let counter_payload = counter_challenge
        .canonical_payload()
        .expect("counter-signing payload");
    let countersigned = submit(
        &pool,
        &SubmitReviewSignatureRequest {
            query: counter_query,
            signed_at: counter_challenge.signed_at,
            payload_digest: counter_challenge.payload_digest,
            signature_hex: encode_hex(&counter_key.sign(&counter_payload).to_bytes()),
        },
        reviewer_uuid,
    )
    .await
    .expect("verified counter-signature");
    let reviewer_domain::SignedRevisionRecord::Decision(countersigned) = countersigned else {
        panic!("an interaction counter-signature returns the decision history");
    };
    assert_eq!(
        countersigned.history[0].signature_status,
        SignatureStatus::Signed
    );
    assert!(!pending(&pool)
        .await
        .expect("counter-sign queue resolved")
        .iter()
        .any(|item| item.kind == ReviewKind::InteractionRule && item.revision_id == revision_id));
}

/// Record a signature row by `key` that verifies over another ruling's bytes, as an
/// insider copying a signature (or altering the ruling under it) would leave (#299).
async fn forge(pool: &sqlx::PgPool, revision_id: i64, fingerprint: &str, key: &SigningKey) {
    let other_bytes = b"another ruling's payload";
    sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) \
         VALUES ('curated_interaction', $1, 'curated_interaction/v1', $2, $3, 'Ed25519', \
                 $4, now())",
    )
    .bind(revision_id)
    .bind(Sha256::digest(other_bytes).to_vec())
    .bind(fingerprint)
    .bind(key.sign(other_bytes).to_bytes().to_vec())
    .execute(pool)
    .await
    .expect("a forged signature row");
}
