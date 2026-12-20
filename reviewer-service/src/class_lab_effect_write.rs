//! Class-subject lab-effect ruling write (#294): assert `holds` for a whole class and
//! analyte, revise it, or take it back (`withdrawn`, db/095).
//!
//! The steps follow spec §5.3 in order and mirror the drug write `lab_effects::create`
//! and the Python writer `curation_lab_effect.record_lab_effect_ruling`. Class
//! membership is rebuilt by every ingest, so the member set is read ONCE, inside the
//! write transaction after the target lock, and the no-member refusal, the digest
//! check, the citation and the reach snapshot all come from that one array: the
//! snapshot can never differ from the membership the reviewer approved.

use axum::{extract::State, http::HeaderMap, http::StatusCode, Json};
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectTarget, CreateClassLabEffectRulingRequest,
    LabEffectVerdict, ReviewKind, ReviewRecordQuery,
};
use sqlx::PgPool;

use crate::{
    authenticate_headers,
    class_lab_effects::{digest_of, load_class_in, members_of},
    decision_targets::{commit_ruling, lock_target, read_target_connection},
    lab_effect_rows::{
        insert_ruling, live_ruling, refuse_empty_withdrawal, supersede, RulingSubject,
        RulingValues, STALE,
    },
    lab_effects::label_release_of,
    AppError, AppState,
};

/// No member has a reading to cite, and no live ruling's citation to carry over.
const NO_EVIDENCE: &str =
    "no member has a label reading on this analyte; a new class ruling needs evidence";

/// Append a class ruling (or revise or withdraw the live one) atomically, then return
/// the refreshed class record. Idempotent: an identical live row is left alone.
///
/// The request is validated HERE, not in the route, so no caller can skip it: the
/// database allows a class `does_not_hold` (the Python CLI writes one), and everything
/// below treats any verdict but `withdrawn` as a `holds`.
pub async fn create_class(
    pool: &PgPool,
    input: &CreateClassLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<ClassLabEffectRecord, AppError> {
    let input = &input
        .clone()
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    let target = ClassLabEffectTarget {
        class_uuid: input.class_uuid,
        analyte_code: input.analyte_code.clone(), // `validate()` checked its shape
    };
    let mut transaction = pool.begin().await?;
    // 1. Serialise on the class key (`LABCLASS:<class>:<analyte>`), then 404 an unknown
    //    class or analyte, which the checks below would misreport.
    let query = ReviewRecordQuery {
        kind: ReviewKind::ClassLabEffect,
        target_key: target.target_key(),
    };
    lock_target(&mut transaction, &query.target_key).await?;
    read_target_connection(&mut transaction, &query).await?;
    // 2. A `holds` needs a class that reaches someone, with the members the reviewer saw.
    //    A withdrawal skips both: taking a ruling back is always allowed.
    let members = members_of(&mut transaction, target.class_uuid).await?;
    if input.verdict != LabEffectVerdict::Withdrawn {
        if members.is_empty() {
            return Err(AppError::bad_request(format!(
                "class {} reaches no drug (lab_effect_class_member): rule on its members instead",
                target.class_uuid
            )));
        }
        let digest = digest_of(&mut transaction, &members).await?;
        if input.expected_reach_digest.as_deref() != Some(digest.as_str()) {
            return Err(AppError::stale(
                "the class's members changed since this record was loaded; reload it",
            ));
        }
    }
    // 3. The live row on the natural key must be the one the form was loaded with.
    let subject = RulingSubject::Class(target.class_uuid);
    let values = RulingValues::of_class(input, &target.analyte_code);
    let live = live_ruling(&mut transaction, subject, &values).await?;
    if live.as_ref().map(|l| l.curated_lab_effect_id) != input.expected_revision_id {
        return Err(AppError::stale(STALE));
    }
    refuse_empty_withdrawal(live.as_ref(), input.verdict)?;
    // 4. The releases behind the members' readings; failing that, the live row's.
    let reviewed_against =
        match label_release_of(&mut transaction, &members, &target.analyte_code).await? {
            Some(value) => value,
            None => live
                .as_ref()
                .map(|l| l.reviewed_against.clone())
                .ok_or_else(|| AppError::conflict(NO_EVIDENCE))?,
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
            return load_class_in(
                &mut transaction,
                target.class_uuid,
                Some(&target.analyte_code),
            )
            .await;
        }
    }
    // 6. Insert, point the old live row at it, then snapshot who the new row reaches.
    let new_id = insert_ruling(
        &mut transaction,
        subject,
        &values,
        None,
        reviewed_by,
        &reviewed_against,
        None,
    )
    .await?;
    if let Some(l) = live {
        supersede(&mut transaction, l.curated_lab_effect_id, new_id).await?;
    }
    // This is Python `snapshot_reach`'s result (the sorted members, `at_ruling`), from the
    // array read once above, so the snapshot equals what the digest check approved. One
    // row per class ruling, a withdrawal included (the replay expects one).
    sqlx::query(
        "INSERT INTO drugref.curated_lab_effect_reach \
         (curated_lab_effect_id, members, captured) VALUES ($1, $2, 'at_ruling')",
    )
    .bind(new_id)
    .bind(&members)
    .execute(&mut *transaction)
    .await?;
    // 7. The refreshed record, read before commit so it shows the new row.
    let record = load_class_in(
        &mut transaction,
        target.class_uuid,
        Some(&target.analyte_code),
    )
    .await?;
    commit_ruling(transaction, STALE).await?;
    Ok(record)
}

/// `POST /v1/lab-effect-class-rulings`: one authenticated reviewer's class ruling.
pub(crate) async fn create_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateClassLabEffectRulingRequest>,
) -> Result<(StatusCode, Json<ClassLabEffectRecord>), AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let record = create_class(&state.pool, &input, &authenticated.reviewer.full_name).await?;
    Ok((StatusCode::CREATED, Json(record)))
}
