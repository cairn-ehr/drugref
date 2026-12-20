//! The `curated_lab_effect` row operations shared by the drug and class ruling writes
//! (#294): read the live row on a key, INSERT a new row, supersede the old one. One
//! copy, so both writes find the same key, map database refusals to the same 400s and
//! report a lost race with the same 409.

use reviewer_domain::{
    CoMedication, CreateClassLabEffectRulingRequest, CreateLabEffectRulingRequest,
    LabEffectDirection, LabEffectRole, LabEffectVerdict,
};
use sqlx::{FromRow, Postgres, Transaction};
use uuid::Uuid;

use crate::AppError;

#[path = "no_effect.rs"]
pub(crate) mod no_effect;

/// The stale-form conflict's display text. Clients branch on the `stale_form` code that
/// [`AppError::stale`] attaches, never on this wording (#320).
pub(crate) const STALE: &str = "ruling changed since this form was loaded; reload the record";

/// The nil UUID the database uses for "no co-medication" in its generated key column.
const NO_CO_MEDICATION: Uuid = Uuid::nil();

/// Split a wire co-medication into the `(kind, uuid)` pair of the key columns.
pub(crate) fn co_key(value: CoMedication) -> (&'static str, Uuid) {
    match value {
        CoMedication::None => ("none", NO_CO_MEDICATION),
        CoMedication::Moiety { uuid } => ("moiety", uuid),
        CoMedication::Class { uuid } => ("class", uuid),
    }
}

/// The live row on the ruling's natural key: what the Python writer compares against.
#[derive(FromRow)]
pub(crate) struct LiveRow {
    /// Its revision id.
    pub curated_lab_effect_id: i64,
    /// Its verdict, as the database spells it.
    pub verdict: String,
    /// Earliest onset, in days.
    pub onset_min_days: Option<i32>,
    /// Latest onset, in days.
    pub onset_max_days: Option<i32>,
    /// Assay method.
    pub method: Option<String>,
    /// The worklist question it cites (NULL for a class ruling).
    pub question_uuid: Option<Uuid>,
    /// Who made it.
    pub reviewed_by: String,
    /// The release it was made against.
    pub reviewed_against: String,
}

/// Who a ruling is about: one drug (moiety) or every drug of a class.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RulingSubject {
    /// A drug ruling (`subject_moiety_uuid`).
    Moiety(Uuid),
    /// A class ruling (`subject_class_uuid`); it reaches the class's members.
    Class(Uuid),
}

/// The ruled fields both request types carry, borrowed from the request.
pub(crate) struct RulingValues<'a> {
    /// Analyte vocabulary code.
    pub analyte_code: &'a str,
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// The finding.
    pub verdict: LabEffectVerdict,
    /// Earliest onset, in days.
    pub onset_min_days: Option<i32>,
    /// Latest onset, in days.
    pub onset_max_days: Option<i32>,
    /// Assay method affected (only with `interferes`).
    pub method: Option<&'a str>,
}

impl RulingSubject {
    /// The `(subject_kind, subject_uuid)` pair of the table's generated key columns.
    pub(crate) fn key(self) -> (&'static str, Uuid) {
        match self {
            RulingSubject::Moiety(uuid) => ("moiety", uuid),
            RulingSubject::Class(uuid) => ("class", uuid),
        }
    }
}

impl<'a> RulingValues<'a> {
    /// The drug request's ruled fields; `analyte_code` comes from its parsed target key.
    pub(crate) fn of_drug(input: &'a CreateLabEffectRulingRequest, analyte_code: &'a str) -> Self {
        Self {
            analyte_code,
            direction: input.direction,
            role: input.role,
            co_medication: input.co_medication,
            verdict: input.verdict,
            onset_min_days: input.onset_min_days,
            onset_max_days: input.onset_max_days,
            method: input.method.as_deref(),
        }
    }

    /// The class request's ruled fields; `analyte_code` is the request's code, whose
    /// `[a-z0-9_]+` shape `validate()` already checked (it is never trimmed).
    pub(crate) fn of_class(
        input: &'a CreateClassLabEffectRulingRequest,
        analyte_code: &'a str,
    ) -> Self {
        Self {
            analyte_code,
            direction: input.direction,
            role: input.role,
            co_medication: input.co_medication,
            verdict: input.verdict,
            onset_min_days: input.onset_min_days,
            onset_max_days: input.onset_max_days,
            method: input.method.as_deref(),
        }
    }
}

/// INSERT one `curated_lab_effect` row and return its id. Does no domain validation
/// (the request's `validate()` does); a CHECK violation (SQLSTATE 23514) or a
/// foreign-key violation (23503, e.g. an unknown co-medication) becomes a 400 naming the
/// constraint, and every other database error stays a 500. A class ruling cites no
/// question (`None`); a drug ruling cites its (drug, analyte) worklist question.
///
/// `explicit_id`: `None` takes the id from the identity sequence (every real write).
/// `Some(id)` is for the "no effect" dry run (issue 321): the row is inserted with that id
/// (`OVERRIDING SYSTEM VALUE`, see [`no_effect::throwaway_id`]), so a preview that is then
/// rolled back never advances the sequence and never leaves a gap in revision numbers.
pub(crate) async fn insert_ruling(
    transaction: &mut Transaction<'_, Postgres>,
    subject: RulingSubject,
    values: &RulingValues<'_>,
    question_uuid: Option<Uuid>,
    reviewed_by: &str,
    reviewed_against: &str,
    explicit_id: Option<i64>,
) -> Result<i64, AppError> {
    let (subject_moiety, subject_class) = match subject {
        RulingSubject::Moiety(uuid) => (Some(uuid), None),
        RulingSubject::Class(uuid) => (None, Some(uuid)),
    };
    let (moiety, class) = match values.co_medication {
        CoMedication::None => (None, None),
        CoMedication::Moiety { uuid } => (Some(uuid), None),
        CoMedication::Class { uuid } => (None, Some(uuid)),
    };
    // The id column and its value are spelled only when an id is given ($15).
    let (id_column, overriding, id_value) = match explicit_id {
        Some(_) => (
            "curated_lab_effect_id, ",
            "OVERRIDING SYSTEM VALUE ",
            "$15, ",
        ),
        None => ("", "", ""),
    };
    let sql = format!(
        "INSERT INTO drugref.curated_lab_effect \
         ({id_column}subject_moiety_uuid, subject_class_uuid, analyte_code, direction, role, \
          co_medication_moiety_uuid, co_medication_class_uuid, verdict, onset_min_days, \
          onset_max_days, method, question_uuid, source, reviewed_by, reviewed_against) \
         {overriding}VALUES ({id_value}$1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
         'DRUGREF', $13, $14) RETURNING curated_lab_effect_id"
    );
    let mut query = sqlx::query_scalar(&sql)
        .bind(subject_moiety)
        .bind(subject_class)
        .bind(values.analyte_code)
        .bind(values.direction.as_str())
        .bind(values.role.as_str())
        .bind(moiety)
        .bind(class)
        .bind(values.verdict.as_str())
        .bind(values.onset_min_days)
        .bind(values.onset_max_days)
        .bind(values.method)
        .bind(question_uuid)
        .bind(reviewed_by)
        .bind(reviewed_against);
    if let Some(id) = explicit_id {
        query = query.bind(id);
    }
    query
        .fetch_one(&mut **transaction)
        .await
        .map_err(|error| match &error {
            // 23514 = CHECK violation, 23503 = foreign-key violation (e.g. unknown co-medication).
            sqlx::Error::Database(db)
                if matches!(db.code().as_deref(), Some("23514" | "23503")) =>
            {
                AppError::bad_request(format!(
                    "{}: the ruling violates a database rule",
                    db.constraint().unwrap_or("database constraint")
                ))
            }
            _ => AppError::from(error),
        })
}

/// The live (unsuperseded) row on the ruling's natural key, if any: subject, analyte,
/// direction, role and co-medication, as the generated key columns spell them.
pub(crate) async fn live_ruling(
    transaction: &mut Transaction<'_, Postgres>,
    subject: RulingSubject,
    values: &RulingValues<'_>,
) -> Result<Option<LiveRow>, AppError> {
    let (subject_kind, subject_uuid) = subject.key();
    let (co_kind, co_uuid) = co_key(values.co_medication);
    Ok(sqlx::query_as(
        "SELECT curated_lab_effect_id, verdict, onset_min_days, onset_max_days, method, \
                question_uuid, reviewed_by, reviewed_against \
         FROM drugref.curated_lab_effect \
         WHERE superseded_by IS NULL AND subject_kind = $1 AND subject_uuid = $2 \
           AND analyte_code = $3 AND direction = $4 AND role = $5 \
           AND co_medication_kind = $6 AND co_medication_uuid = $7",
    )
    .bind(subject_kind)
    .bind(subject_uuid)
    .bind(values.analyte_code)
    .bind(values.direction.as_str())
    .bind(values.role.as_str())
    .bind(co_kind)
    .bind(co_uuid)
    .fetch_optional(&mut **transaction)
    .await?)
}

/// Refuse a withdrawal on a key with no ruling to take back: nothing is live on it, or
/// the live row is itself a withdrawal. Either would be a stray row to sign. The Python
/// writer refuses the same; unlike it, an identical repeat is refused here too (no
/// caller of the service re-runs a curation file).
pub(crate) fn refuse_empty_withdrawal(
    live: Option<&LiveRow>,
    verdict: LabEffectVerdict,
) -> Result<(), AppError> {
    let withdrawn = LabEffectVerdict::Withdrawn;
    if verdict == withdrawn && live.is_none_or(|l| l.verdict == withdrawn.as_str()) {
        return Err(AppError::bad_request(
            "nothing to withdraw: no ruling stands on this direction, role and co-medication",
        ));
    }
    Ok(())
}

/// Point the old live row at its replacement. A 409 (`STALE`) when it is no longer
/// live: someone else (e.g. the Python CLI) superseded it first.
pub(crate) async fn supersede(
    transaction: &mut Transaction<'_, Postgres>,
    old_id: i64,
    new_id: i64,
) -> Result<(), AppError> {
    let result = sqlx::query(
        "UPDATE drugref.curated_lab_effect SET superseded_by = $1 \
         WHERE curated_lab_effect_id = $2 AND superseded_by IS NULL",
    )
    .bind(new_id)
    .bind(old_id)
    .execute(&mut **transaction)
    .await?;
    if result.rows_affected() != 1 {
        return Err(AppError::stale(STALE));
    }
    Ok(())
}
