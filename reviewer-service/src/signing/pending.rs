//! The "needs a signature" list (`GET /v1/review-signatures/pending`): every live GUI
//! ruling no verifying, registry-unobjected signature confirms. Moved out of
//! `signing.rs` (~500-line cap) and reworked when #299 option 2 made it verify signatures.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use reviewer_domain::{PendingReviewSignature, PendingSignatureReason, ReviewKind};
use sqlx::{FromRow, PgPool};

use super::verification;
use crate::{class_lab_effect_signing, error::AppError, lab_effect_signing};

/// One live curated revision with its registry counts, before the verification filter.
#[derive(FromRow)]
struct PendingSignatureRow {
    kind: String,
    target_key: String,
    revision_id: i64,
    subject_name: String,
    object_name: String,
    decision: String,
    reviewed_by: String,
    reviewed_at: DateTime<Utc>,
    signature_count: i64,
    /// Registry-unobjected signatures: above zero, the registry reads `signed`.
    unobjected_count: i64,
}

impl TryFrom<PendingSignatureRow> for PendingReviewSignature {
    type Error = AppError;

    /// Parse the database union's closed review-kind vocabulary.
    fn try_from(row: PendingSignatureRow) -> Result<Self, Self::Error> {
        let kind = match row.kind.as_str() {
            "interaction_rule" => ReviewKind::InteractionRule,
            "condition_contradiction" => ReviewKind::ConditionContradiction,
            "lab_effect" => ReviewKind::LabEffect,
            "class_lab_effect" => ReviewKind::ClassLabEffect,
            value => return Err(AppError::internal(format!("unknown pending kind {value}"))),
        };
        Ok(Self {
            kind,
            target_key: row.target_key,
            revision_id: row.revision_id,
            subject_name: row.subject_name,
            object_name: row.object_name,
            decision: row.decision,
            reviewed_by: row.reviewed_by,
            reviewed_at: row.reviewed_at.to_rfc3339(),
            // `pending` keeps a registry-`signed` row only when no signature verified.
            pending_reason: if row.unobjected_count > 0 {
                PendingSignatureReason::BadSignature
            } else if row.signature_count == 0 {
                PendingSignatureReason::Unsigned
            } else {
                PendingSignatureReason::NeedsCounterSignature
            },
            objected_signature_count: row.signature_count - row.unobjected_count,
        })
    }
}

/// The signature target kind (and ruling table) behind a pending row's review kind.
fn ruling_target_kind(kind: ReviewKind) -> &'static str {
    match kind {
        ReviewKind::InteractionRule => "curated_interaction",
        ReviewKind::ConditionContradiction => "curated_condition",
        // Drug and class lab-effect rulings share one table.
        ReviewKind::LabEffect | ReviewKind::ClassLabEffect => "curated_lab_effect",
    }
}

/// Return every live GUI revision with no signature that is both registry-unobjected
/// and VERIFIES over its current content (#299): unsigned ones, those whose every
/// signature the registry objects to, and registry-`signed` ones no signature confirms
/// (`bad_signature`). One snapshot, so a ruling signed between the reads is not briefly
/// listed as bad.
pub async fn pending(pool: &PgPool) -> Result<Vec<PendingReviewSignature>, AppError> {
    let mut snapshot = verification::read_snapshot(pool).await?;
    // Every live revision with its registry counts; the filter follows the check.
    let rows = sqlx::query_as::<_, PendingSignatureRow>(&format!(
        "SELECT 'interaction_rule'::text AS kind, q.gap_key AS target_key, \
                c.curated_interaction_id AS revision_id, m.display_name AS subject_name, \
                k.class_name AS object_name, \
                CASE WHEN c.applies THEN 'applies' ELSE 'does_not_apply' END AS decision, \
                c.reviewed_by, c.reviewed_at, COALESCE(status.signature_count, 0) AS signature_count, \
                COALESCE(status.unobjected_count, 0) AS unobjected_count \
         FROM drugref.curated_interaction c \
         JOIN drugref.open_question q ON q.question_uuid = c.question_uuid \
         JOIN drugref.substance_moiety m ON m.moiety_uuid = c.subject_moiety_uuid \
         JOIN drugref.substance_class k ON k.class_uuid = c.object_class_uuid \
         LEFT JOIN drugref.curated_signature_status status \
           ON status.target_kind = 'curated_interaction' \
          AND status.target_id = c.curated_interaction_id \
         WHERE c.superseded_by IS NULL \
         UNION ALL \
         SELECT 'condition_contradiction'::text, q.gap_key, c.curated_condition_id, \
                m.display_name, d.name, c.ruling, c.reviewed_by, c.reviewed_at, \
                COALESCE(status.signature_count, 0), COALESCE(status.unobjected_count, 0) \
         FROM drugref.curated_condition c \
         JOIN drugref.open_question q ON q.question_uuid = c.question_uuid \
         JOIN drugref.substance_moiety m ON m.moiety_uuid = c.subject_moiety_uuid \
         JOIN drugref.condition d ON d.condition_uuid = c.object_condition_uuid \
         LEFT JOIN drugref.curated_signature_status status \
           ON status.target_kind = 'curated_condition' \
          AND status.target_id = c.curated_condition_id \
         WHERE c.superseded_by IS NULL \
         UNION ALL {} UNION ALL {} ORDER BY reviewed_at DESC, revision_id DESC",
        lab_effect_signing::PENDING_LAB_EFFECT_SQL,
        class_lab_effect_signing::PENDING_CLASS_LAB_EFFECT_SQL
    ))
    .fetch_all(&mut *snapshot)
    .await?;
    // Parsed first, so an unknown kind fails loudly instead of being filtered away.
    let items =
        (rows.into_iter().map(PendingReviewSignature::try_from)).collect::<Result<Vec<_>, _>>()?;
    // A `bad_signature` reason is a registry-`signed` row: the ones to verify.
    let registry_signed =
        |item: &PendingReviewSignature| item.pending_reason == PendingSignatureReason::BadSignature;
    let mut verified = HashSet::new();
    for target_kind in [
        "curated_interaction",
        "curated_condition",
        "curated_lab_effect",
    ] {
        let signed: Vec<i64> = (items.iter())
            .filter(|item| registry_signed(item) && ruling_target_kind(item.kind) == target_kind)
            .map(|item| item.revision_id)
            .collect();
        for revision_id in verification::confirmed(&mut snapshot, target_kind, &signed).await? {
            verified.insert((target_kind, revision_id));
        }
    }
    snapshot.commit().await?;
    Ok((items.into_iter())
        .filter(|item| {
            !registry_signed(item)
                || !verified.contains(&(ruling_target_kind(item.kind), item.revision_id))
        })
        .collect())
}
