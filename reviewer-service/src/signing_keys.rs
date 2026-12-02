//! Signing-key enrolment: list a reviewer's keys, enrol a new key, replace one.
//! Moved verbatim out of `signing.rs` to keep that module under the ~500-line cap
//! (#298); the challenge and submit path stays there. Tested in `live_signing.rs`.

use chrono::{DateTime, Utc};
use reviewer_domain::{
    EnrolSigningKeyRequest, SigningKeyReplacement, SigningKeyStatus, SigningKeySummary,
};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    error::AppError,
    signing_core::{decode_hex, encode_hex, ACTIVE_KEY_STATUS, ED25519_ALGORITHM},
};

const ROTATED_KEY_STATUS: &str = "rotated";

/// Current key and enrolment projection returned to the authenticated reviewer.
#[derive(FromRow)]
struct SigningKeyRow {
    key_fingerprint: String,
    algorithm: String,
    holder: String,
    status: String,
    enrolled_at: DateTime<Utc>,
    signature_count: i64,
}

/// Current owned key and enrolment locked for one replacement transaction.
#[derive(FromRow)]
struct ReplaceableSigningKeyRow {
    reviewer_key_enrolment_id: i64,
    enrolled_signing_key_id: i64,
    current_signing_key_id: i64,
    public_key: Vec<u8>,
    algorithm: String,
    holder: String,
    signature_count: i64,
}

impl From<SigningKeyRow> for SigningKeySummary {
    /// Convert database time into the wire contract's RFC 3339 spelling.
    fn from(row: SigningKeyRow) -> Self {
        Self {
            key_fingerprint: row.key_fingerprint,
            algorithm: row.algorithm,
            holder: row.holder,
            status: row.status,
            enrolled_at: row.enrolled_at.to_rfc3339(),
            signature_count: row.signature_count,
        }
    }
}

/// Return every current registry key enrolled to one reviewer.
pub async fn list_keys(pool: &PgPool, reviewer_uuid: Uuid) -> Result<SigningKeyStatus, AppError> {
    let rows = sqlx::query_as::<_, SigningKeyRow>(
        "SELECT k.key_fingerprint, k.algorithm, k.holder, k.status, e.enrolled_at, \
                (SELECT count(*) FROM drugref.assertion_signature s \
                 WHERE s.key_fingerprint = k.key_fingerprint) AS signature_count \
         FROM drugref.reviewer_key_enrolment e \
         JOIN drugref.signing_key enrolled ON enrolled.signing_key_id = e.signing_key_id \
         JOIN drugref.signing_key k ON k.key_fingerprint = enrolled.key_fingerprint \
           AND k.superseded_by IS NULL \
         WHERE e.reviewer_uuid = $1 AND e.superseded_by IS NULL AND e.enrolled \
         ORDER BY e.enrolled_at, k.key_fingerprint",
    )
    .bind(reviewer_uuid)
    .fetch_all(pool)
    .await?;
    Ok(SigningKeyStatus {
        keys: rows.into_iter().map(SigningKeySummary::from).collect(),
    })
}

/// Withdraw one owned enrolment and time-scope the registry key as rotated.
///
/// The append-only history is retained even when the signature count is zero. Repeating
/// the request after the database commit is harmless, which lets the native client retry
/// local file cleanup after a partial filesystem failure.
pub async fn replace_key(
    pool: &PgPool,
    key_fingerprint: &str,
    reviewer_uuid: Uuid,
    actor: &str,
) -> Result<SigningKeyReplacement, AppError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('drugref reviewer key'), hashtext($1))")
        .bind(key_fingerprint)
        .execute(&mut *transaction)
        .await?;

    let current = sqlx::query_as::<_, ReplaceableSigningKeyRow>(
        "SELECT e.reviewer_key_enrolment_id, \
                e.signing_key_id AS enrolled_signing_key_id, \
                k.signing_key_id AS current_signing_key_id, \
                k.public_key, k.algorithm, k.holder, \
                (SELECT count(*) FROM drugref.assertion_signature s \
                 WHERE s.key_fingerprint = k.key_fingerprint) AS signature_count \
         FROM drugref.reviewer_key_enrolment e \
         JOIN drugref.signing_key enrolled ON enrolled.signing_key_id = e.signing_key_id \
         JOIN drugref.signing_key k ON k.key_fingerprint = enrolled.key_fingerprint \
           AND k.superseded_by IS NULL \
         WHERE e.reviewer_uuid = $1 AND e.superseded_by IS NULL AND e.enrolled \
           AND k.key_fingerprint = $2 AND k.status = $3 \
         FOR UPDATE OF e, k",
    )
    .bind(reviewer_uuid)
    .bind(key_fingerprint)
    .bind(ACTIVE_KEY_STATUS)
    .fetch_optional(&mut *transaction)
    .await?;

    let Some(current) = current else {
        let previous: Option<(i64, String)> = sqlx::query_as(
            "SELECT (SELECT count(*) FROM drugref.assertion_signature s \
                     WHERE s.key_fingerprint = enrolled.key_fingerprint), current.status \
             FROM drugref.reviewer_key_enrolment e \
             JOIN drugref.signing_key enrolled ON enrolled.signing_key_id = e.signing_key_id \
             JOIN drugref.signing_key current \
               ON current.key_fingerprint = enrolled.key_fingerprint \
              AND current.superseded_by IS NULL \
             WHERE e.reviewer_uuid = $1 AND e.superseded_by IS NULL AND NOT e.enrolled \
               AND enrolled.key_fingerprint = $2",
        )
        .bind(reviewer_uuid)
        .bind(key_fingerprint)
        .fetch_optional(&mut *transaction)
        .await?;
        transaction.commit().await?;
        return previous
            .map(
                |(preserved_signature_count, registry_status)| SigningKeyReplacement {
                    key_fingerprint: key_fingerprint.to_string(),
                    preserved_signature_count,
                    registry_status,
                },
            )
            .ok_or_else(|| AppError::not_found("no matching active signing key is enrolled"));
    };

    let rotated_key_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.signing_key \
         (key_fingerprint, public_key, algorithm, holder, status, status_from, registered_by) \
         VALUES ($1, $2, $3, $4, $5, now(), $6) RETURNING signing_key_id",
    )
    .bind(key_fingerprint)
    .bind(current.public_key)
    .bind(current.algorithm)
    .bind(current.holder)
    .bind(ROTATED_KEY_STATUS)
    .bind(actor)
    .fetch_one(&mut *transaction)
    .await?;
    sqlx::query("UPDATE drugref.signing_key SET superseded_by = $1 WHERE signing_key_id = $2")
        .bind(rotated_key_id)
        .bind(current.current_signing_key_id)
        .execute(&mut *transaction)
        .await?;

    let withdrawn_enrolment_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.reviewer_key_enrolment \
         (reviewer_uuid, signing_key_id, enrolled, enrolled_by) \
         VALUES ($1, $2, false, $1) RETURNING reviewer_key_enrolment_id",
    )
    .bind(reviewer_uuid)
    .bind(current.enrolled_signing_key_id)
    .fetch_one(&mut *transaction)
    .await?;
    sqlx::query(
        "UPDATE drugref.reviewer_key_enrolment SET superseded_by = $1 \
         WHERE reviewer_key_enrolment_id = $2",
    )
    .bind(withdrawn_enrolment_id)
    .bind(current.reviewer_key_enrolment_id)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;

    Ok(SigningKeyReplacement {
        key_fingerprint: key_fingerprint.to_string(),
        preserved_signature_count: current.signature_count,
        registry_status: ROTATED_KEY_STATUS.to_string(),
    })
}

/// Register a native-generated public key and enrol it to its authenticated owner.
pub async fn enrol_key(
    pool: &PgPool,
    input: &EnrolSigningKeyRequest,
    reviewer_uuid: Uuid,
    holder: &str,
) -> Result<SigningKeySummary, AppError> {
    let public_key = decode_hex(&input.public_key_hex)?;
    let fingerprint = encode_hex(&Sha256::digest(&public_key));
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('drugref reviewer key'), hashtext($1))")
        .bind(&fingerprint)
        .execute(&mut *transaction)
        .await?;

    let existing: Option<(i64, Vec<u8>, String)> = sqlx::query_as(
        "SELECT signing_key_id, public_key, status FROM drugref.signing_key \
         WHERE key_fingerprint = $1 AND superseded_by IS NULL",
    )
    .bind(&fingerprint)
    .fetch_optional(&mut *transaction)
    .await?;
    let signing_key_id = if let Some((identifier, registered_public_key, status)) = existing {
        if registered_public_key != public_key {
            return Err(AppError::conflict(
                "signing-key fingerprint is already registered with different bytes",
            ));
        }
        if status != ACTIVE_KEY_STATUS {
            return Err(AppError::conflict(
                "the local signing key is no longer active in the registry",
            ));
        }
        identifier
    } else {
        sqlx::query_scalar(
            "INSERT INTO drugref.signing_key \
             (key_fingerprint, public_key, algorithm, holder, status, status_from, registered_by) \
             VALUES ($1, $2, $3, $4, $5, now(), $6) RETURNING signing_key_id",
        )
        .bind(&fingerprint)
        .bind(&public_key)
        .bind(ED25519_ALGORITHM)
        .bind(holder)
        .bind(ACTIVE_KEY_STATUS)
        .bind(holder)
        .fetch_one(&mut *transaction)
        .await?
    };

    let owner: Option<Uuid> = sqlx::query_scalar(
        "SELECT reviewer_uuid FROM drugref.reviewer_key_enrolment \
         WHERE signing_key_id = $1 AND superseded_by IS NULL AND enrolled",
    )
    .bind(signing_key_id)
    .fetch_optional(&mut *transaction)
    .await?;
    match owner {
        Some(owner) if owner != reviewer_uuid => {
            return Err(AppError::conflict(
                "signing key is already enrolled to another reviewer",
            ))
        }
        Some(_) => {}
        None => {
            sqlx::query(
                "INSERT INTO drugref.reviewer_key_enrolment \
                 (reviewer_uuid, signing_key_id, enrolled, enrolled_by) \
                 VALUES ($1, $2, true, $1)",
            )
            .bind(reviewer_uuid)
            .bind(signing_key_id)
            .execute(&mut *transaction)
            .await?;
        }
    }
    transaction.commit().await?;

    list_keys(pool, reviewer_uuid)
        .await?
        .keys
        .into_iter()
        .find(|key| key.key_fingerprint == fingerprint)
        .ok_or_else(|| AppError::internal("new signing-key enrolment was not readable"))
}
