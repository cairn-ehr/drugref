//! Class-subject lab-effect ruling write (#294): assert `holds` or `does_not_hold` (issue
//! 321) for a whole class and analyte, revise it, or take it back (`withdrawn`, db/095);
//! and its "no effect" preview.
//!
//! The steps follow the class-rulings spec §5.3 in order and mirror the drug write
//! `lab_effect_write::create` and the Python writer
//! `curation_lab_effect.record_lab_effect_ruling`. Class membership is rebuilt by every
//! ingest, so the member set is read ONCE, inside the write transaction after the target
//! lock, and the no-member refusal, the digest check, the citation, the reach snapshot
//! and the "drugs concerned" of the preview all come from that one array: the snapshot
//! can never differ from the membership the reviewer approved.
//!
//! `create_class` writes; `preview_class` runs exactly the same steps, reports which
//! (member, direction) pairs the write would leave ruled out on all four roles, and rolls
//! everything back. Both are one function, [`run`], as in `lab_effect_write.rs` (design
//! spec 2026-12-19-drugref-class-no-effect-design.md, 5.2, 5.3, 5.5, 5.6).

use std::collections::BTreeSet;

use axum::{extract::State, http::HeaderMap, http::StatusCode, Json};
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectTarget, CoMedication, CreateClassLabEffectRulingRequest,
    LabEffectVerdict, NoEffectPreview, ReviewKind, ReviewRecordQuery,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    authenticate_headers,
    class_lab_effects::{digest_of, load_class, load_class_in, members_of},
    decision_targets::{commit_ruling, lock_target, read_target_connection, run_deferred_checks},
    lab_effect_rows::{
        insert_ruling, live_ruling, refuse_empty_withdrawal, supersede, RulingSubject,
        RulingValues, STALE,
    },
    lab_effects::label_release_of,
    no_effect::{change, digest_of_pairs, guard, ruled_out_pairs, standing, throwaway_id, Mode},
    AppError, AppState,
};

/// No member has a reading to cite, and no live ruling's citation to carry over.
const NO_EVIDENCE: &str =
    "no member has a label reading on this analyte; a new class ruling needs evidence";

/// Append a class ruling (or revise or withdraw the live one) atomically, then return
/// the refreshed class record, read after commit (a failed read then is
/// `recorded_not_reloaded`, #397). Idempotent: an identical live row is left alone (for a
/// `does_not_hold`, only while its snapshot still equals the members; see [`run`]).
///
/// Guarded (issue 321): if the write would give any member "no effect", the request's
/// `expected_no_effect_digest` must be the digest [`preview_class`] returned for it, or
/// the write is refused with the `no_effect_changed` 409 and nothing is written.
///
/// The request is validated HERE (in [`run`]), not in the route, so no caller can skip it.
pub async fn create_class(
    pool: &PgPool,
    input: &CreateClassLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<ClassLabEffectRecord, AppError> {
    let mode = Mode::Write {
        expected_digest: input.expected_no_effect_digest.as_deref(),
    };
    match run(pool, input, reviewed_by, mode).await? {
        Outcome::Recorded(record) => Ok(*record),
        Outcome::Previewed(_) => Err(AppError::internal("a write returned a preview")),
    }
}

/// Dry-run [`create_class`]: every check and step of the write, the reach snapshot
/// included, then a rollback. Returns which members the write would give "no effect"
/// (gains) or take it from (losses), where the class stands after it, and the digest the
/// write must send back. Writes nothing: no ruling row, no reach row, no revision number
/// (the identity sequence is never touched). Fails where the write would, with the same
/// error. The request's `expected_no_effect_digest` is ignored.
pub async fn preview_class(
    pool: &PgPool,
    input: &CreateClassLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<NoEffectPreview, AppError> {
    match run(pool, input, reviewed_by, Mode::Preview).await? {
        Outcome::Previewed(shown) => Ok(shown),
        Outcome::Recorded(_) => Err(AppError::internal("a preview returned a record")),
    }
}

/// What [`run`] produced: a write returns the refreshed record, a preview its report.
/// The record is boxed: it is three times the preview's size (clippy `large_enum_variant`).
enum Outcome {
    Recorded(Box<ClassLabEffectRecord>),
    Previewed(NoEffectPreview),
}

/// The class ruling write in either mode, one transaction (READ COMMITTED), in the steps
/// numbered in the code. The drugs concerned are the class's current members,
/// read once in step 2: a class ruling covers at most them (`db/103`: snapshot AND
/// current member), so no other drug can gain or lose "no effect" by it.
///
/// Why the mode-specific tail (step 8) runs in a different order: see
/// `lab_effect_write::run`, whose reasons are the same. In short, a write runs the
/// deferred checks BEFORE its second coverage read, so it waits for any rival lab-effect
/// commit and sees it (two overlapping writes on different targets cannot both miss the
/// fourth role); a preview runs them AFTER, so it holds `db/100`'s table-wide lock only
/// for milliseconds, and it commits nothing a rival could miss.
async fn run(
    pool: &PgPool,
    input: &CreateClassLabEffectRulingRequest,
    reviewed_by: &str,
    mode: Mode<'_>,
) -> Result<Outcome, AppError> {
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
    // 2. A `holds` or a `does_not_hold` needs a class that reaches someone, with the
    //    members the reviewer saw. A `does_not_hold` takes the `holds` path on purpose:
    //    its reach snapshot decides whom it covers (`db/103`), so the reviewer must have
    //    seen exactly the members it will snapshot, and a "no" covering nobody is no
    //    ruling at all. A withdrawal skips both: taking a ruling back is always allowed.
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
    let analyte = &target.analyte_code;
    // Only a co-medication-free "no" can count toward "no effect" (db/103).
    let counts =
        input.verdict == LabEffectVerdict::DoesNotHold && input.co_medication == CoMedication::None;
    // 5. Same compared fields as the Python `_COMPARED` (a class cites no question): an
    //    identical live row means nothing to write.
    if let Some(l) = &live {
        if l.verdict == input.verdict.as_str()
            && l.onset_min_days == input.onset_min_days
            && l.onset_max_days == input.onset_max_days
            && l.method == input.method
            && l.question_uuid.is_none()
            && l.reviewed_by == reviewed_by
            && l.reviewed_against == reviewed_against
            && !extends(
                &mut transaction,
                input.verdict,
                l.curated_lab_effect_id,
                &members,
            )
            .await?
        {
            return Ok(match mode {
                Mode::Write { .. } => Outcome::Recorded(Box::new(
                    load_class_in(&mut transaction, target.class_uuid, Some(analyte)).await?,
                )),
                // Nothing is written, so no gain, no loss and the empty-gain digest; but
                // every class preview says where the class stands (owner ruling 1), and
                // with nothing written "after" is "now".
                Mode::Preview => Outcome::Previewed(NoEffectPreview {
                    counts,
                    unchanged: true,
                    standing: Some(standing(&mut transaction, target.class_uuid, analyte).await?),
                    gains: Vec::new(),
                    losses: Vec::new(),
                    digest: digest_of_pairs(&mut transaction, &BTreeSet::new()).await?,
                }),
            });
        }
    }
    // 6. The drugs concerned (the members), before the write.
    let before = ruled_out_pairs(&mut transaction, &members, analyte).await?;
    // 7. Insert, point the old live row at it, then snapshot who the new row reaches. A
    //    preview's row takes a throwaway id, so the identity sequence is never advanced;
    //    it writes the snapshot too, because the cover rule read in step 8 reads it.
    let explicit_id = match mode {
        Mode::Preview => Some(throwaway_id()),
        Mode::Write { .. } => None,
    };
    let new_id = insert_ruling(
        &mut transaction,
        subject,
        &values,
        None,
        reviewed_by,
        &reviewed_against,
        explicit_id,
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
    // 8. The order differs by mode; see this function's doc comment.
    let class = Some(target.class_uuid);
    match mode {
        Mode::Write { expected_digest } => {
            run_deferred_checks(&mut transaction, STALE).await?;
            let shown = change(
                &mut transaction,
                &before,
                &members,
                analyte,
                new_id,
                class,
                counts,
            )
            .await?;
            guard(&shown, expected_digest)?;
            commit_ruling(transaction, STALE).await?;
            // Read AFTER commit (#397): the class record reads reach and uncovered members
            // for the whole class (about 1.8 s for the largest), which must not hold
            // `db/100`'s table-wide lock. A failure here is after the ruling is live, so
            // it says "recorded", never reads as a refusal.
            let record = load_class(pool, target.class_uuid, Some(analyte))
                .await
                .map_err(|cause| AppError::recorded_not_reloaded(cause, new_id))?;
            Ok(Outcome::Recorded(Box::new(record)))
        }
        Mode::Preview => {
            let shown = change(
                &mut transaction,
                &before,
                &members,
                analyte,
                new_id,
                class,
                counts,
            )
            .await?;
            run_deferred_checks(&mut transaction, STALE).await?;
            transaction.rollback().await?;
            Ok(Outcome::Previewed(shown))
        }
    }
}

/// Whether an otherwise identical `does_not_hold` must still be written, to extend the
/// live ruling `live_id` to the class's current `members` (design spec 5.5, 5.6).
///
/// A class "no" covers only the members in its reach snapshot (`db/103`), so a member
/// that joined since is not covered. "Extend to current members" sends the same values
/// again; if the idempotent comparison ignored the snapshot, that would write nothing and
/// the joiner could never be covered. So for a `does_not_hold` the live row's snapshot
/// is compared with the members read in THIS transaction (the ones the new snapshot
/// would hold): if they differ, the ruling is written again. A live row with no snapshot
/// covers nobody, so it is extended too. A `holds` or a withdrawal is never extended:
/// what they reach does not depend on their snapshot. The Python writer does the same.
async fn extends(
    connection: &mut sqlx::PgConnection,
    verdict: LabEffectVerdict,
    live_id: i64,
    members: &[Uuid],
) -> Result<bool, AppError> {
    if verdict != LabEffectVerdict::DoesNotHold {
        return Ok(false);
    }
    let snapshot: Option<Vec<Uuid>> = sqlx::query_scalar(
        "SELECT ARRAY(SELECT unnest(members) ORDER BY 1) FROM drugref.curated_lab_effect_reach \
         WHERE curated_lab_effect_id = $1",
    )
    .bind(live_id)
    .fetch_optional(connection)
    .await?;
    // `members_of` returns the members sorted the same way (`ORDER BY moiety_uuid`).
    Ok(snapshot.as_deref() != Some(members))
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

/// `POST /v1/lab-effect-class-rulings/preview`: dry-run one authenticated reviewer's class
/// ruling and return which members it would give "no effect" (200 with a
/// `NoEffectPreview`). Writes nothing. Same authentication as the write route above, and
/// the same validation (inside [`preview_class`], as in [`create_class`]), so the preview
/// refuses exactly what the write refuses.
pub(crate) async fn preview_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateClassLabEffectRulingRequest>,
) -> Result<Json<NoEffectPreview>, AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    Ok(Json(
        preview_class(&state.pool, &input, &authenticated.reviewer.full_name).await?,
    ))
}

#[cfg(test)]
#[path = "class_no_effect_tests.rs"]
mod no_effect_tests;
