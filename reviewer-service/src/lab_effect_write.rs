//! The drug lab-effect ruling write (#294 step 4), moved out of `lab_effects.rs`.

use reviewer_domain::{CreateLabEffectRulingRequest, LabEffectRecord, ReviewKind};
use sqlx::PgPool;

use crate::{
    decision_targets::{commit_ruling, lock_target, resolve_question},
    lab_effect_rows::{
        insert_ruling, live_ruling, refuse_empty_withdrawal, supersede, RulingSubject,
        RulingValues, STALE,
    },
    lab_effects::{label_release, load_in, parse_key},
    AppError,
};

/// Append a ruling (or revise or withdraw the live one) atomically, then return the
/// refreshed record. Idempotent: an identical live row is left alone.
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
    let subject = RulingSubject::Moiety(target.moiety_uuid);
    let values = RulingValues::of_drug(input, &target.analyte_code);
    let live = live_ruling(&mut transaction, subject, &values).await?;
    if live.as_ref().map(|l| l.curated_lab_effect_id) != input.expected_revision_id {
        return Err(AppError::stale(STALE));
    }
    // A withdrawal (db/096) takes a live ruling back; with none on the key it is refused.
    refuse_empty_withdrawal(live.as_ref(), input.verdict)?;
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
        subject,
        &values,
        Some(question_uuid),
        reviewed_by,
        &reviewed_against,
        None,
    )
    .await?;
    if let Some(l) = live {
        supersede(&mut transaction, l.curated_lab_effect_id, new_id).await?;
    }
    // 5. The refreshed record, read before commit so it shows the new row.
    let record = load_in(&mut transaction, &input.target_key).await?;
    commit_ruling(transaction, STALE).await?;
    Ok(record)
}
