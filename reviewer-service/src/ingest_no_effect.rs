//! The "no effect" answers an ingest created, for the reviewer app (#406): list every one
//! no reviewer has seen, and record that the signed-in reviewer has seen the list.
//!
//! WHY. An ingest writes no ruling, so nobody is shown a preview, yet it can make a drug
//! read "no effect" (db/105, #396). `drugref publish` refuses until a reviewer has seen
//! each one. This is the ONLY writer of `ingest_no_effect_seen` outside a release replay
//! (owner ruling 2026-12-27): the record says which account was signed in, not a name that
//! somebody typed on the command line.
//!
//! WHICH findings need seeing is the view `ingest_no_effect_unseen`, which the CLI and the
//! publish refusal read too. The digest of the list has its one spelling here.

use axum::{extract::State, http::HeaderMap, http::StatusCode, Json};
use chrono::{DateTime, Utc};
use reviewer_domain::{
    ConfirmIngestNoEffectRequest, IngestNoEffectConfirmation, IngestNoEffectFinding,
    IngestNoEffectList, ReviewerAccount,
};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

use crate::{
    authenticate_headers, lab_effects::direction, signing_core::encode_hex, AppError, AppState,
};

/// Every unseen finding with what the screen shows beside it, in the CLI's order: oldest
/// run first, then by drug, analyte and direction. One statement, so one snapshot. The
/// registered question is what `lab_effects::load` needs to open the drug's record.
const LIST_SQL: &str = "\
SELECT u.finding_id, u.ingest_run_id, u.source, u.upstream_release, u.found_at,
       u.moiety_uuid, u.display_name, u.analyte_code, a.display_name AS analyte_name,
       u.direction,
       EXISTS (SELECT 1 FROM drugref.spl_lab_label_subject s
               WHERE  s.moiety_uuid = u.moiety_uuid) AS label_read,
       (SELECT q.gap_key FROM drugref.open_question q
        WHERE  q.gap_kind = 'unconfirmed_label_lab_effect'
          AND  q.gap_key = 'LABEFFECT:' || u.moiety_uuid || ':' || u.analyte_code)
           AS drug_target_key
FROM   drugref.ingest_no_effect_unseen u
JOIN   drugref.lab_analyte a ON a.analyte_code = u.analyte_code
ORDER  BY u.ingest_run_id, u.display_name, u.moiety_uuid, u.analyte_code, u.direction";

/// One row of `LIST_SQL`.
#[derive(FromRow)]
struct FindingRow {
    finding_id: i64,
    ingest_run_id: i64,
    source: String,
    upstream_release: String,
    found_at: DateTime<Utc>,
    moiety_uuid: Uuid,
    display_name: String,
    analyte_code: String,
    analyte_name: String,
    direction: String,
    label_read: bool,
    drug_target_key: Option<String>,
}

impl TryFrom<FindingRow> for IngestNoEffectFinding {
    type Error = AppError;

    /// Parse the database's direction and spell the time for the wire.
    fn try_from(row: FindingRow) -> Result<Self, Self::Error> {
        Ok(Self {
            finding_id: row.finding_id,
            ingest_run_id: row.ingest_run_id,
            source: row.source,
            upstream_release: row.upstream_release,
            found_at: row.found_at.to_rfc3339(),
            moiety_uuid: row.moiety_uuid,
            display_name: row.display_name,
            analyte_code: row.analyte_code,
            analyte_name: row.analyte_name,
            direction: direction(&row.direction)?,
            label_read: row.label_read,
            drug_target_key: row.drug_target_key,
        })
    }
}

/// The name of exactly this set of findings: SHA-256 over the sorted ids joined by `,`.
/// Order-free, so the list and the write need not read in the same order.
fn digest_of(finding_ids: impl IntoIterator<Item = i64>) -> String {
    let mut ids: Vec<i64> = finding_ids.into_iter().collect();
    ids.sort_unstable();
    let spelled: Vec<String> = ids.iter().map(i64::to_string).collect();
    encode_hex(&Sha256::digest(spelled.join(",").as_bytes()))
}

/// Read every finding no reviewer has seen (what `drugref audit no-effect` prints).
pub async fn list(pool: &PgPool) -> Result<IngestNoEffectList, AppError> {
    let findings = sqlx::query_as::<_, FindingRow>(LIST_SQL)
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(IngestNoEffectFinding::try_from)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(IngestNoEffectList {
        digest: digest_of(findings.iter().map(|finding| finding.finding_id)),
        findings,
    })
}

/// Record that `reviewer` has seen every unseen finding, if they are still exactly the
/// ones `input` names; otherwise refuse (409 `stale_form`) and write nothing.
///
/// Only the findings read here are recorded, so one that an ingest adds after the read is
/// still unseen. Two reviewers confirming the same list at the same moment: the second
/// waits for the first on the primary key, records nothing and is refused, so nobody is
/// told that a list was recorded under their name when it was not.
pub async fn confirm(
    pool: &PgPool,
    input: &ConfirmIngestNoEffectRequest,
    reviewer: &ReviewerAccount,
) -> Result<IngestNoEffectConfirmation, AppError> {
    let mut transaction = pool.begin().await?;
    let unseen: Vec<i64> =
        sqlx::query_scalar("SELECT finding_id FROM drugref.ingest_no_effect_unseen")
            .fetch_all(&mut *transaction)
            .await?;
    if unseen.is_empty() {
        return Err(AppError::stale(
            "nothing is left to confirm: another reviewer confirmed the list, or its drugs \
             no longer read \"no effect\"",
        ));
    }
    if digest_of(unseen.iter().copied()) != input.expected_digest {
        return Err(AppError::stale(
            "the list changed after it was loaded, so nothing was recorded; read it again",
        ));
    }
    let recorded = sqlx::query(
        "INSERT INTO drugref.ingest_no_effect_seen (finding_id, seen_by, reviewer_uuid) \
         SELECT id, $2, $3 FROM unnest($1::bigint[]) AS id ORDER BY id \
         ON CONFLICT DO NOTHING",
    )
    .bind(&unseen)
    .bind(&reviewer.full_name)
    .bind(reviewer.reviewer_uuid)
    .execute(&mut *transaction)
    .await?
    .rows_affected();
    if recorded != unseen.len() as u64 {
        // Dropping the transaction rolls back whatever part was new.
        return Err(AppError::stale(
            "another reviewer confirmed this list at the same moment, so nothing was \
             recorded under your name",
        ));
    }
    transaction.commit().await?;
    Ok(IngestNoEffectConfirmation {
        recorded: u32::try_from(recorded).unwrap_or(u32::MAX),
        seen_by: reviewer.full_name.clone(),
    })
}

/// List the unseen findings for any authenticated reviewer.
pub(crate) async fn list_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<IngestNoEffectList>, AppError> {
    authenticate_headers(&state, &headers).await?;
    Ok(Json(list(&state.pool).await?))
}

/// Record the list as seen by the authenticated reviewer, never by a name in the request.
pub(crate) async fn confirm_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ConfirmIngestNoEffectRequest>,
) -> Result<(StatusCode, Json<IngestNoEffectConfirmation>), AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let input = input
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    let done = confirm(&state.pool, &input, &authenticated.reviewer).await?;
    Ok((StatusCode::CREATED, Json(done)))
}

#[cfg(test)]
#[path = "ingest_no_effect_tests.rs"]
mod tests;
