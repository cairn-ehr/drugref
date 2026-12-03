//! Whether a curated ruling's recorded signatures VERIFY (#299 option 2).
//!
//! `curated_signature_status` is registry policy: it calls a ruling `signed` when any
//! signature row is by a key the registry does not object to. Postgres cannot check
//! the Ed25519 mathematics, so a signature row copied from another ruling, or a ruling
//! whose content no longer matches what was signed, still reads `signed`. The pending
//! list and the record histories therefore ask this module, as the ack list asks
//! `ack_signing`: a ruling is signed only when ONE of its registry-unobjected
//! signatures (db/098's `assertion_signature_registry`) verifies over its current
//! content. Any other registry-`signed` ruling reads `bad_signature`.
//!
//! A child of `signing` (`lib.rs` is at its line cap).

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use reviewer_domain::{CanonicalField, ReviewSignatureChallenge, SignatureStatus};
use sqlx::{postgres::PgRow, FromRow, PgConnection, PgPool, Postgres, Transaction};

use crate::{
    error::AppError,
    lab_effect_signing::{lab_effect_payload_fields, PAYLOAD_COLUMNS as LAB_EFFECT_COLUMNS},
    signing::{
        condition_payload_fields, interaction_payload_fields, CONDITION_PAYLOAD_COLUMNS,
        INTERACTION_PAYLOAD_COLUMNS,
    },
    signing_core::{format_timestamp, recorded_rejection},
};

/// A read-only REPEATABLE READ snapshot for a list or history and the check of its
/// signatures. Two READ COMMITTED reads could straddle a key revocation: the first sees
/// `signed`, the second no unobjected row, and a `signed_by_revoked_key` revision would
/// falsely read `bad_signature`.
pub(crate) async fn read_snapshot(
    pool: &PgPool,
) -> Result<Transaction<'static, Postgres>, AppError> {
    let mut snapshot = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *snapshot)
        .await?;
    Ok(snapshot)
}

/// One recorded, registry-unobjected signature and the ruling row it must cover.
#[derive(FromRow)]
pub(crate) struct Signed<P> {
    /// The ruling's revision id (`assertion_signature.target_id`).
    pub target_id: i64,
    pub payload_context: String,
    pub key_fingerprint: String,
    pub signed_at: DateTime<Utc>,
    pub signature: Vec<u8>,
    /// The registered key's public bytes (never NULL: an unobjected key is registered).
    pub public_key: Vec<u8>,
    /// The ruling's signed columns, as the signing challenge reads them.
    #[sqlx(flatten)]
    pub payload: P,
}

/// Renders one ruling row's frozen field list for a signer's fingerprint and instant:
/// the same function the signing challenge uses, so both build identical bytes.
type Render<P> = fn(&P, &str, &str) -> Vec<CanonicalField>;

/// Why a recorded signature does NOT confirm the ruling's current content, or `None`
/// when it does. The payload is rebuilt exactly as at signing, under the signature's
/// own key and instant. As in `ack_signing::rejection`: `Ok(Some(reason))` is a
/// verdict on this signature (it does not verify, its key is unusable, or its context
/// is one this service cannot rebuild); `Err` means the payload could not be rebuilt
/// at all, a bug in the frozen field contract, so the request fails loudly.
fn rejection<P>(
    target_kind: &str,
    row: &Signed<P>,
    render: Render<P>,
) -> Result<Option<String>, AppError> {
    // Every ruling kind has exactly one payload context so far: `<kind>/v1`.
    let context = format!("{target_kind}/v1");
    if row.payload_context != context {
        return Ok(Some(format!(
            "signed under {}, a context this service cannot check",
            row.payload_context
        )));
    }
    let signed_at = format_timestamp(row.signed_at);
    let challenge = ReviewSignatureChallenge {
        target_kind: target_kind.into(),
        target_id: row.target_id,
        payload_context: context,
        fields: render(&row.payload, &row.key_fingerprint, &signed_at),
        payload_digest: String::new(),
        signed_at,
    };
    recorded_rejection(&challenge, &row.signature, &row.public_key)
}

/// Of `revision_ids` (rulings of one target kind), those that at least one
/// registry-unobjected signature verifies over. Every rejection is logged: a
/// signature that does not verify is an insider's copy or alteration (#299), and the
/// GUI label alone would leave the server no record of it.
async fn checked<P>(
    connection: &mut PgConnection,
    target_kind: &str,
    columns: &str,
    join: &str,
    revision_ids: &[i64],
    render: Render<P>,
) -> Result<HashSet<i64>, AppError>
where
    P: for<'r> FromRow<'r, PgRow> + Send + Unpin,
{
    let rows = sqlx::query_as::<_, Signed<P>>(&format!(
        "SELECT r.target_id, r.payload_context, r.key_fingerprint, r.signed_at, \
                r.signature, r.public_key, {columns} \
         FROM drugref.assertion_signature_registry r {join} \
         WHERE r.target_kind = $1 AND r.unobjected AND r.target_id = ANY($2)"
    ))
    .bind(target_kind)
    .bind(revision_ids)
    .fetch_all(connection)
    .await?;
    let mut confirmed = HashSet::new();
    for row in &rows {
        match rejection(target_kind, row, render)? {
            None => {
                confirmed.insert(row.target_id);
            }
            Some(reason) => tracing::warn!(
                target_kind,
                revision_id = row.target_id,
                key_fingerprint = %row.key_fingerprint,
                %reason,
                "a recorded ruling signature does not confirm the ruling"
            ),
        }
    }
    Ok(confirmed)
}

/// Of `revision_ids` of `target_kind` (`curated_interaction`, `curated_condition` or
/// `curated_lab_effect`), those a verifying, registry-unobjected signature confirms.
pub(crate) async fn confirmed(
    connection: &mut PgConnection,
    target_kind: &str,
    revision_ids: &[i64],
) -> Result<HashSet<i64>, AppError> {
    if revision_ids.is_empty() {
        return Ok(HashSet::new());
    }
    // Each join is spelled out, not built from `target_kind`, so the table it reads is
    // visible to `tests/test_lab_effect_reader_contract.py` and to a grep.
    match target_kind {
        "curated_interaction" => {
            let join = "JOIN drugref.curated_interaction c \
                        ON c.curated_interaction_id = r.target_id";
            let columns = INTERACTION_PAYLOAD_COLUMNS;
            let render = interaction_payload_fields;
            checked(connection, target_kind, columns, join, revision_ids, render).await
        }
        "curated_condition" => {
            let join = "JOIN drugref.curated_condition c ON c.curated_condition_id = r.target_id";
            let columns = CONDITION_PAYLOAD_COLUMNS;
            let render = condition_payload_fields;
            checked(connection, target_kind, columns, join, revision_ids, render).await
        }
        "curated_lab_effect" => {
            let join = "JOIN drugref.curated_lab_effect c ON c.curated_lab_effect_id = r.target_id";
            let columns = LAB_EFFECT_COLUMNS;
            let render = lab_effect_payload_fields;
            checked(connection, target_kind, columns, join, revision_ids, render).await
        }
        other => Err(AppError::internal(format!("no ruling payload for {other}"))),
    }
}

/// Relabel each registry-`signed` status whose revision is not in `confirmed` as
/// `bad_signature`; every other status is the registry's own verdict and stays.
fn relabel(statuses: Vec<(i64, &mut SignatureStatus)>, confirmed: &HashSet<i64>) {
    for (revision_id, status) in statuses {
        if *status == SignatureStatus::Signed && !confirmed.contains(&revision_id) {
            *status = SignatureStatus::BadSignature;
        }
    }
}

/// Check every registry-`signed` revision among `statuses` (pairs of revision id and
/// its status, all of one `target_kind`) and relabel those no signature confirms.
pub(crate) async fn relabel_unverified(
    connection: &mut PgConnection,
    target_kind: &str,
    statuses: Vec<(i64, &mut SignatureStatus)>,
) -> Result<(), AppError> {
    let signed: Vec<i64> = statuses
        .iter()
        .filter(|(_, status)| **status == SignatureStatus::Signed)
        .map(|(revision_id, _)| *revision_id)
        .collect();
    let confirmed = confirmed(connection, target_kind, &signed).await?;
    relabel(statuses, &confirmed);
    Ok(())
}

#[cfg(test)]
#[path = "verification_tests.rs"]
mod tests;
