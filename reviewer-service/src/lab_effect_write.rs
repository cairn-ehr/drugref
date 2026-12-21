//! The drug lab-effect ruling write (#294 step 4) and its "no effect" preview (issue 321).
//!
//! `create` writes a ruling; `preview` runs exactly the same steps, reports which
//! (drug, direction) pairs the write would leave ruled out on all four roles (drugref's
//! only "no effect"), and rolls everything back. Both are one function, [`run`], so the
//! preview can never drift from the write it previews (design spec
//! 2026-12-19-drugref-class-no-effect-design.md, 5.2 and 5.3). The shared steps live in
//! `no_effect.rs`.

use std::collections::BTreeSet;

use reviewer_domain::{
    CoMedication, CreateLabEffectRulingRequest, LabEffectRecord, LabEffectVerdict, NoEffectPreview,
    ReviewKind,
};
use sqlx::PgPool;

use crate::{
    decision_targets::{commit_ruling, lock_target, resolve_question, run_deferred_checks},
    lab_effect_rows::{
        insert_ruling, live_ruling, refuse_empty_withdrawal, supersede, RulingSubject,
        RulingValues, STALE,
    },
    lab_effects::{label_release, load, load_in, parse_key},
    no_effect::{change, digest_of_pairs, guard, ruled_out_pairs, throwaway_id, Mode},
    AppError,
};

/// Append a ruling (or revise or withdraw the live one) atomically, then return the
/// refreshed record, read after commit (a failed read then is `recorded_not_reloaded`).
/// Idempotent: an identical live row is left alone.
///
/// Guarded (issue 321): if the write would give any drug "no effect", the request's
/// `expected_no_effect_digest` must be the digest [`preview`] returned for it, or the
/// write is refused with the `no_effect_changed` 409 and nothing is written.
pub async fn create(
    pool: &PgPool,
    input: &CreateLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<LabEffectRecord, AppError> {
    let mode = Mode::Write {
        expected_digest: input.expected_no_effect_digest.as_deref(),
    };
    match run(pool, input, reviewed_by, mode).await? {
        Outcome::Recorded(record) => Ok(record),
        Outcome::Previewed(_) => Err(AppError::internal("a write returned a preview")),
    }
}

/// Dry-run [`create`]: every check and step of the write, then a rollback. Returns which
/// pairs the write would give "no effect" (gains) or take it from (losses), with the
/// digest the write must send back. Writes nothing: no row, no revision number (the
/// identity sequence is never touched), no change to the live ruling. Fails where the
/// write would fail, with the same error.
pub async fn preview(
    pool: &PgPool,
    input: &CreateLabEffectRulingRequest,
    reviewed_by: &str,
) -> Result<NoEffectPreview, AppError> {
    match run(pool, input, reviewed_by, Mode::Preview).await? {
        Outcome::Previewed(shown) => Ok(shown),
        Outcome::Recorded(_) => Err(AppError::internal("a preview returned a record")),
    }
}

/// What [`run`] produced: a write returns the refreshed record, a preview its report.
enum Outcome {
    Recorded(LabEffectRecord),
    Previewed(NoEffectPreview),
}

/// The drug ruling write in either mode, one transaction (READ COMMITTED). Steps:
///
/// 1. Take the target lock; run every check (question, expected revision, withdrawal,
///    evidence); the idempotent comparison returns early (a preview says `unchanged`).
/// 2. Read which pairs of the one drug of the target key are ruled out on all four
///    roles now (`before`).
/// 3. Insert the ruling and supersede the live row. A preview's row takes a
///    [`throwaway_id`], so the identity sequence is never advanced.
/// 4. The mode-specific tail, in an order that differs on purpose:
///    - Write: run the deferred checks, THEN read the change, check it with [`guard`],
///      and commit; the refreshed record is read only after commit, off the lock
///      (#397). The deferred checks take `db/100`'s table-wide lock and wait for any
///      rival lab-effect write to commit, so the change read after them sees that rival.
///      Two overlapping writes on different targets (a class "no" and the drug's own,
///      which hold different target locks) therefore cannot both miss the fourth role:
///      the later one sees a gain its digest does not cover and is refused (spec 5.3).
///    - Preview: read the change FIRST, then run the deferred checks (so the preview
///      fails where the write would), then roll back. Checking last holds that lock only
///      for milliseconds, and a preview commits nothing a rival could miss.
async fn run(
    pool: &PgPool,
    input: &CreateLabEffectRulingRequest,
    reviewed_by: &str,
    mode: Mode<'_>,
) -> Result<Outcome, AppError> {
    let target = parse_key(&input.target_key)?;
    let mut transaction = pool.begin().await?;
    // 1. Serialise on the target and find the question.
    lock_target(&mut transaction, &input.target_key).await?;
    let question_uuid =
        resolve_question(&mut transaction, ReviewKind::LabEffect, &input.target_key).await?;
    // The live row on the natural key must be the one the form was loaded with.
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
    // Only a co-medication-free "no" can count toward "no effect" (db/103).
    let counts =
        input.verdict == LabEffectVerdict::DoesNotHold && input.co_medication == CoMedication::None;
    // Same compared fields as the Python `_COMPARED`: nothing to write.
    if let Some(l) = &live {
        if l.verdict == input.verdict.as_str()
            && l.onset_min_days == input.onset_min_days
            && l.onset_max_days == input.onset_max_days
            && l.method == input.method
            && l.question_uuid == Some(question_uuid)
            && l.reviewed_by == reviewed_by
            && l.reviewed_against == reviewed_against
        {
            return Ok(match mode {
                Mode::Write { .. } => {
                    Outcome::Recorded(load_in(&mut transaction, &input.target_key).await?)
                }
                Mode::Preview => Outcome::Previewed(NoEffectPreview {
                    counts,
                    unchanged: true,
                    standing: None,
                    gains: Vec::new(),
                    losses: Vec::new(),
                    digest: digest_of_pairs(&mut transaction, &BTreeSet::new()).await?,
                }),
            });
        }
    }
    // 2. The drug concerned, before the write.
    let drugs = [target.moiety_uuid];
    let before = ruled_out_pairs(&mut transaction, &drugs, &target.analyte_code).await?;
    // 3. Insert, then point the old live row at it.
    let explicit_id = match mode {
        Mode::Preview => Some(throwaway_id()),
        Mode::Write { .. } => None,
    };
    let new_id = insert_ruling(
        &mut transaction,
        subject,
        &values,
        Some(question_uuid),
        reviewed_by,
        &reviewed_against,
        explicit_id,
    )
    .await?;
    if let Some(l) = live {
        supersede(&mut transaction, l.curated_lab_effect_id, new_id).await?;
    }
    // 4. The order differs by mode; see this function's doc comment.
    let analyte = &target.analyte_code;
    match mode {
        Mode::Write { expected_digest } => {
            run_deferred_checks(&mut transaction, STALE).await?;
            let shown = change(
                &mut transaction,
                &before,
                &drugs,
                analyte,
                new_id,
                None,
                counts,
            )
            .await?;
            guard(&shown, expected_digest)?;
            commit_ruling(transaction, STALE).await?;
            // Read AFTER commit (#397), so `db/100`'s table-wide lock is already released
            // and no rival writer waits on this read. A failure here is after the ruling
            // is live, so it must say "recorded", never read as a refusal.
            let record = load(pool, &input.target_key)
                .await
                .map_err(|cause| AppError::recorded_not_reloaded(cause, new_id))?;
            Ok(Outcome::Recorded(record))
        }
        Mode::Preview => {
            let shown = change(
                &mut transaction,
                &before,
                &drugs,
                analyte,
                new_id,
                None,
                counts,
            )
            .await?;
            run_deferred_checks(&mut transaction, STALE).await?;
            transaction.rollback().await?;
            Ok(Outcome::Previewed(shown))
        }
    }
}

#[cfg(test)]
#[path = "lab_effect_write_tests.rs"]
mod tests;
