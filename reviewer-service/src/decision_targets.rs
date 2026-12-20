//! Canonical target parsing, locking, question resolution, and release provenance.

use reviewer_domain::{ClassLabEffectTarget, LabEffectTarget, ReviewKind, ReviewRecordQuery};
use sqlx::{postgres::PgDatabaseError, PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::AppError;

const DECISION_LOCK_NAMESPACE: &str = "drugref reviewer decision";

/// The refusal a lab-effect target gets on the decision endpoints: lab effects have
/// their own write routes, one per subject.
pub(super) const LAB_EFFECT_ROUTES: &str = "lab effects are ruled through \
     /v1/lab-effect-rulings (a drug) or /v1/lab-effect-class-rulings (a class)";

/// Parsed natural key carried by a canonical queue target.
pub(super) enum ReviewTarget {
    /// Moiety-to-class interaction rule.
    Interaction {
        subject_uuid: Uuid,
        object_uuid: Uuid,
        relationship: String,
    },
    /// Moiety-to-condition contradiction.
    Condition {
        subject_uuid: Uuid,
        object_uuid: Uuid,
    },
    /// Drug-and-analyte lab-effect claim.
    LabEffect {
        moiety_uuid: Uuid,
        analyte_code: String,
    },
    /// Class-and-analyte lab-effect ruling (no worklist question behind it).
    ClassLabEffect {
        class_uuid: Uuid,
        analyte_code: String,
    },
}

/// Resolve a target on a caller-owned connection or locked transaction.
pub(super) async fn read_target_connection(
    connection: &mut PgConnection,
    query: &ReviewRecordQuery,
) -> Result<ReviewTarget, AppError> {
    let target = parse_target(query.kind, &query.target_key)?;
    // A class ruling answers no worklist question: its class and analyte only have to exist.
    let found: bool = if let ReviewTarget::ClassLabEffect {
        class_uuid,
        analyte_code,
    } = &target
    {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM drugref.substance_class WHERE class_uuid = $1) \
                AND EXISTS (SELECT 1 FROM drugref.lab_analyte WHERE analyte_code = $2)",
        )
        .bind(class_uuid)
        .bind(analyte_code)
        .fetch_one(connection)
        .await?
    } else {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM drugref.open_question \
             WHERE gap_kind = $1 AND gap_key = $2)",
        )
        .bind(gap_kind(query.kind))
        .bind(&query.target_key)
        .fetch_one(connection)
        .await?
    };
    if !found {
        return Err(AppError::not_found("review target is not registered"));
    }
    Ok(target)
}

/// Parse UUIDs and the relationship from the frozen registry key.
pub(super) fn parse_target(kind: ReviewKind, key: &str) -> Result<ReviewTarget, AppError> {
    if kind == ReviewKind::LabEffect {
        let target = LabEffectTarget::parse_target_key(key)
            .map_err(|_| AppError::bad_request("targetKey is not canonical"))?;
        return Ok(ReviewTarget::LabEffect {
            moiety_uuid: target.moiety_uuid,
            analyte_code: target.analyte_code,
        });
    }
    if kind == ReviewKind::ClassLabEffect {
        let target = ClassLabEffectTarget::parse_target_key(key)
            .map_err(|_| AppError::bad_request("targetKey is not canonical"))?;
        return Ok(ReviewTarget::ClassLabEffect {
            class_uuid: target.class_uuid,
            analyte_code: target.analyte_code,
        });
    }
    let body = key
        .strip_prefix("MOIETY:")
        .ok_or_else(|| AppError::bad_request("targetKey is not canonical"))?;
    match kind {
        ReviewKind::InteractionRule => {
            let (subject, remainder) = body
                .split_once("/CLASS:")
                .ok_or_else(|| AppError::bad_request("targetKey is not canonical"))?;
            let (object, relationship) = remainder
                .split_once("/CI_AXIS:")
                .ok_or_else(|| AppError::bad_request("targetKey is not canonical"))?;
            if relationship.is_empty() {
                return Err(AppError::bad_request("targetKey is not canonical"));
            }
            Ok(ReviewTarget::Interaction {
                subject_uuid: parse_uuid(subject)?,
                object_uuid: parse_uuid(object)?,
                relationship: relationship.into(),
            })
        }
        ReviewKind::ConditionContradiction => {
            let (subject, object) = body
                .split_once("/CONDITION:")
                .ok_or_else(|| AppError::bad_request("targetKey is not canonical"))?;
            Ok(ReviewTarget::Condition {
                subject_uuid: parse_uuid(subject)?,
                object_uuid: parse_uuid(object)?,
            })
        }
        ReviewKind::LabEffect | ReviewKind::ClassLabEffect => {
            Err(AppError::bad_request("targetKey is not canonical"))
        }
    }
}

/// Parse one canonical UUID component without exposing database errors.
fn parse_uuid(value: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(value).map_err(|_| AppError::bad_request("targetKey is not canonical"))
}

/// Serialize concurrent writes to one canonical target within PostgreSQL.
pub(super) async fn lock_target(
    transaction: &mut Transaction<'_, Postgres>,
    target_key: &str,
) -> Result<(), AppError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1), hashtext($2))")
        .bind(DECISION_LOCK_NAMESPACE)
        .bind(target_key)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

/// Commit a ruling write, turning a lost race into the stale-form 409 with `stale` as
/// its text (#322); see [`single_live_refusal`] for which failures count as one.
pub(super) async fn commit_ruling(
    transaction: Transaction<'_, Postgres>,
    stale: &str,
) -> Result<(), AppError> {
    transaction
        .commit()
        .await
        .map_err(|error| single_live_refusal(error, stale))
}

/// Run the commit-time (deferred) checks now, inside the open transaction, with the same
/// mapping as [`commit_ruling`]: a single-live refusal is the stale-form 409, anything
/// else a 500.
///
/// The "no effect" dry run (issue 321) needs this. A preview is rolled back, never
/// committed, so without it a preview of a write that would break single-live would
/// succeed where the write fails. A guarded write runs it BEFORE its second coverage
/// read: the check takes `db/100`'s table-wide lock and waits for any rival's COMMIT, so
/// that read sees the rival's ruling (design spec 5.3). The caller holds the write's
/// transaction under READ COMMITTED (the check refuses to run above it). From here on its
/// constraints stay IMMEDIATE: a later write in the transaction is checked at once, as
/// its statement runs, instead of at COMMIT.
pub(super) async fn run_deferred_checks(
    transaction: &mut Transaction<'_, Postgres>,
    stale: &str,
) -> Result<(), AppError> {
    sqlx::query("SET CONSTRAINTS ALL IMMEDIATE")
        .execute(&mut **transaction)
        .await
        .map_err(|error| single_live_refusal(error, stale))?;
    Ok(())
}

/// Map an error from the deferred checks (at COMMIT or at `SET CONSTRAINTS ALL
/// IMMEDIATE`): the single-live refusal becomes the stale-form 409, every other error a
/// 500. The ONE copy of this mapping, shared by [`commit_ruling`] and
/// [`run_deferred_checks`].
///
/// `lock_target` only serialises this service's own writes. The Python CLI takes no such
/// lock, so on a key with no live row both can insert, and the database's deferred
/// single-live trigger then refuses the second COMMIT. That trigger raises a plain
/// `P0001` with no constraint name, and other deferred triggers may raise one too, so it
/// is recognised by its function's name in the error's context, never by its message.
/// The code must be `P0001` as well: since `db/100` the check first waits for a rival's
/// COMMIT, and a timeout or deadlock in that wait carries the same context but refuses
/// nothing, so it stays a 500. So does the check's refusal to run above READ COMMITTED,
/// which `db/100` raises as `25000`.
/// The same function also refuses a NULL key column (a schema bug no current table can
/// hit), so the refusal is logged: a 409 that keeps recurring can then be diagnosed.
fn single_live_refusal(error: sqlx::Error, stale: &str) -> AppError {
    let lost_race = error
        .as_database_error()
        .and_then(|detail| detail.try_downcast_ref::<PgDatabaseError>())
        .filter(|detail| detail.code() == "P0001")
        .and_then(PgDatabaseError::r#where)
        .is_some_and(|context| context.contains("forbid_multiple_live_assertions"));
    if lost_race {
        tracing::warn!(error = %error, "ruling commit refused by the single-live check");
        AppError::stale(stale)
    } else {
        error.into()
    }
}

/// Resolve the service-owned question UUID inside the write transaction.
pub(super) async fn resolve_question(
    transaction: &mut Transaction<'_, Postgres>,
    kind: ReviewKind,
    target_key: &str,
) -> Result<Uuid, AppError> {
    let gap_kind = required_gap_kind(kind)?;
    sqlx::query_scalar(
        "SELECT question_uuid FROM drugref.open_question WHERE gap_kind = $1 AND gap_key = $2",
    )
    .bind(gap_kind)
    .bind(target_key)
    .fetch_optional(&mut **transaction)
    .await?
    .ok_or_else(|| AppError::not_found("review target is not registered"))
}

/// Return the open-question vocabulary associated with a GUI review kind; `None` for a
/// class lab-effect ruling, which no worklist question asks for. The ONLY copy of this
/// mapping (#312): a new `ReviewKind`'s `gap_kind` is added here and nowhere else.
fn gap_kind(kind: ReviewKind) -> Option<&'static str> {
    match kind {
        ReviewKind::InteractionRule => Some("uncurated_interaction_rule"),
        ReviewKind::ConditionContradiction => Some("uncurated_condition_contradiction"),
        ReviewKind::LabEffect => Some("unconfirmed_label_lab_effect"),
        ReviewKind::ClassLabEffect => None,
    }
}

/// Like [`gap_kind`], for a caller that must name a worklist question: a class lab-effect
/// ruling has none, so it is refused with 400 rather than looked up as NULL.
pub(crate) fn required_gap_kind(kind: ReviewKind) -> Result<&'static str, AppError> {
    gap_kind(kind)
        .ok_or_else(|| AppError::bad_request("class lab-effect rulings carry no worklist question"))
}

/// Derive the release snapshot from the candidate projection, never from the client.
pub(super) async fn reviewed_against(
    transaction: &mut Transaction<'_, Postgres>,
    target: &ReviewTarget,
) -> Result<Option<String>, AppError> {
    match target {
        ReviewTarget::Interaction {
            subject_uuid,
            object_uuid,
            relationship,
        } => Ok(sqlx::query_scalar(
            "SELECT string_agg(DISTINCT r.upstream_release, ' / ' ORDER BY r.upstream_release) \
             FROM drugref.class_contraindication c JOIN drugref.ingest_run r \
               ON r.ingest_run_id = c.ingest_run \
             WHERE c.subject_moiety_uuid = $1 AND c.object_class_uuid = $2 \
               AND c.relationship = $3",
        )
        .bind(subject_uuid)
        .bind(object_uuid)
        .bind(relationship)
        .fetch_one(&mut **transaction)
        .await?),
        ReviewTarget::Condition {
            subject_uuid,
            object_uuid,
        } => Ok(sqlx::query_scalar(
            "SELECT string_agg(DISTINCT r.upstream_release, ' / ' ORDER BY r.upstream_release) \
             FROM (SELECT ingest_run FROM drugref.moiety_condition_contraindication \
                   WHERE subject_moiety_uuid = $1 AND object_condition_uuid = $2 \
                   UNION SELECT ingest_run FROM drugref.moiety_condition_indication \
                   WHERE subject_moiety_uuid = $1 AND object_condition_uuid = $2) candidate \
             JOIN drugref.ingest_run r ON r.ingest_run_id = candidate.ingest_run",
        )
        .bind(subject_uuid)
        .bind(object_uuid)
        .fetch_one(&mut **transaction)
        .await?),
        ReviewTarget::LabEffect { .. } | ReviewTarget::ClassLabEffect { .. } => {
            Err(AppError::bad_request(LAB_EFFECT_ROUTES))
        }
    }
}

/// Retain the predecessor's release label when correcting an orphaned curated row.
pub(super) async fn predecessor_release(
    transaction: &mut Transaction<'_, Postgres>,
    target: &ReviewTarget,
) -> Result<Option<String>, AppError> {
    match target {
        ReviewTarget::Interaction {
            subject_uuid,
            object_uuid,
            relationship,
        } => Ok(sqlx::query_scalar(
            "SELECT reviewed_against FROM drugref.curated_interaction \
             WHERE subject_moiety_uuid = $1 AND object_class_uuid = $2 \
               AND relationship = $3 AND superseded_by IS NULL",
        )
        .bind(subject_uuid)
        .bind(object_uuid)
        .bind(relationship)
        .fetch_optional(&mut **transaction)
        .await?),
        ReviewTarget::Condition {
            subject_uuid,
            object_uuid,
        } => Ok(sqlx::query_scalar(
            "SELECT reviewed_against FROM drugref.curated_condition \
             WHERE subject_moiety_uuid = $1 AND object_condition_uuid = $2 \
               AND superseded_by IS NULL",
        )
        .bind(subject_uuid)
        .bind(object_uuid)
        .fetch_optional(&mut **transaction)
        .await?),
        ReviewTarget::LabEffect { .. } | ReviewTarget::ClassLabEffect { .. } => {
            Err(AppError::bad_request(LAB_EFFECT_ROUTES))
        }
    }
}

// pub(crate): its rival-writer helpers also drive `lab_effect_write`'s lost-race test.
#[cfg(test)]
pub(crate) mod commit_tests;

#[cfg(test)]
mod tests {
    use super::{parse_target, ReviewTarget};
    use reviewer_domain::ReviewKind;

    /// Parse both frozen canonical target-key shapes into their natural keys.
    #[test]
    fn canonical_targets_parse_without_re_minting_identity() {
        let subject = "00000000-0000-0000-0000-000000000001";
        let object = "00000000-0000-0000-0000-000000000002";
        let interaction = parse_target(
            ReviewKind::InteractionRule,
            &format!("MOIETY:{subject}/CLASS:{object}/CI_AXIS:CI_with"),
        )
        .expect("interaction target");
        assert!(matches!(interaction, ReviewTarget::Interaction { .. }));
        let condition = parse_target(
            ReviewKind::ConditionContradiction,
            &format!("MOIETY:{subject}/CONDITION:{object}"),
        )
        .expect("condition target");
        assert!(matches!(condition, ReviewTarget::Condition { .. }));
        let lab_effect = parse_target(ReviewKind::LabEffect, &format!("LABEFFECT:{subject}:inr"))
            .expect("lab-effect target");
        assert!(matches!(lab_effect, ReviewTarget::LabEffect { .. }));
        assert!(parse_target(ReviewKind::LabEffect, &format!("MOIETY:{subject}")).is_err());
        let class = parse_target(
            ReviewKind::ClassLabEffect,
            &format!("LABCLASS:{object}:potassium"),
        )
        .expect("class lab-effect target");
        assert!(matches!(class, ReviewTarget::ClassLabEffect { .. }));
        assert!(parse_target(
            ReviewKind::ClassLabEffect,
            &format!("LABEFFECT:{subject}:inr")
        )
        .is_err());
        assert_eq!(super::gap_kind(ReviewKind::ClassLabEffect), None);
    }
}
