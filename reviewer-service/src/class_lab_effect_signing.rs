//! Signing class-subject lab-effect rulings (#294) under the same `curated_lab_effect/v2`
//! context as drug rulings. For a class ruling that version's `reach_members_sha256`
//! is set: the signature covers the member snapshot written beside the ruling (issue 394).
//!
//! Here are the two things that differ from the drug arm in `lab_effect_signing`: the
//! `signing::pending` worklist arm and the row read, both keyed
//! by class (`LABCLASS:<class>:<analyte>`) instead of drug. A class ruling answers no
//! worklist question, so neither joins `open_question`. The row is rendered by the drug
//! arm's subject-agnostic `lab_effect_payload_fields`, so both encode identically.

use reviewer_domain::{CanonicalField, ClassLabEffectTarget};
use sqlx::PgConnection;

use crate::{
    error::AppError,
    lab_effect_signing::{lab_effect_payload_fields, LabEffectPayloadRow, PAYLOAD_COLUMNS},
};

/// The `signing::pending` arm for every live class ruling (a withdrawal included: it
/// reads `withdrawn · role · direction`) with its registry counts, filtered after
/// verifying. Columns match the other arms; it carries no `UNION ALL` or `ORDER BY`.
pub(crate) const PENDING_CLASS_LAB_EFFECT_SQL: &str = "\
    SELECT 'class_lab_effect'::text, \
           'LABCLASS:' || c.subject_class_uuid || ':' || c.analyte_code, \
           c.curated_lab_effect_id, k.class_name, a.display_name, \
           c.verdict || ' · ' || c.role || ' · ' || c.direction, \
           c.reviewed_by, c.reviewed_at, COALESCE(status.signature_count, 0), \
           COALESCE(status.unobjected_count, 0) \
    FROM drugref.curated_lab_effect c \
    JOIN drugref.substance_class k ON k.class_uuid = c.subject_class_uuid \
    JOIN drugref.lab_analyte a ON a.analyte_code = c.analyte_code \
    LEFT JOIN drugref.curated_signature_status status \
      ON status.target_kind = 'curated_lab_effect' \
     AND status.target_id = c.curated_lab_effect_id \
    WHERE c.superseded_by IS NULL AND c.subject_kind = 'class'";

/// Read and render one CURRENT class ruling on the key's class and analyte. A
/// superseded revision, a drug ruling, or another key's row is a 409, as in the drug arm.
pub(crate) async fn class_lab_effect_fields(
    connection: &mut PgConnection,
    revision_id: i64,
    target: &ClassLabEffectTarget,
    fingerprint: &str,
    signed_at: &str,
) -> Result<Vec<CanonicalField>, AppError> {
    let row = sqlx::query_as::<_, LabEffectPayloadRow>(&format!(
        "SELECT {PAYLOAD_COLUMNS} FROM drugref.curated_lab_effect_payload c \
         WHERE curated_lab_effect_id = $1 AND subject_class_uuid = $2 \
           AND analyte_code = $3 AND superseded_by IS NULL"
    ))
    .bind(revision_id)
    .bind(target.class_uuid)
    .bind(&target.analyte_code)
    .fetch_optional(connection)
    .await?
    .ok_or_else(|| AppError::conflict("only the current lab-effect ruling may be signed"))?;
    Ok(lab_effect_payload_fields(&row, fingerprint, signed_at))
}
