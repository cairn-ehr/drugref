//! Class-subject lab-effect ruling write (#294): assert `holds` for a whole class and
//! analyte, revise it, or take it back (`withdrawn`, db/095).
//!
//! The steps follow spec §5.3 in order and mirror the drug write `lab_effects::create`
//! and the Python writer `curation_lab_effect.record_lab_effect_ruling`. Class
//! membership is rebuilt by every ingest, so everything about the members (do they
//! exist, the digest the reviewer saw, the citation, the reach snapshot) is read inside
//! the write transaction, after the target lock.

use axum::{extract::State, http::HeaderMap, http::StatusCode, Json};
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectTarget, CreateClassLabEffectRulingRequest, LabEffectVerdict,
};
use sqlx::PgPool;

use crate::{
    authenticate_headers,
    class_lab_effects::{class_label_release, load_class_in, reach_digest},
    decision_targets::lock_target,
    lab_effect_rows::{insert_ruling, RulingSubject, RulingValues},
    lab_effects::{co_key, LiveRow},
    AppError, AppState,
};

/// The drug path's stale-form message, shared by the class path (constraints: verbatim).
const STALE: &str = "ruling changed since this form was loaded; reload the record";

/// Append a class ruling (or revise or withdraw the live one) atomically, then return
/// the refreshed class record. Idempotent: an identical live row is left alone.
pub async fn create_class(
    pool: &PgPool,
    input: &CreateClassLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<ClassLabEffectRecord, AppError> {
    let target = ClassLabEffectTarget {
        class_uuid: input.class_uuid,
        analyte_code: input.analyte_code.trim().to_string(),
    };
    let mut transaction = pool.begin().await?;
    // 1. Serialise on the class key (`LABCLASS:<class>:<analyte>`).
    lock_target(&mut transaction, &target.target_key()).await?;
    // 2. A `holds` needs a class that reaches someone, with the members the reviewer saw.
    //    A withdrawal skips both: taking a ruling back is always allowed.
    if input.verdict != LabEffectVerdict::Withdrawn {
        let reaches_no_drug: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM drugref.lab_effect_class_member \
             WHERE class_uuid = $1)",
        )
        .bind(target.class_uuid)
        .fetch_one(&mut *transaction)
        .await?;
        if reaches_no_drug {
            return Err(AppError::bad_request(format!(
                "class {} reaches no drug (lab_effect_class_member): rule on its members instead",
                target.class_uuid
            )));
        }
        let digest = reach_digest(&mut transaction, target.class_uuid).await?;
        if input.expected_reach_digest.as_deref() != Some(digest.as_str()) {
            return Err(AppError::conflict(
                "the class's members changed since this record was loaded; reload it",
            ));
        }
    }
    // 3. The live row on the natural key must be the one the form was loaded with.
    let (co_kind, co_uuid) = co_key(input.co_medication);
    let live: Option<LiveRow> = sqlx::query_as(
        "SELECT curated_lab_effect_id, verdict, onset_min_days, onset_max_days, method, \
                question_uuid, reviewed_by, reviewed_against \
         FROM drugref.curated_lab_effect \
         WHERE superseded_by IS NULL AND subject_kind = 'class' AND subject_uuid = $1 \
           AND analyte_code = $2 AND direction = $3 AND role = $4 \
           AND co_medication_kind = $5 AND co_medication_uuid = $6",
    )
    .bind(target.class_uuid)
    .bind(&target.analyte_code)
    .bind(input.direction.as_str())
    .bind(input.role.as_str())
    .bind(co_kind)
    .bind(co_uuid)
    .fetch_optional(&mut *transaction)
    .await?;
    if live.as_ref().map(|l| l.curated_lab_effect_id) != input.expected_revision_id {
        return Err(AppError::conflict(STALE));
    }
    // 4. The releases behind the members' readings; failing that, the live row's.
    let reviewed_against = match class_label_release(&mut transaction, &target).await? {
        Some(value) => value,
        None => live
            .as_ref()
            .map(|l| l.reviewed_against.clone())
            .ok_or_else(|| {
                AppError::conflict(
                    "no member has a label reading on this analyte; a new class ruling needs evidence",
                )
            })?,
    };
    // 5. Same compared fields as the Python `_COMPARED` (a class cites no question).
    if let Some(l) = &live {
        if l.verdict == input.verdict.as_str()
            && l.onset_min_days == input.onset_min_days
            && l.onset_max_days == input.onset_max_days
            && l.method == input.method
            && l.question_uuid.is_none()
            && l.reviewed_by == reviewed_by
            && l.reviewed_against == reviewed_against
        {
            return load_class_in(&mut transaction, &target).await;
        }
    }
    // 6. Insert, point the old live row at it, then snapshot who the new row reaches.
    let new_id = insert_ruling(
        &mut transaction,
        RulingSubject::Class(target.class_uuid),
        &RulingValues::of_class(input, &target.analyte_code),
        None,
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
            return Err(AppError::conflict(STALE));
        }
    }
    // `curation_lab_effect.snapshot_reach`'s SQL, verbatim: one row per class ruling,
    // a withdrawal included (the replay expects one), empty if the class reaches no one.
    sqlx::query(
        "INSERT INTO drugref.curated_lab_effect_reach \
         (curated_lab_effect_id, members, captured) \
         SELECT r.curated_lab_effect_id, \
         COALESCE((SELECT array_agg(m.moiety_uuid ORDER BY m.moiety_uuid) \
                   FROM drugref.lab_effect_class_member m \
                   WHERE m.class_uuid = r.subject_class_uuid), '{}'), 'at_ruling' \
         FROM drugref.curated_lab_effect r \
         WHERE r.curated_lab_effect_id = $1 AND r.subject_class_uuid IS NOT NULL \
         RETURNING members",
    )
    .bind(new_id)
    .execute(&mut *transaction)
    .await?;
    // 7. The refreshed record, read before commit so it shows the new row.
    let record = load_class_in(&mut transaction, &target).await?;
    transaction.commit().await?;
    Ok(record)
}

/// `POST /v1/lab-effect-class-rulings`: one authenticated reviewer's class ruling.
pub(crate) async fn create_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateClassLabEffectRulingRequest>,
) -> Result<(StatusCode, Json<ClassLabEffectRecord>), AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let input = input
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    let record = create_class(&state.pool, &input, &authenticated.reviewer.full_name).await?;
    Ok((StatusCode::CREATED, Json(record)))
}
