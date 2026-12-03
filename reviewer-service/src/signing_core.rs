//! The signing helpers both submit paths share: ruling signing (`signing.rs`) and
//! batch acknowledgement signing (`ack_signing.rs`), plus the check of a recorded
//! signature both of their lists run (#299). Timestamp and hex spelling, the
//! freshness window, the Ed25519 check, the enrolment lookup and the signature insert
//! live here so the two paths cannot drift apart; `signing_keys.rs` uses the hex
//! helpers and the two constants too. Moved out of `signing.rs` (~500-line cap, #298).

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use ed25519_dalek::{Signature, VerifyingKey};
use reviewer_domain::ReviewSignatureChallenge;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppError;

pub(crate) const ED25519_ALGORITHM: &str = "Ed25519";
pub(crate) const ACTIVE_KEY_STATUS: &str = "active";
const UNIQUE_VIOLATION_SQLSTATE: &str = "23505";
const MAXIMUM_CHALLENGE_AGE_MINUTES: i64 = 5;
const MAXIMUM_FUTURE_CLOCK_SKEW_SECONDS: i64 = 30;

/// Record one verified detached signature over a challenge's exact payload. A second
/// copy of the same attestation (a unique violation) becomes a 409 conflict carrying
/// the caller's `duplicate` message.
pub(crate) async fn insert_signature(
    connection: &mut PgConnection,
    challenge: &ReviewSignatureChallenge,
    payload: &[u8],
    key_fingerprint: &str,
    signature_bytes: Vec<u8>,
    signed_at: DateTime<Utc>,
    duplicate: &str,
) -> Result<(), AppError> {
    let result = sqlx::query(
        "INSERT INTO drugref.assertion_signature \
         (target_kind, target_id, payload_context, payload_digest, key_fingerprint, \
          algorithm, signature, signed_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&challenge.target_kind)
    .bind(challenge.target_id)
    .bind(&challenge.payload_context)
    .bind(Sha256::digest(payload).as_slice())
    .bind(key_fingerprint)
    .bind(ED25519_ALGORITHM)
    .bind(signature_bytes)
    .bind(signed_at)
    .execute(connection)
    .await;
    if let Err(error) = result {
        if error
            .as_database_error()
            .and_then(|detail| detail.code())
            .as_deref()
            == Some(UNIQUE_VIOLATION_SQLSTATE)
        {
            return Err(AppError::conflict(duplicate));
        }
        return Err(error.into());
    }
    Ok(())
}

/// Parse a client-echoed signing instant, accepting only the canonical spelling.
pub(crate) fn parse_signed_at(value: &str) -> Result<DateTime<Utc>, AppError> {
    let parsed = DateTime::parse_from_rfc3339(value)
        .map_err(|_| AppError::bad_request("signedAt must be an RFC 3339 instant"))?
        .with_timezone(&Utc);
    if format_timestamp(parsed) != value {
        return Err(AppError::bad_request(
            "signedAt must use canonical UTC microsecond precision",
        ));
    }
    Ok(parsed)
}

/// Refuse a challenge older than the confirmation window or issued in the future.
pub(crate) fn ensure_fresh(signed_at: DateTime<Utc>, what: &str) -> Result<(), AppError> {
    let now = Utc::now();
    if signed_at < now - Duration::minutes(MAXIMUM_CHALLENGE_AGE_MINUTES)
        || signed_at > now + Duration::seconds(MAXIMUM_FUTURE_CLOCK_SKEW_SECONDS)
    {
        return Err(AppError::conflict(format!(
            "the signing challenge expired; prepare {what} again"
        )));
    }
    Ok(())
}

/// Check an already-RECORDED signature against the challenge rebuilt for it (#299):
/// `Ok(None)` when it verifies, `Ok(Some(reason))` when it does not (or its registered
/// key is unusable), `Err` only when the challenge breaks the frozen field contract.
pub(crate) fn recorded_rejection(
    challenge: &ReviewSignatureChallenge,
    signature: &[u8],
    public_key: &[u8],
) -> Result<Option<String>, AppError> {
    let payload = challenge
        .canonical_payload()
        .map_err(|error| AppError::internal(error.0))?;
    Ok(
        verify_detached(public_key, &payload, &encode_hex(signature))
            .err()
            .map(|error| error.message().to_string()),
    )
}

/// Verify one detached Ed25519 signature over `payload` against a registered public
/// key, returning the decoded signature bytes to record.
pub(crate) fn verify_detached(
    public_key: &[u8],
    payload: &[u8],
    signature_hex: &str,
) -> Result<Vec<u8>, AppError> {
    let signature_bytes = decode_hex(signature_hex)?;
    let public_key: [u8; 32] = public_key
        .try_into()
        .map_err(|_| AppError::internal("registered Ed25519 public key has invalid length"))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key)
        .map_err(|_| AppError::internal("registered Ed25519 public key is invalid"))?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|_| AppError::bad_request("signatureHex has invalid Ed25519 length"))?;
    verifying_key
        .verify_strict(payload, &signature)
        .map_err(|_| AppError::bad_request("detached signature does not verify"))?;
    Ok(signature_bytes)
}

/// Resolve an active enrolled key and return its public bytes for verification.
pub(crate) async fn ensure_active_enrolment(
    connection: &mut PgConnection,
    reviewer_uuid: Uuid,
    fingerprint: &str,
) -> Result<Vec<u8>, AppError> {
    sqlx::query_scalar(
        "SELECT k.public_key FROM drugref.reviewer_key_enrolment e \
         JOIN drugref.signing_key enrolled ON enrolled.signing_key_id = e.signing_key_id \
         JOIN drugref.signing_key k ON k.key_fingerprint = enrolled.key_fingerprint \
           AND k.superseded_by IS NULL AND k.status = $3 \
         WHERE e.reviewer_uuid = $1 AND k.key_fingerprint = $2 \
           AND e.superseded_by IS NULL AND e.enrolled",
    )
    .bind(reviewer_uuid)
    .bind(fingerprint)
    .bind(ACTIVE_KEY_STATUS)
    .fetch_optional(connection)
    .await?
    .ok_or_else(|| AppError::forbidden_message("an active enrolled signing key is required"))
}

/// Render a PostgreSQL-compatible timestamp with exactly six UTC fractional digits.
pub(crate) fn format_timestamp(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Micros, true)
}

/// Decode validated lowercase hexadecimal without accepting alternate spellings.
pub(crate) fn decode_hex(value: &str) -> Result<Vec<u8>, AppError> {
    if !value.len().is_multiple_of(2) {
        return Err(AppError::bad_request("hexadecimal value has odd length"));
    }
    value
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[high, low]| {
            let high = hex_nibble(high)?;
            let low = hex_nibble(low)?;
            Ok((high << 4) | low)
        })
        .collect()
}

/// Decode one lowercase hexadecimal nibble.
fn hex_nibble(value: u8) -> Result<u8, AppError> {
    match value {
        b'0'..=b'9' => Ok(value - b'0'),
        b'a'..=b'f' => Ok(value - b'a' + 10),
        _ => Err(AppError::bad_request(
            "hexadecimal values must use lowercase characters",
        )),
    }
}

/// Encode bytes as the registry's canonical lowercase hexadecimal.
pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::{
        decode_hex, encode_hex, ensure_fresh, format_timestamp, parse_signed_at, verify_detached,
        MAXIMUM_CHALLENGE_AGE_MINUTES, MAXIMUM_FUTURE_CLOCK_SKEW_SECONDS,
    };
    use axum::http::StatusCode;
    use chrono::{Duration, TimeZone, Utc};
    use ed25519_dalek::{Signer, SigningKey};

    /// Keep wire timestamps aligned with Python's six-digit UTC renderer.
    #[test]
    fn signing_timestamps_are_canonical_utc() {
        let instant = Utc
            .with_ymd_and_hms(2026, 8, 18, 1, 2, 3)
            .single()
            .expect("instant");
        assert_eq!(format_timestamp(instant), "2026-08-18T01:02:03.000000Z");
    }

    /// Round-trip canonical bytes without admitting uppercase aliases.
    #[test]
    fn signing_hex_is_lowercase_and_exact() {
        assert_eq!(encode_hex(&[0x00, 0xaf, 0xff]), "00afff");
        assert_eq!(decode_hex("00afff").expect("hex"), vec![0x00, 0xaf, 0xff]);
        assert!(decode_hex("00AF").is_err());
        assert!(decode_hex("abc").is_err());
        assert!(decode_hex("0g").is_err());
    }

    /// The one cryptographic gate both submit paths share: only a signature by this
    /// key over these exact bytes passes (a forged row would read `signed`).
    #[test]
    fn a_detached_signature_verifies_only_over_its_own_bytes_and_key() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let public = key.verifying_key().to_bytes();
        let signed = encode_hex(&key.sign(b"payload").to_bytes());
        assert!(verify_detached(&public, b"payload", &signed).is_ok());

        let refused = |public: &[u8], signature: &str| {
            verify_detached(public, b"payload", signature)
                .expect_err("refused")
                .status()
        };
        let other_bytes = encode_hex(&key.sign(b"other").to_bytes());
        assert_eq!(refused(&public, &other_bytes), StatusCode::BAD_REQUEST);
        let other_key = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
        assert_eq!(refused(&other_key, &signed), StatusCode::BAD_REQUEST);
        assert_eq!(refused(&public, &signed[..126]), StatusCode::BAD_REQUEST);
        assert_eq!(
            refused(&public, &signed.to_uppercase()),
            StatusCode::BAD_REQUEST
        );
    }

    /// The confirmation window bounds preview-to-submit time on both paths.
    #[test]
    fn a_stale_or_future_signing_instant_is_refused() {
        let now = Utc::now();
        assert!(ensure_fresh(now, "it").is_ok());
        for instant in [
            now - Duration::minutes(MAXIMUM_CHALLENGE_AGE_MINUTES + 1),
            now + Duration::seconds(MAXIMUM_FUTURE_CLOCK_SKEW_SECONDS + 60),
        ] {
            assert_eq!(
                ensure_fresh(instant, "it").expect_err("stale").status(),
                StatusCode::CONFLICT
            );
        }
    }

    /// Only the canonical six-digit UTC spelling of `signedAt` is accepted.
    #[test]
    fn only_the_canonical_signed_at_spelling_parses() {
        let canonical = "2026-11-26T00:00:00.000000Z";
        assert_eq!(
            format_timestamp(parse_signed_at(canonical).expect("canonical")),
            canonical
        );
        for spelling in [
            "2026-11-26T00:00:00Z",
            "2026-11-26T00:00:00.000000+00:00",
            "x",
        ] {
            assert_eq!(
                parse_signed_at(spelling).expect_err("refused").status(),
                StatusCode::BAD_REQUEST
            );
        }
    }
}
