//! The one INSERT of a `curated_lab_effect` row, shared by the drug and class ruling
//! writes (#294), so both map database refusals to the same 400s.

use reviewer_domain::{
    CoMedication, CreateClassLabEffectRulingRequest, CreateLabEffectRulingRequest,
    LabEffectDirection, LabEffectRole, LabEffectVerdict,
};
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::AppError;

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

    /// The class request's ruled fields; `analyte_code` is the trimmed request code.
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
pub(crate) async fn insert_ruling(
    transaction: &mut Transaction<'_, Postgres>,
    subject: RulingSubject,
    values: &RulingValues<'_>,
    question_uuid: Option<Uuid>,
    reviewed_by: &str,
    reviewed_against: &str,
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
    sqlx::query_scalar(
        "INSERT INTO drugref.curated_lab_effect \
         (subject_moiety_uuid, subject_class_uuid, analyte_code, direction, role, \
          co_medication_moiety_uuid, co_medication_class_uuid, verdict, onset_min_days, \
          onset_max_days, method, question_uuid, source, reviewed_by, reviewed_against) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 'DRUGREF', $13, $14) \
         RETURNING curated_lab_effect_id",
    )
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
