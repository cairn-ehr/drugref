//! Signing departure acknowledgements from the GUI (db/088, #284).
//!
//! An acknowledgement silences a CHANGED SINCE REVIEW banner, so a forged or
//! altered one hides a departure from every later reviewer. db/088 made each ack a
//! signature target whose payload is its episode's CONTENT (ruling key, drug pair and
//! the episode's ordinal within them) plus the curator's fields, read from
//! `graded_pair_departure_ack_payload`.
//!
//! One GUI acknowledgement can close many episodes, one ack row each, so this module
//! signs a BATCH: `challenges` prepares one payload per ack under one signing instant;
//! the native core shows them, unlocks the vault once and signs each; `submit`
//! rebuilds every payload, verifies every signature and records them all in one
//! transaction (any failure records none). Ack rows are insert-only (db/083), so no
//! row lock is needed: the content a reviewer confirmed cannot change underneath.
//!
//! "Needs a signature" starts from db/088's `departure_ack_signature` view (anything
//! but `signed`): registry policy, which Postgres cannot check the mathematics of. So
//! the list also verifies every registry-`signed` ack (#299), as `drugref audit
//! departures` does: unless one of its unobjected signatures (db/098) verifies over
//! the ack's current content, it is listed as `bad_signature` (copied or altered).

use std::collections::HashMap;

use axum::{extract::State, http::HeaderMap, http::StatusCode, Json};
use chrono::{DateTime, Utc};
use reviewer_domain::{
    AckSignature, AckSignatureChallenges, AckSignatureQuery, AckSignatureResult,
    ReviewSignatureChallenge, RuleGrain, SignatureStatus, SubmitAckSignaturesRequest,
    UnsignedDepartureAck, DEPARTURE_ACK_TARGET_KIND, DEPARTURE_ACK_V1_CONTEXT,
    GRADED_PAIR_DEPARTURE_ACK_V1_FIELDS,
};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    authenticate_headers,
    signing::named_fields,
    signing_core::{
        encode_hex, ensure_active_enrolment, ensure_fresh, format_timestamp, insert_signature,
        parse_signed_at, verify_detached,
    },
    AppError, AppState,
};

/// Every acknowledgement without a trusted signature, named for display, newest
/// first: the registry's unsigned or objected ones, and any registry-`signed` one
/// not among `$1`, the acks a signature was verified for.
const UNSIGNED_SQL: &str = "\
SELECT s.ack_id, s.rule_grain,
       coalesce(sm.display_name, sc.class_name, s.subject_key::text) AS subject_name,
       oc.class_name AS object_class_name, s.relationship,
       m1.display_name AS subject_moiety_name, m2.display_name AS partner_moiety_name,
       s.rationale, s.reviewed_by, s.reviewed_against, s.acknowledged_at,
       s.signature_status
FROM   drugref.departure_ack_signature s
LEFT   JOIN drugref.substance_moiety sm
       ON s.rule_grain = 'moiety_rule' AND sm.moiety_uuid = s.subject_key
LEFT   JOIN drugref.substance_class sc
       ON s.rule_grain = 'class_rule' AND sc.class_uuid = s.subject_key
JOIN   drugref.substance_class oc ON oc.class_uuid = s.object_class_uuid
JOIN   drugref.substance_moiety m1 ON m1.moiety_uuid = s.subject_moiety
JOIN   drugref.substance_moiety m2 ON m2.moiety_uuid = s.partner_moiety
WHERE  s.signature_status <> 'signed' OR s.ack_id <> ALL($1)
ORDER  BY s.acknowledged_at DESC, s.ack_id";

/// Every unobjected signature on a registry-`signed` ack, with the ack's content.
/// Objected signatures are never read: one that verifies (a compromised key's) must
/// not confirm an ack the registry trusts only because of some other row.
const SIGNED_SQL: &str = "\
SELECT p.ack_id, p.rule_grain, p.subject_key, p.object_class_uuid, p.relationship,
       p.subject_moiety, p.partner_moiety, p.episode_ordinal, p.rationale,
       p.reviewed_by, p.reviewed_against, p.acknowledged_at,
       r.payload_context, r.key_fingerprint, r.signed_at, r.signature, r.public_key
FROM   drugref.departure_ack_signature p
JOIN   drugref.assertion_signature_registry r
       ON r.target_kind = $1 AND r.target_id = p.ack_id AND r.unobjected
WHERE  p.signature_status = 'signed'";

/// One row of `UNSIGNED_SQL`.
#[derive(FromRow)]
struct UnsignedRow {
    ack_id: i64,
    rule_grain: String,
    subject_name: String,
    object_class_name: String,
    relationship: String,
    subject_moiety_name: String,
    partner_moiety_name: String,
    rationale: String,
    reviewed_by: String,
    reviewed_against: String,
    acknowledged_at: DateTime<Utc>,
    signature_status: String,
}

impl TryFrom<UnsignedRow> for UnsignedDepartureAck {
    type Error = AppError;

    /// Parse the grain vocabulary and render the timestamp for the wire.
    fn try_from(row: UnsignedRow) -> Result<Self, Self::Error> {
        Ok(Self {
            ack_id: row.ack_id,
            rule_grain: RuleGrain::parse(&row.rule_grain)
                .ok_or_else(|| AppError::internal(format!("unknown grain {}", row.rule_grain)))?,
            subject_name: row.subject_name,
            object_class_name: row.object_class_name,
            relationship: row.relationship,
            subject_moiety_name: row.subject_moiety_name,
            partner_moiety_name: row.partner_moiety_name,
            rationale: row.rationale,
            reviewed_by: row.reviewed_by,
            reviewed_against: row.reviewed_against,
            acknowledged_at: row.acknowledged_at.to_rfc3339(),
            signature_status: SignatureStatus::try_from(row.signature_status.as_str())
                .map_err(|error| AppError::internal(error.0))?,
        })
    }
}

/// One acknowledgement's signed content: a row of db/088's payload view.
#[derive(FromRow)]
struct AckPayloadRow {
    ack_id: i64,
    rule_grain: String,
    subject_key: Uuid,
    object_class_uuid: Uuid,
    relationship: String,
    subject_moiety: Uuid,
    partner_moiety: Uuid,
    episode_ordinal: i64,
    rationale: String,
    reviewed_by: String,
    reviewed_against: String,
    acknowledged_at: DateTime<Utc>,
}

/// One row of `SIGNED_SQL`: a recorded signature and the content it must cover.
#[derive(FromRow)]
struct SignedAckRow {
    #[sqlx(flatten)]
    payload: AckPayloadRow,
    payload_context: String,
    key_fingerprint: String,
    signed_at: DateTime<Utc>,
    signature: Vec<u8>,
    public_key: Vec<u8>,
}

/// Why a recorded signature does NOT confirm its ack's CURRENT content, or `None`
/// when it does. The payload is rebuilt exactly as at signing, under the
/// signature's own key and instant, and the signature checked against it.
///
/// Three outcomes, kept apart so none is mistaken for another:
/// - `Ok(None)`: it verifies.
/// - `Ok(Some(reason))`: a verdict on THIS signature (it does not verify, its
///   registered key is unusable, or it is under a context this service cannot
///   rebuild). The ack is listed, and the caller logs the reason.
/// - `Err`: the payload could not be rebuilt at all. That depends only on the
///   frozen field contract in the code, never on row data, so it is a bug and
///   fails the request loudly rather than marking every ack as tampered.
fn rejection(row: SignedAckRow) -> Result<Option<String>, AppError> {
    if row.payload_context != DEPARTURE_ACK_V1_CONTEXT {
        return Ok(Some(format!(
            "signed under {}, a context this service cannot check",
            row.payload_context
        )));
    }
    let challenge = ack_challenge(
        row.payload,
        &row.key_fingerprint,
        &format_timestamp(row.signed_at),
    )?;
    let payload = challenge
        .canonical_payload()
        .map_err(|error| AppError::internal(error.0))?;
    Ok(
        verify_detached(&row.public_key, &payload, &encode_hex(&row.signature))
            .err()
            .map(|error| error.message().to_string()),
    )
}

/// Build one ack's challenge: its fields rendered in frozen order, bound to the
/// signing key and instant, with the digest of the exact bytes.
fn ack_challenge(
    row: AckPayloadRow,
    fingerprint: &str,
    signed_at: &str,
) -> Result<ReviewSignatureChallenge, AppError> {
    let values = vec![
        Some(row.rule_grain),
        Some(row.subject_key.to_string()),
        Some(row.object_class_uuid.to_string()),
        Some(row.relationship),
        Some(row.subject_moiety.to_string()),
        Some(row.partner_moiety.to_string()),
        Some(row.episode_ordinal.to_string()),
        Some(row.rationale),
        Some(row.reviewed_by),
        Some(row.reviewed_against),
        Some(format_timestamp(row.acknowledged_at)),
        Some(fingerprint.into()),
        Some(signed_at.into()),
    ];
    let mut challenge = ReviewSignatureChallenge {
        target_kind: DEPARTURE_ACK_TARGET_KIND.into(),
        target_id: row.ack_id,
        payload_context: DEPARTURE_ACK_V1_CONTEXT.into(),
        fields: named_fields(&GRADED_PAIR_DEPARTURE_ACK_V1_FIELDS, values),
        payload_digest: String::new(),
        signed_at: signed_at.into(),
    };
    let payload = challenge
        .canonical_payload()
        .map_err(|error| AppError::internal(error.0))?;
    challenge.payload_digest = encode_hex(&Sha256::digest(payload));
    Ok(challenge)
}

/// Read every queried ack and build its challenge, in query order.
async fn challenges_at(
    connection: &mut PgConnection,
    query: &AckSignatureQuery,
    signed_at: String,
) -> Result<AckSignatureChallenges, AppError> {
    let mut rows: HashMap<i64, AckPayloadRow> = sqlx::query_as::<_, AckPayloadRow>(
        "SELECT ack_id, rule_grain, subject_key, object_class_uuid, relationship, \
                subject_moiety, partner_moiety, episode_ordinal, rationale, reviewed_by, \
                reviewed_against, acknowledged_at \
         FROM drugref.graded_pair_departure_ack_payload WHERE ack_id = ANY($1)",
    )
    .bind(&query.ack_ids)
    .fetch_all(connection)
    .await?
    .into_iter()
    .map(|row| (row.ack_id, row))
    .collect();
    let challenges = query
        .ack_ids
        .iter()
        .map(|id| {
            let row = rows.remove(id).ok_or_else(|| {
                AppError::not_found(format!("acknowledgement {id} does not exist"))
            })?;
            ack_challenge(row, &query.key_fingerprint, &signed_at)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AckSignatureChallenges {
        signed_at,
        challenges,
    })
}

/// Every acknowledgement with no trusted signature that verifies: the registry's
/// unsigned or objected ones, plus registry-`signed` ones whose signatures do not
/// verify, which read `bad_signature`. One snapshot, so an ack signed between the two
/// reads is not briefly listed as bad.
pub async fn unsigned(pool: &PgPool) -> Result<Vec<UnsignedDepartureAck>, AppError> {
    let mut snapshot = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *snapshot)
        .await?;
    let mut verified: Vec<i64> = Vec::new();
    for row in sqlx::query_as::<_, SignedAckRow>(SIGNED_SQL)
        .bind(DEPARTURE_ACK_TARGET_KIND)
        .fetch_all(&mut *snapshot)
        .await?
    {
        let (ack_id, key_fingerprint) = (row.payload.ack_id, row.key_fingerprint.clone());
        match rejection(row)? {
            None => verified.push(ack_id),
            // The GUI label is all a reviewer sees; a copied or altered signature is
            // an insider's tampering (#299), so the server keeps the evidence too.
            Some(reason) => tracing::warn!(
                ack_id,
                %key_fingerprint,
                %reason,
                "a recorded departure-ack signature does not confirm the ack"
            ),
        }
    }
    sqlx::query_as::<_, UnsignedRow>(UNSIGNED_SQL)
        .bind(&verified)
        .fetch_all(&mut *snapshot)
        .await?
        .into_iter()
        .map(|row| {
            let mut ack = UnsignedDepartureAck::try_from(row)?;
            // A registry-`signed` ack is listed only when none of its unobjected
            // signatures verified.
            if ack.signature_status == SignatureStatus::Signed {
                ack.signature_status = SignatureStatus::BadSignature;
            }
            Ok(ack)
        })
        .collect()
}

/// Prepare one challenge per queried ack for the reviewer's active enrolled key.
pub async fn challenges(
    pool: &PgPool,
    query: &AckSignatureQuery,
    reviewer_uuid: Uuid,
) -> Result<AckSignatureChallenges, AppError> {
    let mut connection = pool.acquire().await?;
    ensure_active_enrolment(&mut connection, reviewer_uuid, &query.key_fingerprint).await?;
    challenges_at(&mut connection, query, format_timestamp(Utc::now())).await
}

/// Pair each rebuilt challenge with its signature, refusing a batch whose
/// signatures do not name exactly the prepared acks, in order. `validate` checks
/// this at the HTTP edge too; restating it here keeps `submit` all-or-none for any
/// caller (a short batch would otherwise zip short and record part of itself).
fn paired<'a>(
    challenges: &'a [ReviewSignatureChallenge],
    signatures: &'a [AckSignature],
) -> Result<Vec<(&'a ReviewSignatureChallenge, &'a AckSignature)>, AppError> {
    let matches = challenges.len() == signatures.len()
        && challenges
            .iter()
            .zip(signatures)
            .all(|(challenge, signed)| challenge.target_id == signed.ack_id);
    if !matches {
        return Err(AppError::bad_request(
            "the signatures must name the prepared acknowledgements, in order",
        ));
    }
    Ok(challenges.iter().zip(signatures).collect())
}

/// Verify and record every signature of a confirmed batch, or none of them.
pub async fn submit(
    pool: &PgPool,
    input: &SubmitAckSignaturesRequest,
    reviewer_uuid: Uuid,
) -> Result<AckSignatureResult, AppError> {
    let signed_at = parse_signed_at(&input.signed_at)?;
    ensure_fresh(signed_at, "the acknowledgements")?;
    let mut transaction = pool.begin().await?;
    let public_key = ensure_active_enrolment(
        &mut transaction,
        reviewer_uuid,
        &input.query.key_fingerprint,
    )
    .await?;
    let prepared = challenges_at(&mut transaction, &input.query, input.signed_at.clone()).await?;
    for (challenge, signed) in paired(&prepared.challenges, &input.signatures)? {
        if challenge.payload_digest != signed.payload_digest {
            return Err(AppError::conflict(
                "the signing payload changed after confirmation; prepare it again",
            ));
        }
        let payload = challenge
            .canonical_payload()
            .map_err(|error| AppError::internal(error.0))?;
        let signature = verify_detached(&public_key, &payload, &signed.signature_hex)?;
        insert_signature(
            &mut transaction,
            challenge,
            &payload,
            &input.query.key_fingerprint,
            signature,
            signed_at,
            "these acknowledgements' signatures are already recorded (an earlier \
             attempt succeeded); reload the list",
        )
        .await?;
    }
    transaction.commit().await?;
    Ok(AckSignatureResult {
        recorded: input.signatures.len(),
    })
}

/// GET /v1/departure-acks/unsigned: any authenticated reviewer.
pub async fn unsigned_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<UnsignedDepartureAck>>, AppError> {
    authenticate_headers(&state, &headers).await?;
    Ok(Json(unsigned(&state.pool).await?))
}

/// POST /v1/departure-ack-signatures/challenges: prepare a batch for confirmation.
pub async fn challenges_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(query): Json<AckSignatureQuery>,
) -> Result<Json<AckSignatureChallenges>, AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let query = query
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    Ok(Json(
        challenges(&state.pool, &query, authenticated.reviewer.reviewer_uuid).await?,
    ))
}

/// POST /v1/departure-ack-signatures: verify and record a confirmed batch.
pub async fn submit_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SubmitAckSignaturesRequest>,
) -> Result<(StatusCode, Json<AckSignatureResult>), AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let input = input
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    let done = submit(&state.pool, &input, authenticated.reviewer.reviewer_uuid).await?;
    Ok((StatusCode::CREATED, Json(done)))
}

#[cfg(test)]
#[path = "ack_signing_tests.rs"]
mod tests;
