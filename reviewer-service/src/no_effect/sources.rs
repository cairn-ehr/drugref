//! Which ruling rules out which role, read from `db/103`'s views for the "no effect"
//! preview: the rulings behind each role of a listed drug ([`role_sources`]) and where a
//! class stands ([`standing`]). Moved out of `no_effect.rs` unchanged when issue 395 would
//! have taken that file past the size cap; `no_effect.rs` re-exports both.

use std::collections::{BTreeMap, BTreeSet};

use reviewer_domain::{
    ClassStanding, LabEffectDirection, LabEffectRole, NoEffectGain, RoleRuledOut, RoleSource,
};
use sqlx::postgres::PgConnection;
use uuid::Uuid;

use super::{bind_drugs, drug_predicate, Pair};
use crate::{lab_effects::direction, AppError};

/// Parse a role read from a `db/103` view; an unknown spelling is a 500.
fn role(value: &str) -> Result<LabEffectRole, AppError> {
    LabEffectRole::parse(value).ok_or_else(|| AppError::internal(format!("unknown role {value}")))
}

/// One `lab_effect_role_ruled_out` row: drug, query direction, role, ruling id, the class
/// it came through (`None` for the drug's own ruling) and that class's name.
type SourceRow = (Uuid, String, String, i64, Option<Uuid>, Option<String>);

/// The ruled-out roles of the listed drugs (gained or unmasked), from
/// `lab_effect_role_ruled_out` (the drug grain), keyed by pair. One entry per (role,
/// ruling), so a role two rulings rule out is listed twice and every source is named.
/// Order (the `NoEffectGain.roles` contract): by role (causes, more dangerous, monitoring,
/// interferes), then this ruling, then the drug's own rulings, then class rulings, then by
/// revision id. Only the directions some drug is listed on are read (a class "no" on
/// `high` never reads its members' `low` rows).
pub(super) async fn role_sources(
    connection: &mut PgConnection,
    gains: &[NoEffectGain],
    analyte_code: &str,
    new_id: i64,
) -> Result<BTreeMap<Pair, Vec<RoleRuledOut>>, AppError> {
    let mut by_pair: BTreeMap<Pair, Vec<RoleRuledOut>> = BTreeMap::new();
    if gains.is_empty() {
        return Ok(by_pair);
    }
    // A drug gaining on both directions is listed twice; bind it once.
    let drugs: Vec<Uuid> = gains
        .iter()
        .map(|g| g.moiety_uuid)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let sql = format!(
        "SELECT o.moiety_uuid, o.query_direction, o.role, o.curated_lab_effect_id, \
                o.via_class_uuid, sc.class_name \
         FROM drugref.lab_effect_role_ruled_out o \
         LEFT JOIN drugref.substance_class sc ON sc.class_uuid = o.via_class_uuid \
         WHERE {} AND o.analyte_code = $2 AND o.query_direction = ANY($4) \
         ORDER BY array_position( \
                    ARRAY['causes', 'more_dangerous', 'monitoring', 'interferes'], o.role), \
                  o.curated_lab_effect_id <> $3, o.via_class_uuid IS NOT NULL, \
                  o.curated_lab_effect_id",
        drug_predicate("o.moiety_uuid", &drugs)
    );
    let directions: BTreeSet<&str> = gains.iter().map(|g| g.direction.as_str()).collect();
    let rows: Vec<SourceRow> = bind_drugs(sqlx::query_as(&sql), &drugs)
        .bind(analyte_code)
        .bind(new_id)
        .bind(directions.into_iter().collect::<Vec<_>>())
        .fetch_all(connection)
        .await?;
    for (moiety, direction_text, role_text, revision_id, via_class, class_name) in rows {
        let source = match via_class {
            _ if revision_id == new_id => RoleSource::ThisRuling,
            None => RoleSource::OwnRuling { revision_id },
            Some(class_uuid) => RoleSource::ClassRuling {
                revision_id,
                class_uuid,
                class_name: class_name
                    .ok_or_else(|| AppError::internal(format!("class {class_uuid} has no name")))?,
            },
        };
        by_pair
            .entry((moiety, direction(&direction_text)?))
            .or_default()
            .push(RoleRuledOut {
                role: role(&role_text)?,
                source,
            });
    }
    Ok(by_pair)
}

/// The roles a class's own live rulings rule out on the analyte, for `High` then `Low`,
/// from `lab_effect_role_ruled_out_by_ruling` (the ruling grain), in the fixed role order.
/// [`super::change`] reads it after a class write; the class write's idempotent path reads
/// it directly (nothing written, so "after" is "now"). The one home of this query.
pub(crate) async fn standing(
    connection: &mut PgConnection,
    class_uuid: Uuid,
    analyte_code: &str,
) -> Result<Vec<ClassStanding>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT query_direction, role FROM drugref.lab_effect_role_ruled_out_by_ruling \
         WHERE subject_kind = 'class' AND subject_uuid = $1 AND analyte_code = $2 \
         GROUP BY query_direction, role \
         ORDER BY array_position( \
                    ARRAY['causes', 'more_dangerous', 'monitoring', 'interferes'], role)",
    )
    .bind(class_uuid)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?;
    let mut result = Vec::new();
    for wanted in [LabEffectDirection::High, LabEffectDirection::Low] {
        let mut ruled_out_roles = Vec::new();
        for (direction_text, role_text) in &rows {
            if direction(direction_text)? == wanted {
                ruled_out_roles.push(role(role_text)?);
            }
        }
        result.push(ClassStanding {
            direction: wanted,
            ruled_out_roles,
        });
    }
    Ok(result)
}
