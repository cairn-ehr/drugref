//! Lab-effect review: the (drug, analyte) record read and the ruling write (#294 step 4).
//!
//! Which label readings a ruling answers is decided ONLY by the database view
//! `drugref.lab_effect_open_label_statement`; nothing here re-implements that rule.
//! A ruling is appended to `drugref.curated_lab_effect` and supersedes the live row on
//! its natural key, as the Python writer `curation_lab_effect.record_lab_effect_ruling`
//! does.

use chrono::{DateTime, Utc};
use reviewer_domain::{
    CoMedication, CreateLabEffectRulingRequest, LabEffectDirection, LabEffectEvidence,
    LabEffectReading, LabEffectRecord, LabEffectRole, LabEffectRuling, LabEffectTarget,
    LabEffectVerdict, ReviewKind, SignatureStatus,
};
use sqlx::{FromRow, PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    decision_targets::{lock_target, parse_target, resolve_question, ReviewTarget},
    AppError,
};

/// Most evidence rows one record carries; a common drug has hundreds of occurrences.
pub const EVIDENCE_LIMIT: i64 = 200;

/// The nil UUID the database uses for "no co-medication" in its generated key column.
const NO_CO_MEDICATION: Uuid = Uuid::nil();

/// Parse a direction read from the gap or evidence views; an unknown spelling is a 500
/// rather than a string the form would echo back into a request the service refuses.
pub(crate) fn direction(value: &str) -> Result<LabEffectDirection, AppError> {
    LabEffectDirection::parse(value)
        .ok_or_else(|| AppError::internal(format!("unknown direction {value}")))
}

/// Rebuild the wire co-medication from the database's `(kind, uuid)` key columns.
pub(crate) fn co_medication(kind: &str, uuid: Uuid) -> Result<CoMedication, AppError> {
    match kind {
        "none" => Ok(CoMedication::None),
        "moiety" => Ok(CoMedication::Moiety { uuid }),
        "class" => Ok(CoMedication::Class { uuid }),
        other => Err(AppError::internal(format!(
            "unknown co-medication kind {other}"
        ))),
    }
}

/// Parse a request's target key into the pair it names (the shared target parser).
fn parse_key(target_key: &str) -> Result<LabEffectTarget, AppError> {
    match parse_target(ReviewKind::LabEffect, target_key)? {
        ReviewTarget::LabEffect {
            moiety_uuid,
            analyte_code,
        } => Ok(LabEffectTarget {
            moiety_uuid,
            analyte_code,
        }),
        _ => Err(AppError::bad_request("targetKey is not canonical")),
    }
}

/// One row of `lab_effect_open_label_statement` with the co-medication's display name.
#[derive(FromRow)]
struct ReadingRow {
    direction: String,
    role_read: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    co_medication_name: Option<String>,
    open_directions: Vec<String>,
    strongest_section: String,
    section_rank: i32,
    label_count: i64,
}

/// One row of `lab_effect_label_evidence`, with the span located inside its quote.
#[derive(FromRow)]
struct EvidenceRow {
    set_id: String,
    version: String,
    section: String,
    term_id: String,
    role_read: String,
    role_rule: Option<String>,
    direction: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    quote_text: Option<String>,
    span_start_in_quote: Option<i32>,
    span_length: i32,
}

/// One `curated_lab_effect` row (live or superseded) with its signature status.
#[derive(FromRow)]
pub(crate) struct RulingRow {
    revision_id: i64,
    direction: String,
    role: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    co_medication_name: Option<String>,
    verdict: String,
    onset_min_days: Option<i32>,
    onset_max_days: Option<i32>,
    method: Option<String>,
    reviewed_by: String,
    reviewed_against: String,
    reviewed_at: DateTime<Utc>,
    superseded_by: Option<i64>,
    signature_status: String,
}

impl TryFrom<RulingRow> for LabEffectRuling {
    type Error = AppError;

    /// Parse the database vocabularies into the typed wire ruling.
    fn try_from(row: RulingRow) -> Result<Self, AppError> {
        let bad = |what: &str, value: &str| AppError::internal(format!("unknown {what} {value}"));
        Ok(Self {
            revision_id: row.revision_id,
            direction: LabEffectDirection::parse(&row.direction)
                .ok_or_else(|| bad("direction", &row.direction))?,
            role: LabEffectRole::parse(&row.role).ok_or_else(|| bad("role", &row.role))?,
            co_medication: co_medication(&row.co_medication_kind, row.co_medication_uuid)?,
            co_medication_name: row.co_medication_name,
            verdict: LabEffectVerdict::parse(&row.verdict)
                .ok_or_else(|| bad("verdict", &row.verdict))?,
            onset_min_days: row.onset_min_days,
            onset_max_days: row.onset_max_days,
            method: row.method,
            reviewed_by: row.reviewed_by,
            reviewed_against: row.reviewed_against,
            reviewed_at: row.reviewed_at.to_rfc3339(),
            superseded_by: row.superseded_by,
            signature_status: SignatureStatus::try_from(row.signature_status.as_str())
                .map_err(|error| AppError::internal(error.to_string()))?,
        })
    }
}

/// Read the pair's record on a fresh connection.
pub async fn load(pool: &PgPool, target_key: &str) -> Result<LabEffectRecord, AppError> {
    let mut connection = pool.acquire().await?;
    load_in(&mut connection, target_key).await
}

/// Read the pair's record on a caller-owned connection or transaction (so the write
/// path and signing can read their own uncommitted rows).
pub(crate) async fn load_in(
    connection: &mut PgConnection,
    target_key: &str,
) -> Result<LabEffectRecord, AppError> {
    let target = parse_key(target_key)?;
    let question_uuid: Uuid = sqlx::query_scalar(
        "SELECT question_uuid FROM drugref.open_question \
         WHERE gap_kind = 'unconfirmed_label_lab_effect' AND gap_key = $1",
    )
    .bind(target_key)
    .fetch_optional(&mut *connection)
    .await?
    .ok_or_else(|| AppError::not_found("review target is not registered"))?;
    // A cross join: no row when either the moiety or the analyte is missing.
    let (subject_name, analyte_name): (String, String) = sqlx::query_as(
        "SELECT sm.display_name, la.display_name \
         FROM drugref.substance_moiety sm, drugref.lab_analyte la \
         WHERE sm.moiety_uuid = $1 AND la.analyte_code = $2",
    )
    .bind(target.moiety_uuid)
    .bind(&target.analyte_code)
    .fetch_optional(&mut *connection)
    .await?
    .ok_or_else(|| AppError::not_found("the worklist question names an unknown drug or analyte"))?;

    // The view decides which readings are still open; this only names the co-medication.
    let readings: Vec<ReadingRow> = sqlx::query_as(
        "SELECT st.direction, st.role_read, st.co_medication_kind, st.co_medication_uuid, \
                coalesce(m.display_name, c.class_name) AS co_medication_name, \
                st.open_directions, st.strongest_section, st.section_rank, st.label_count \
         FROM drugref.lab_effect_open_label_statement st \
         LEFT JOIN drugref.substance_moiety m \
                ON st.co_medication_kind = 'moiety' AND m.moiety_uuid = st.co_medication_uuid \
         LEFT JOIN drugref.substance_class c \
                ON st.co_medication_kind = 'class' AND c.class_uuid = st.co_medication_uuid \
         WHERE st.subject_moiety = $1 AND st.analyte_code = $2 \
         ORDER BY st.section_rank, st.direction, st.role_read, st.co_medication_uuid",
    )
    .bind(target.moiety_uuid)
    .bind(&target.analyte_code)
    .fetch_all(&mut *connection)
    .await?;

    let mut evidence: Vec<EvidenceRow> = sqlx::query_as(
        "SELECT set_id, version, section, term_id, role_read, role_rule, direction, \
                co_medication_kind, co_medication_uuid, quote_text, \
                CASE WHEN quote_text IS NULL THEN NULL ELSE char_start - quote_start END \
                     AS span_start_in_quote, \
                char_end - char_start AS span_length \
         FROM drugref.lab_effect_label_evidence \
         WHERE subject_moiety = $1 AND analyte_code = $2 \
         ORDER BY section_rank, set_id, char_start, version, section, term_id LIMIT $3",
    )
    .bind(target.moiety_uuid)
    .bind(&target.analyte_code)
    .bind(EVIDENCE_LIMIT + 1)
    .fetch_all(&mut *connection)
    .await?;
    let evidence_truncated = evidence.len() as i64 > EVIDENCE_LIMIT;
    evidence.truncate(EVIDENCE_LIMIT as usize);

    Ok(LabEffectRecord {
        class_rulings: Vec::new(), // filled by the class-reach loader (a later task)
        target_key: target_key.to_string(),
        moiety_uuid: target.moiety_uuid,
        subject_name,
        analyte_code: target.analyte_code.clone(),
        analyte_name,
        question_uuid,
        next_reviewed_against: label_release(&mut *connection, &target).await?,
        open_readings: readings
            .into_iter()
            .map(|r| {
                Ok(LabEffectReading {
                    direction: direction(&r.direction)?,
                    role_read: r.role_read,
                    co_medication: co_medication(&r.co_medication_kind, r.co_medication_uuid)?,
                    co_medication_name: r.co_medication_name,
                    open_directions: r.open_directions,
                    strongest_section: r.strongest_section,
                    section_rank: r.section_rank,
                    label_count: r.label_count,
                })
            })
            .collect::<Result<_, AppError>>()?,
        evidence: evidence
            .into_iter()
            .map(|e| {
                Ok(LabEffectEvidence {
                    set_id: e.set_id,
                    version: e.version,
                    section: e.section,
                    term_id: e.term_id,
                    role_read: e.role_read,
                    role_rule: e.role_rule,
                    direction: direction(&e.direction)?,
                    co_medication: co_medication(&e.co_medication_kind, e.co_medication_uuid)?,
                    quote_text: e.quote_text,
                    span_start_in_quote: e.span_start_in_quote,
                    span_length: e.span_length,
                })
            })
            .collect::<Result<_, AppError>>()?,
        evidence_truncated,
        rulings: ruling_history(
            &mut *connection,
            "moiety",
            target.moiety_uuid,
            &target.analyte_code,
        )
        .await?,
    })
}

/// Every `curated_lab_effect` row (live and superseded) on one subject and analyte,
/// oldest first, with signature status. `subject_kind` is `moiety` or `class`, as the
/// table's generated column spells it.
pub(crate) async fn ruling_history(
    connection: &mut PgConnection,
    subject_kind: &str,
    subject_uuid: Uuid,
    analyte_code: &str,
) -> Result<Vec<LabEffectRuling>, AppError> {
    let rows: Vec<RulingRow> = sqlx::query_as(
        "SELECT c.curated_lab_effect_id AS revision_id, c.direction, c.role, \
                c.co_medication_kind, c.co_medication_uuid, \
                coalesce(m.display_name, k.class_name) AS co_medication_name, \
                c.verdict, c.onset_min_days, c.onset_max_days, c.method, c.reviewed_by, \
                c.reviewed_against, c.reviewed_at, c.superseded_by, \
                coalesce(s.signature_status, 'unsigned') AS signature_status \
         FROM drugref.curated_lab_effect c \
         LEFT JOIN drugref.curated_signature_status s \
                ON s.target_kind = 'curated_lab_effect' AND s.target_id = c.curated_lab_effect_id \
         LEFT JOIN drugref.substance_moiety m ON m.moiety_uuid = c.co_medication_moiety_uuid \
         LEFT JOIN drugref.substance_class k ON k.class_uuid = c.co_medication_class_uuid \
         WHERE c.subject_kind = $1 AND c.subject_uuid = $2 AND c.analyte_code = $3 \
         ORDER BY c.reviewed_at, c.curated_lab_effect_id",
    )
    .bind(subject_kind)
    .bind(subject_uuid)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?;
    rows.into_iter().map(LabEffectRuling::try_from).collect()
}

/// The upstream releases of the label runs behind the pair's readings, joined for the
/// `reviewed_against` citation; `None` when no label reading is left. A `not_an_effect`
/// occurrence is no reading, so it is excluded with the same predicate as the queue's
/// `upstream_releases` and the gap view's `label_count`.
async fn label_release(
    connection: &mut PgConnection,
    target: &LabEffectTarget,
) -> Result<Option<String>, AppError> {
    label_release_of(connection, &[target.moiety_uuid], &target.analyte_code).await
}

/// `label_release` over several drugs at once (a class ruling cites its members'
/// readings), so the drug and class citations share one query and cannot drift. The
/// drugs go in as a bound array: a 3,626-member class took 0.17-0.36 s this way
/// (cache-dependent) against 2.1 s joining the class view (`drugref_quote294`,
/// 2026-12-01).
pub(crate) async fn label_release_of(
    connection: &mut PgConnection,
    moieties: &[Uuid],
    analyte_code: &str,
) -> Result<Option<String>, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT string_agg(DISTINCT r.upstream_release, ' / ' ORDER BY r.upstream_release) \
         FROM (SELECT DISTINCT ingest_run FROM drugref.lab_effect_label_evidence \
               WHERE subject_moiety = ANY($1) AND analyte_code = $2 \
                 AND role_read <> 'not_an_effect') e \
         JOIN drugref.ingest_run r ON r.ingest_run_id = e.ingest_run",
    )
    .bind(moieties)
    .bind(analyte_code)
    .fetch_one(connection)
    .await?)
}

/// The live row on the ruling's natural key: what the Python writer compares against.
#[derive(FromRow)]
struct LiveRow {
    curated_lab_effect_id: i64,
    verdict: String,
    onset_min_days: Option<i32>,
    onset_max_days: Option<i32>,
    method: Option<String>,
    question_uuid: Option<Uuid>,
    reviewed_by: String,
    reviewed_against: String,
}

/// Split a wire co-medication into the `(kind, uuid)` pair of the key columns.
pub(crate) fn co_key(value: CoMedication) -> (&'static str, Uuid) {
    match value {
        CoMedication::None => ("none", NO_CO_MEDICATION),
        CoMedication::Moiety { uuid } => ("moiety", uuid),
        CoMedication::Class { uuid } => ("class", uuid),
    }
}

/// Append a ruling (or revise the live one) atomically, then return the refreshed
/// record. Idempotent: an identical live row is left alone.
pub async fn create(
    pool: &PgPool,
    input: &CreateLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<LabEffectRecord, AppError> {
    let target = parse_key(&input.target_key)?;
    let mut transaction = pool.begin().await?;
    // 1. Serialise on the target and find the question.
    lock_target(&mut transaction, &input.target_key).await?;
    let question_uuid =
        resolve_question(&mut transaction, ReviewKind::LabEffect, &input.target_key).await?;
    // 2. The live row on the natural key must be the one the form was loaded with.
    let (co_kind, co_uuid) = co_key(input.co_medication);
    let live: Option<LiveRow> = sqlx::query_as(
        "SELECT curated_lab_effect_id, verdict, onset_min_days, onset_max_days, method, \
                question_uuid, reviewed_by, reviewed_against \
         FROM drugref.curated_lab_effect \
         WHERE superseded_by IS NULL AND subject_kind = 'moiety' AND subject_uuid = $1 \
           AND analyte_code = $2 AND direction = $3 AND role = $4 \
           AND co_medication_kind = $5 AND co_medication_uuid = $6",
    )
    .bind(target.moiety_uuid)
    .bind(&target.analyte_code)
    .bind(input.direction.as_str())
    .bind(input.role.as_str())
    .bind(co_kind)
    .bind(co_uuid)
    .fetch_optional(&mut *transaction)
    .await?;
    if live.as_ref().map(|l| l.curated_lab_effect_id) != input.expected_revision_id {
        return Err(AppError::conflict(
            "ruling changed since this form was loaded; reload the record",
        ));
    }
    // The release the labels came from; failing that, the one the live ruling cited.
    let reviewed_against = match label_release(&mut transaction, &target).await? {
        Some(value) => value,
        None => live
            .as_ref()
            .map(|l| l.reviewed_against.clone())
            .ok_or_else(|| {
                AppError::conflict(
                    "this pair has no label readings left; only an existing ruling can be revised",
                )
            })?,
    };
    // 3. Same compared fields as the Python `_COMPARED`: nothing to write.
    if let Some(l) = &live {
        if l.verdict == input.verdict.as_str()
            && l.onset_min_days == input.onset_min_days
            && l.onset_max_days == input.onset_max_days
            && l.method == input.method
            && l.question_uuid == Some(question_uuid)
            && l.reviewed_by == reviewed_by
            && l.reviewed_against == reviewed_against
        {
            return load_in(&mut transaction, &input.target_key).await;
        }
    }
    // 4. Insert, then point the old live row at it.
    let new_id = insert_ruling(
        &mut transaction,
        &target,
        input,
        question_uuid,
        reviewed_by,
        &reviewed_against,
    )
    .await?;
    if let Some(l) = live {
        let result = sqlx::query(
            "UPDATE drugref.curated_lab_effect SET superseded_by = $1 \
             WHERE curated_lab_effect_id = $2 AND superseded_by IS NULL",
        )
        .bind(new_id)
        .bind(l.curated_lab_effect_id)
        .execute(&mut *transaction)
        .await?;
        // Someone else (e.g. the Python CLI) superseded it first.
        if result.rows_affected() != 1 {
            return Err(AppError::conflict(
                "ruling changed since this form was loaded; reload the record",
            ));
        }
    }
    // 5. The refreshed record, read before commit so it shows the new row.
    let record = load_in(&mut transaction, &input.target_key).await?;
    transaction.commit().await?;
    Ok(record)
}

/// INSERT one `curated_lab_effect` row and return its id. Does no domain validation
/// (the request's `validate()` does); a CHECK violation (SQLSTATE 23514) or a
/// foreign-key violation (23503, e.g. an unknown co-medication) becomes a 400 naming the
/// constraint, and every other database error stays a 500.
pub(crate) async fn insert_ruling(
    transaction: &mut Transaction<'_, Postgres>,
    target: &LabEffectTarget,
    input: &CreateLabEffectRulingRequest,
    question_uuid: Uuid,
    reviewed_by: &str,
    reviewed_against: &str,
) -> Result<i64, AppError> {
    let (moiety, class) = match input.co_medication {
        CoMedication::None => (None, None),
        CoMedication::Moiety { uuid } => (Some(uuid), None),
        CoMedication::Class { uuid } => (None, Some(uuid)),
    };
    sqlx::query_scalar(
        "INSERT INTO drugref.curated_lab_effect \
         (subject_moiety_uuid, analyte_code, direction, role, co_medication_moiety_uuid, \
          co_medication_class_uuid, verdict, onset_min_days, onset_max_days, method, \
          question_uuid, source, reviewed_by, reviewed_against) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'DRUGREF', $12, $13) \
         RETURNING curated_lab_effect_id",
    )
    .bind(target.moiety_uuid)
    .bind(&target.analyte_code)
    .bind(input.direction.as_str())
    .bind(input.role.as_str())
    .bind(moiety)
    .bind(class)
    .bind(input.verdict.as_str())
    .bind(input.onset_min_days)
    .bind(input.onset_max_days)
    .bind(&input.method)
    .bind(question_uuid)
    .bind(reviewed_by)
    .bind(reviewed_against)
    .fetch_one(&mut **transaction)
    .await
    .map_err(|error| match &error {
        // 23514 = CHECK violation, 23503 = foreign-key violation (e.g. unknown co-medication).
        sqlx::Error::Database(db) if matches!(db.code().as_deref(), Some("23514" | "23503")) => {
            AppError::bad_request(format!(
                "{}: the ruling violates a database rule",
                db.constraint().unwrap_or("database constraint")
            ))
        }
        _ => AppError::from(error),
    })
}
