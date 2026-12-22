//! The "no effect" dry run shared by the drug and the class ruling writes (issue 321).
//!
//! drugref's only "no effect" is a drug whose four roles (causes, more dangerous,
//! monitoring, interferes) are all ruled out by live, co-medication-free `does_not_hold`
//! rulings, its own or a covering class's. Before a ruling is written the reviewer must
//! see which (drug, direction) pairs it would leave ruled out on all four roles, and the
//! write is refused if those "gains" differ from what was previewed (design spec
//! 2026-12-19-drugref-class-no-effect-design.md, 5.2 and 5.3).
//!
//! The dry run runs the real write in a transaction: read [`ruled_out_pairs`] (before),
//! insert the ruling (in a preview with a [`throwaway_id`]), then [`settle`]: read
//! [`change`] (after) and, on a write, check it with [`guard`]. The caller then rolls
//! back (preview) or commits (write). The rules "who a ruling covers" and "four means
//! all" live only in the database (`db/103`'s views); this module reads them and
//! decides nothing itself.
//!
//! Every function here takes the caller's connection: call them on the write's own
//! transaction (READ COMMITTED, the target lock held), so the reads see its uncommitted
//! ruling.

use std::collections::{BTreeMap, BTreeSet};

use reviewer_domain::{
    ClassStanding, CoverageState, LabEffectDirection, LabEffectRole, NoEffectGain, NoEffectLoss,
    NoEffectPreview, RoleRuledOut, RoleSource,
};
use sqlx::{
    postgres::{PgArguments, PgConnection},
    query::QueryAs,
    Postgres, Transaction,
};
use uuid::Uuid;

use crate::{decision_targets::run_deferred_checks, lab_effects::direction, AppError};

/// Whether a ruling write is a dry run or the real, guarded write.
#[derive(Clone, Copy)]
pub(crate) enum Mode<'a> {
    /// Run every step, report the consequence, then roll back. Nothing is kept.
    Preview,
    /// Write and commit, but only if the gains match `expected_digest`, the digest of
    /// the preview the reviewer saw (`expectedNoEffectDigest` on the request).
    Write {
        /// The digest sent with the request; `None` when the client sent none.
        expected_digest: Option<&'a str>,
    },
}

/// One drug and one query direction (`High` or `Low`, never `Unspecified`): the grain at
/// which a drug is or is not ruled out on all four roles.
pub(crate) type Pair = (Uuid, LabEffectDirection);

/// A throwaway ruling id for a preview: random in [2^62, 2^63), never taken from the
/// sequence.
///
/// A preview inserts its ruling with this id (`OVERRIDING SYSTEM VALUE`) and rolls back,
/// so the identity sequence is never advanced by a preview and real revision numbers stay
/// gap-free. Real ids are far below 2^62; two concurrent previews meet on the primary key
/// with odds of about 1 in 2^62 (and would then fail with a 500, never write).
pub(crate) fn throwaway_id() -> i64 {
    // A v4 UUID's low half has two fixed variant bits on top and 62 random bits below.
    let (_, low) = Uuid::new_v4().as_u64_pair();
    ((low & ((1 << 62) - 1)) | (1 << 62)) as i64
}

/// The SQL that keeps rows of `column` for the drugs bound as `$1` by [`bind_drugs`]:
/// `column = $1` for one drug, `column = ANY($1)` for any other number.
///
/// Why two spellings: with `=` the planner pushes the one drug into
/// `lab_effect_coverage`'s per-drug aggregate; with `= ANY` it cannot, and builds the
/// coverage of the whole registry first (EXPLAIN ANALYZE on the synthetic `drugref_no321`:
/// about 17 ms against 210 ms per read). A drug write makes that read under `db/100`'s
/// table-wide lock, so every lab-effect commit would queue behind it.
fn drug_predicate(column: &str, drugs: &[Uuid]) -> String {
    match drugs {
        [_] => format!("{column} = $1"),
        _ => format!("{column} = ANY($1)"),
    }
}

/// Bind `drugs` as `$1` the way [`drug_predicate`] spelled it: one uuid, or the array.
fn bind_drugs<'q, O>(
    query: QueryAs<'q, Postgres, O, PgArguments>,
    drugs: &'q [Uuid],
) -> QueryAs<'q, Postgres, O, PgArguments> {
    match drugs {
        [one] => query.bind(*one),
        many => query.bind(many),
    }
}

/// Whether a gain's role rows name all four roles (a role two rulings rule out is listed
/// twice, so the rows are counted by distinct role).
fn has_all_four_roles(roles: &[RoleRuledOut]) -> bool {
    roles.iter().map(|r| r.role).collect::<BTreeSet<_>>().len() == 4
}

/// The (drug, direction) pairs of `moieties` whose `all_roles_ruled_out` is true on the
/// analyte, read from `lab_effect_coverage` (masked drugs, whose state is `stated` or
/// `cannot_establish`, included: design spec 7, call 10). One query for all the drugs.
pub(crate) async fn ruled_out_pairs(
    connection: &mut PgConnection,
    moieties: &[Uuid],
    analyte_code: &str,
) -> Result<BTreeSet<Pair>, AppError> {
    let sql = format!(
        "SELECT moiety_uuid, direction FROM drugref.lab_effect_coverage \
         WHERE {} AND analyte_code = $2 AND all_roles_ruled_out",
        drug_predicate("moiety_uuid", moieties)
    );
    let rows: Vec<(Uuid, String)> = bind_drugs(sqlx::query_as(&sql), moieties)
        .bind(analyte_code)
        .fetch_all(connection)
        .await?;
    rows.into_iter()
        .map(|(moiety, text)| Ok((moiety, direction(&text)?)))
        .collect()
}

/// md5 of the sorted "uuid:direction" pairs joined by ',' (computed in SQL, as
/// `class_lab_effects::digest_of` computes the reach digest). No pair gives the md5 of
/// the empty string, `d41d8cd9...`. The sort is done in SQL under the "C" collation, so
/// neither the caller's order nor the database's locale can change the digest. The ONE
/// spelling of the no-effect digest: the preview shows it and the guarded write compares
/// against it.
pub(crate) async fn digest_of_pairs(
    connection: &mut PgConnection,
    pairs: &BTreeSet<Pair>,
) -> Result<String, AppError> {
    let spelled: Vec<String> = pairs
        .iter()
        .map(|(moiety, direction)| format!("{moiety}:{}", direction.as_str()))
        .collect();
    Ok(sqlx::query_scalar(
        "SELECT md5(array_to_string( \
             ARRAY(SELECT p FROM unnest($1::text[]) AS u(p) ORDER BY p COLLATE \"C\"), ','))",
    )
    .bind(spelled)
    .fetch_one(connection)
    .await?)
}

/// Gains, losses and (for a class) standing after the write, read inside the transaction.
///
/// Call it after the ruling `new_id` is inserted (and the old row superseded, and for a
/// class the reach snapshot written), on the same transaction, with `before` read by
/// [`ruled_out_pairs`] on the same `moieties` before the insert. A gain is a pair ruled
/// out on all four roles now and not in `before`; a loss is the reverse. Every gain is
/// returned (no limit: a class of thousands can gain thousands), sorted by display name,
/// then direction. Each gain names the ruling behind each role; `new_id` is
/// [`RoleSource::ThisRuling`]. `class` is the class of a class ruling: its standing (the
/// roles its own live rulings rule out, high then low) is read; `None` for a drug ruling.
/// `counts` is passed through: whether this ruling can count toward "no effect".
/// One query per view, never one per drug.
pub(crate) async fn change(
    connection: &mut PgConnection,
    before: &BTreeSet<Pair>,
    moieties: &[Uuid],
    analyte_code: &str,
    new_id: i64,
    class: Option<Uuid>,
    counts: bool,
) -> Result<NoEffectPreview, AppError> {
    // 1. The state after the write, per drug and direction.
    let sql = format!(
        "SELECT c.moiety_uuid, c.direction, c.state, c.all_roles_ruled_out, m.display_name, \
                c.label_count > 0 AS label_read \
         FROM drugref.lab_effect_coverage c \
         JOIN drugref.substance_moiety m ON m.moiety_uuid = c.moiety_uuid \
         WHERE {} AND c.analyte_code = $2",
        drug_predicate("c.moiety_uuid", moieties)
    );
    let rows: Vec<(Uuid, String, String, bool, String, bool)> =
        bind_drugs(sqlx::query_as(&sql), moieties)
            .bind(analyte_code)
            .fetch_all(&mut *connection)
            .await?;
    let mut gains = Vec::new();
    let mut losses = Vec::new();
    for (moiety_uuid, direction_text, state, all_roles, display_name, label_read) in rows {
        let direction = direction(&direction_text)?;
        let was = before.contains(&(moiety_uuid, direction));
        if all_roles && !was {
            gains.push(NoEffectGain {
                moiety_uuid,
                display_name,
                direction,
                state_after: coverage_state(&state)?,
                label_read,
                roles: Vec::new(),
            });
        } else if !all_roles && was {
            losses.push(NoEffectLoss {
                moiety_uuid,
                display_name,
                direction,
            });
        }
    }
    gains.sort_by(|a, b| {
        (&a.display_name, a.direction, a.moiety_uuid).cmp(&(
            &b.display_name,
            b.direction,
            b.moiety_uuid,
        ))
    });
    losses.sort_by(|a, b| {
        (&a.display_name, a.direction, a.moiety_uuid).cmp(&(
            &b.display_name,
            b.direction,
            b.moiety_uuid,
        ))
    });

    // 2. The ruling behind each role of each gained drug.
    let mut sources = role_sources(connection, &gains, analyte_code, new_id).await?;
    for gain in &mut gains {
        // A gain has all four roles ruled out, but this is a separate statement from the
        // coverage read above and, under READ COMMITTED, sees a newer snapshot: in a
        // preview (not under db/100's lock) a rival commit in between could leave zero to
        // three. A gain must never be shown with fewer than four roles.
        gain.roles = sources
            .remove(&(gain.moiety_uuid, gain.direction))
            .filter(|roles| has_all_four_roles(roles))
            .ok_or_else(|| {
                AppError::internal(format!(
                    "{} gained \"no effect\" without all four roles ruled out; preview it again",
                    gain.display_name
                ))
            })?;
    }

    // 3. Where the class stands after the write.
    let standing = match class {
        Some(class_uuid) => Some(standing(connection, class_uuid, analyte_code).await?),
        None => None,
    };

    let gained: BTreeSet<Pair> = gains.iter().map(|g| (g.moiety_uuid, g.direction)).collect();
    Ok(NoEffectPreview {
        counts,
        unchanged: false,
        standing,
        gains,
        losses,
        digest: digest_of_pairs(connection, &gained).await?,
    })
}

/// What a ruling write has just done, for [`settle`] to read its consequence: the
/// arguments of [`change`] (see there for each).
pub(crate) struct Written<'a> {
    /// [`ruled_out_pairs`] of `moieties`, read before the insert.
    pub before: &'a BTreeSet<Pair>,
    /// The drugs concerned: the one drug, or the class's members.
    pub moieties: &'a [Uuid],
    pub analyte_code: &'a str,
    /// The id of the ruling just inserted.
    pub new_id: i64,
    /// The class of a class ruling; `None` for a drug ruling.
    pub class: Option<Uuid>,
    /// Whether this ruling can count toward "no effect".
    pub counts: bool,
}

/// The tail both ruling writes share, after the insert and before the commit or the
/// rollback (which stay with the caller). The ONE home of its order, which differs by
/// mode on purpose:
///
/// - Write: run the deferred checks, THEN read the change and check it with [`guard`].
///   The deferred checks take `db/100`'s table-wide lock and wait for any rival
///   lab-effect write to commit, so the change read after them sees that rival. Two
///   overlapping writes on different targets (a class "no" and a member's own, which
///   hold different target locks) therefore cannot both miss the fourth role: the later
///   one sees a gain its digest does not cover and is refused (spec 5.3). The caller
///   commits next and reads the record only after that, off the lock (#397).
/// - Preview: read the change FIRST, then run the deferred checks (so the preview fails
///   where the write would). Checking last holds that lock only for milliseconds, and a
///   preview commits nothing a rival could miss. The caller rolls back.
///
/// `stale` is the 409 text of a failed deferred check. `no_effect_race_tests.rs` fails
/// when the write's two steps are swapped.
pub(crate) async fn settle(
    transaction: &mut Transaction<'_, Postgres>,
    mode: Mode<'_>,
    stale: &str,
    written: Written<'_>,
) -> Result<NoEffectPreview, AppError> {
    let Written {
        before,
        moieties,
        analyte_code,
        new_id,
        class,
        counts,
    } = written;
    match mode {
        Mode::Write { expected_digest } => {
            run_deferred_checks(transaction, stale).await?;
            let shown = change(
                transaction,
                before,
                moieties,
                analyte_code,
                new_id,
                class,
                counts,
            )
            .await?;
            guard(&shown, expected_digest)?;
            Ok(shown)
        }
        Mode::Preview => {
            let shown = change(
                transaction,
                before,
                moieties,
                analyte_code,
                new_id,
                class,
                counts,
            )
            .await?;
            run_deferred_checks(transaction, stale).await?;
            Ok(shown)
        }
    }
}

/// Refuse a write whose gains are not the ones previewed (409,
/// `ApiErrorCode::NoEffectChanged`); nothing is written then, as the caller has not
/// committed.
///
/// `preview` is what [`change`] read in the write's own transaction; `expected_digest` is
/// the digest the client sent. A write that gains nothing and was sent no digest passes
/// (an app older than the service sends none). Otherwise the sent digest must equal the
/// gains' digest: with gains, so that the set of drugs a write gives "no effect" is always
/// one a preview showed (spec 5.3); without gains too, because the reviewer was then
/// shown drugs that are no longer gained and should look again. Losses are never guarded.
pub(crate) fn guard(
    preview: &NoEffectPreview,
    expected_digest: Option<&str>,
) -> Result<(), AppError> {
    match expected_digest {
        None if preview.gains.is_empty() => Ok(()),
        Some(sent) if sent == preview.digest => Ok(()),
        _ => Err(AppError::no_effect_changed(
            "the drugs this ruling gives \"no effect\" changed since the preview; \
             preview it again",
        )),
    }
}

/// Parse a `lab_effect_coverage.state`; an unknown spelling is a 500.
fn coverage_state(value: &str) -> Result<CoverageState, AppError> {
    Ok(match value {
        "stated" => CoverageState::Stated,
        "cannot_establish" => CoverageState::CannotEstablish,
        "ruled_no_effect" => CoverageState::RuledNoEffect,
        "examined_nothing_found" => CoverageState::ExaminedNothingFound,
        "not_examined" => CoverageState::NotExamined,
        other => {
            return Err(AppError::internal(format!(
                "unknown coverage state {other}"
            )))
        }
    })
}

/// Parse a role read from a `db/103` view; an unknown spelling is a 500.
fn role(value: &str) -> Result<LabEffectRole, AppError> {
    LabEffectRole::parse(value).ok_or_else(|| AppError::internal(format!("unknown role {value}")))
}

/// One `lab_effect_role_ruled_out` row: drug, query direction, role, ruling id, the class
/// it came through (`None` for the drug's own ruling) and that class's name.
type SourceRow = (Uuid, String, String, i64, Option<Uuid>, Option<String>);

/// The ruled-out roles of the gained drugs, from `lab_effect_role_ruled_out` (the drug
/// grain), keyed by pair. One entry per (role, ruling), so a role two rulings rule out is
/// listed twice and every source is named. Order (the `NoEffectGain.roles` contract): by
/// role (causes, more dangerous, monitoring, interferes), then this ruling, then the
/// drug's own rulings, then class rulings, then by revision id. Only the directions some
/// drug gained on are read (a class "no" on `high` never reads its members' `low` rows).
async fn role_sources(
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
/// [`change`] reads it after a class write; the class write's idempotent path reads it
/// directly (nothing written, so "after" is "now"). The one home of this query.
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

#[cfg(test)]
#[path = "no_effect_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "no_effect_unit_tests.rs"]
mod unit_tests;

#[cfg(test)]
#[path = "no_effect_change_tests.rs"]
mod change_tests;
