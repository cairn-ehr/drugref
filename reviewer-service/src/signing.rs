//! Detached signatures over curated rulings: the challenge (the exact payload to
//! sign) and the submit that verifies and records a signature. Children: `pending`
//! (the needs-a-signature queue) and `verification` (whether a recorded signature verifies).
//!
//! Key enrolment is in `signing_keys.rs`; the verify-and-insert helpers shared with
//! ack signing are in `signing_core.rs`; the live test is in `live_signing.rs` (#298).

use chrono::{DateTime, Utc};
use reviewer_domain::{
    CanonicalField, ClassLabEffectTarget, LabEffectTarget, ReviewKind, ReviewRecordQuery,
    ReviewSignatureChallenge, ReviewSignatureQuery, SignedRevisionRecord,
    SubmitReviewSignatureRequest, CURATED_CONDITION_V1_FIELDS, CURATED_INTERACTION_V1_FIELDS,
};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    class_lab_effect_signing,
    class_lab_effects::load_class_in,
    decision_targets, decisions,
    error::AppError,
    lab_effect_signing, lab_effects,
    signing_core::{
        encode_hex, ensure_active_enrolment, ensure_fresh, format_timestamp, insert_signature,
        parse_signed_at, verify_detached,
    },
};

mod pending;
pub(crate) mod verification;

pub use pending::pending;

/// The signed columns of `curated_interaction` (alias `c`), in `InteractionPayloadRow` order.
pub(crate) const INTERACTION_PAYLOAD_COLUMNS: &str = "c.subject_moiety_uuid, \
    c.object_class_uuid, c.relationship, c.applies, c.severity, c.mechanism, c.management, \
    c.evidence_grade, c.question_uuid, c.source, c.reviewed_by, c.reviewed_against, c.reviewed_at";

/// The signed columns of `curated_condition` (alias `c`), in `ConditionPayloadRow` order.
pub(crate) const CONDITION_PAYLOAD_COLUMNS: &str = "c.subject_moiety_uuid, \
    c.object_condition_uuid, c.ruling, c.severity, c.mechanism, c.management, \
    c.evidence_grade, c.question_uuid, c.source, c.reviewed_by, c.reviewed_against, c.reviewed_at";

/// Typed interaction row values required by the frozen version-one payload.
#[derive(FromRow)]
pub(crate) struct InteractionPayloadRow {
    pub subject_moiety_uuid: Uuid,
    pub object_class_uuid: Uuid,
    pub relationship: String,
    pub applies: bool,
    pub severity: Option<String>,
    pub mechanism: Option<String>,
    pub management: Option<String>,
    pub evidence_grade: Option<String>,
    pub question_uuid: Option<Uuid>,
    pub source: String,
    pub reviewed_by: String,
    pub reviewed_against: String,
    pub reviewed_at: DateTime<Utc>,
}

/// Typed condition row values required by the frozen version-one payload.
#[derive(FromRow)]
pub(crate) struct ConditionPayloadRow {
    pub subject_moiety_uuid: Uuid,
    pub object_condition_uuid: Uuid,
    pub ruling: String,
    pub severity: Option<String>,
    pub mechanism: Option<String>,
    pub management: Option<String>,
    pub evidence_grade: Option<String>,
    pub question_uuid: Option<Uuid>,
    pub source: String,
    pub reviewed_by: String,
    pub reviewed_against: String,
    pub reviewed_at: DateTime<Utc>,
}

/// Prepare exact immutable row content and a server-issued attestation instant.
pub async fn challenge(
    pool: &PgPool,
    query: &ReviewSignatureQuery,
    reviewer_uuid: Uuid,
) -> Result<ReviewSignatureChallenge, AppError> {
    let mut connection = pool.acquire().await?;
    ensure_active_enrolment(&mut connection, reviewer_uuid, &query.key_fingerprint).await?;
    challenge_at(&mut connection, query, format_timestamp(Utc::now())).await
}

/// Verify and persist one detached signature, then return database-derived history.
pub async fn submit(
    pool: &PgPool,
    input: &SubmitReviewSignatureRequest,
    reviewer_uuid: Uuid,
) -> Result<SignedRevisionRecord, AppError> {
    let parsed = parse_signed_at(&input.signed_at)?;
    let mut transaction = pool.begin().await?;
    decision_targets::lock_target(&mut transaction, &input.query.target_key).await?;
    ensure_fresh(parsed, "the current revision")?;
    let public_key = ensure_active_enrolment(
        &mut transaction,
        reviewer_uuid,
        &input.query.key_fingerprint,
    )
    .await?;
    let challenge = challenge_at(&mut transaction, &input.query, input.signed_at.clone()).await?;
    if challenge.payload_digest != input.payload_digest {
        return Err(AppError::conflict(
            "the signing payload changed after confirmation; prepare it again",
        ));
    }
    let payload = challenge
        .canonical_payload()
        .map_err(|error| AppError::internal(error.0))?;
    let signature_bytes = verify_detached(&public_key, &payload, &input.signature_hex)?;

    insert_signature(
        &mut transaction,
        &challenge,
        &payload,
        &input.query.key_fingerprint,
        signature_bytes,
        parsed,
        "this detached signature is already recorded",
    )
    .await?;

    // Read the record before committing: a reload that failed after the commit would
    // tell the reviewer signing failed while the signature was already stored.
    let record = match decision_targets::parse_target(input.query.kind, &input.query.target_key)? {
        decision_targets::ReviewTarget::LabEffect { .. } => SignedRevisionRecord::LabEffect(
            lab_effects::load_in(&mut transaction, &input.query.target_key).await?,
        ),
        decision_targets::ReviewTarget::ClassLabEffect {
            class_uuid,
            analyte_code,
        } => {
            let target = ClassLabEffectTarget {
                class_uuid,
                analyte_code,
            };
            SignedRevisionRecord::ClassLabEffect(load_class_in(&mut transaction, &target).await?)
        }
        decision_targets::ReviewTarget::Interaction { .. }
        | decision_targets::ReviewTarget::Condition { .. } => {
            let query = ReviewRecordQuery {
                kind: input.query.kind,
                target_key: input.query.target_key.clone(),
            };
            SignedRevisionRecord::Decision(decisions::load_in(&mut transaction, &query).await?)
        }
    };
    transaction.commit().await?;
    Ok(record)
}

/// Rebuild a challenge for one exact current row and signing instant.
async fn challenge_at(
    connection: &mut PgConnection,
    query: &ReviewSignatureQuery,
    signed_at: String,
) -> Result<ReviewSignatureChallenge, AppError> {
    let record_query = ReviewRecordQuery {
        kind: query.kind,
        target_key: query.target_key.clone(),
    };
    let target = decision_targets::read_target_connection(connection, &record_query).await?;
    let (target_kind, payload_context, fields) = match (query.kind, target) {
        (
            ReviewKind::InteractionRule,
            decision_targets::ReviewTarget::Interaction {
                subject_uuid,
                object_uuid,
                relationship,
            },
        ) => (
            "curated_interaction",
            "curated_interaction/v1",
            interaction_fields(
                connection,
                query.revision_id,
                subject_uuid,
                object_uuid,
                &relationship,
                &query.key_fingerprint,
                &signed_at,
            )
            .await?,
        ),
        (
            ReviewKind::ConditionContradiction,
            decision_targets::ReviewTarget::Condition {
                subject_uuid,
                object_uuid,
            },
        ) => (
            "curated_condition",
            "curated_condition/v1",
            condition_fields(
                connection,
                query.revision_id,
                subject_uuid,
                object_uuid,
                &query.key_fingerprint,
                &signed_at,
            )
            .await?,
        ),
        (
            ReviewKind::LabEffect,
            decision_targets::ReviewTarget::LabEffect {
                moiety_uuid,
                analyte_code,
            },
        ) => (
            "curated_lab_effect",
            "curated_lab_effect/v1",
            lab_effect_signing::lab_effect_fields(
                connection,
                query.revision_id,
                &LabEffectTarget {
                    moiety_uuid,
                    analyte_code,
                },
                &query.key_fingerprint,
                &signed_at,
            )
            .await?,
        ),
        (
            ReviewKind::ClassLabEffect,
            decision_targets::ReviewTarget::ClassLabEffect {
                class_uuid,
                analyte_code,
            },
        ) => (
            "curated_lab_effect",
            "curated_lab_effect/v1",
            class_lab_effect_signing::class_lab_effect_fields(
                connection,
                query.revision_id,
                &ClassLabEffectTarget {
                    class_uuid,
                    analyte_code,
                },
                &query.key_fingerprint,
                &signed_at,
            )
            .await?,
        ),
        _ => return Err(AppError::bad_request("review kind does not match target")),
    };
    let mut challenge = ReviewSignatureChallenge {
        target_kind: target_kind.into(),
        target_id: query.revision_id,
        payload_context: payload_context.into(),
        fields,
        payload_digest: String::new(),
        signed_at,
    };
    let payload = challenge
        .canonical_payload()
        .map_err(|error| AppError::internal(error.0))?;
    challenge.payload_digest = encode_hex(&Sha256::digest(payload));
    Ok(challenge)
}

/// Read and render one current interaction revision in frozen field order.
async fn interaction_fields(
    connection: &mut PgConnection,
    revision_id: i64,
    subject_uuid: Uuid,
    object_uuid: Uuid,
    relationship: &str,
    fingerprint: &str,
    signed_at: &str,
) -> Result<Vec<CanonicalField>, AppError> {
    let row = sqlx::query_as::<_, InteractionPayloadRow>(&format!(
        "SELECT {INTERACTION_PAYLOAD_COLUMNS} FROM drugref.curated_interaction c \
         WHERE curated_interaction_id = $1 AND subject_moiety_uuid = $2 \
           AND object_class_uuid = $3 AND relationship = $4 AND superseded_by IS NULL"
    ))
    .bind(revision_id)
    .bind(subject_uuid)
    .bind(object_uuid)
    .bind(relationship)
    .fetch_optional(connection)
    .await?
    .ok_or_else(|| AppError::conflict("only the current interaction revision may be signed"))?;
    Ok(interaction_payload_fields(&row, fingerprint, signed_at))
}

/// Render one interaction row in frozen field order, bound to a signer and instant.
pub(crate) fn interaction_payload_fields(
    row: &InteractionPayloadRow,
    fingerprint: &str,
    signed_at: &str,
) -> Vec<CanonicalField> {
    let values = vec![
        Some(row.subject_moiety_uuid.to_string()),
        Some(row.object_class_uuid.to_string()),
        Some(row.relationship.clone()),
        Some(if row.applies { "true" } else { "false" }.into()),
        row.severity.clone(),
        row.mechanism.clone(),
        row.management.clone(),
        row.evidence_grade.clone(),
        row.question_uuid.map(|value| value.to_string()),
        Some(row.source.clone()),
        Some(row.reviewed_by.clone()),
        Some(row.reviewed_against.clone()),
        Some(format_timestamp(row.reviewed_at)),
        Some(fingerprint.into()),
        Some(signed_at.into()),
    ];
    named_fields(&CURATED_INTERACTION_V1_FIELDS, values)
}

/// Read and render one current condition revision in frozen field order.
async fn condition_fields(
    connection: &mut PgConnection,
    revision_id: i64,
    subject_uuid: Uuid,
    object_uuid: Uuid,
    fingerprint: &str,
    signed_at: &str,
) -> Result<Vec<CanonicalField>, AppError> {
    let row = sqlx::query_as::<_, ConditionPayloadRow>(&format!(
        "SELECT {CONDITION_PAYLOAD_COLUMNS} FROM drugref.curated_condition c \
         WHERE curated_condition_id = $1 AND subject_moiety_uuid = $2 \
           AND object_condition_uuid = $3 AND superseded_by IS NULL"
    ))
    .bind(revision_id)
    .bind(subject_uuid)
    .bind(object_uuid)
    .fetch_optional(connection)
    .await?
    .ok_or_else(|| AppError::conflict("only the current condition revision may be signed"))?;
    Ok(condition_payload_fields(&row, fingerprint, signed_at))
}

/// Render one condition row in frozen field order, bound to a signer and instant.
pub(crate) fn condition_payload_fields(
    row: &ConditionPayloadRow,
    fingerprint: &str,
    signed_at: &str,
) -> Vec<CanonicalField> {
    let values = vec![
        Some(row.subject_moiety_uuid.to_string()),
        Some(row.object_condition_uuid.to_string()),
        Some(row.ruling.clone()),
        row.severity.clone(),
        row.mechanism.clone(),
        row.management.clone(),
        row.evidence_grade.clone(),
        row.question_uuid.map(|value| value.to_string()),
        Some(row.source.clone()),
        Some(row.reviewed_by.clone()),
        Some(row.reviewed_against.clone()),
        Some(format_timestamp(row.reviewed_at)),
        Some(fingerprint.into()),
        Some(signed_at.into()),
    ];
    named_fields(&CURATED_CONDITION_V1_FIELDS, values)
}

/// Pair one frozen list with its equally-sized rendered value vector.
pub(crate) fn named_fields<const N: usize>(
    names: &[&str; N],
    values: Vec<Option<String>>,
) -> Vec<CanonicalField> {
    names
        .iter()
        .zip(values)
        .map(|(name, value)| CanonicalField {
            name: (*name).into(),
            value,
        })
        .collect()
}
