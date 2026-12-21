//! The "no effect" dry run shared by the drug and the class ruling writes (issue 321).
//!
//! drugref's only "no effect" is a drug whose four roles (causes, more dangerous,
//! monitoring, interferes) are all ruled out by live, co-medication-free `does_not_hold`
//! rulings, its own or a covering class's. Before a ruling is written the reviewer must
//! see which (drug, direction) pairs it would leave ruled out on all four roles, and the
//! write is refused if those "gains" differ from what was previewed (design spec
//! 2026-12-19-drugref-class-no-effect-design.md, 5.2 and 5.3).
//!
//! The dry run runs the real write in a transaction: read [`read_before`] (before),
//! insert the ruling (in a preview with a [`throwaway_id`]), then [`settle`]: read
//! [`change`] (after) and, on a write, check it with [`guard`]. The caller then rolls
//! back (preview) or commits (write). The rules "who a ruling covers" and "four means
//! all" live only in the database (`db/103`'s views); this module reads them and
//! decides nothing itself.
//!
//! Every function here takes the caller's connection: call them on the write's own
//! transaction (READ COMMITTED, the target lock held), so the reads see its uncommitted
//! ruling.

use std::collections::BTreeSet;

use reviewer_domain::{
    CoverageState, LabEffectDirection, NoEffectGain, NoEffectLoss, NoEffectPreview, RoleRuledOut,
};
use sqlx::{
    postgres::{PgArguments, PgConnection},
    query::QueryAs,
    Postgres, Transaction,
};
use uuid::Uuid;

use crate::{decision_targets::run_deferred_checks, lab_effects::direction, AppError};

mod sources;
use sources::role_sources;
pub(crate) use sources::standing;

/// Whether a ruling write is a dry run or the real, guarded write.
#[derive(Clone, Copy)]
pub(crate) enum Mode<'a> {
    /// Run every step, report the consequence, then roll back. Nothing is kept.
    Preview,
    /// Write and commit, but only if the gains and unmasked drugs match `expected_digest`,
    /// the digest of the preview the reviewer saw (`expectedNoEffectDigest` on the request).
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

/// What stood for the drugs concerned before a write, read by [`read_before`].
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Before {
    /// The pairs ruled out on all four roles, masked or not.
    pub ruled_out: BTreeSet<Pair>,
    /// Of those, the pairs that READ "no effect" (`ruled_no_effect`): nothing masks them.
    pub no_effect: BTreeSet<Pair>,
}

/// The (drug, direction) pairs of `moieties` whose `all_roles_ruled_out` is true on the
/// analyte, read from `lab_effect_coverage` (masked drugs, whose state is `stated` or
/// `cannot_establish`, included: design spec 7, call 10), and which of them read "no
/// effect" already. One query for all the drugs.
pub(crate) async fn read_before(
    connection: &mut PgConnection,
    moieties: &[Uuid],
    analyte_code: &str,
) -> Result<Before, AppError> {
    let sql = format!(
        "SELECT moiety_uuid, direction, state = 'ruled_no_effect' \
         FROM drugref.lab_effect_coverage \
         WHERE {} AND analyte_code = $2 AND all_roles_ruled_out",
        drug_predicate("moiety_uuid", moieties)
    );
    let rows: Vec<(Uuid, String, bool)> = bind_drugs(sqlx::query_as(&sql), moieties)
        .bind(analyte_code)
        .fetch_all(connection)
        .await?;
    let mut before = Before::default();
    for (moiety, text, reads_no_effect) in rows {
        let pair = (moiety, direction(&text)?);
        before.ruled_out.insert(pair);
        if reads_no_effect {
            before.no_effect.insert(pair);
        }
    }
    Ok(before)
}

/// md5 of the sorted entries joined by ',' (computed in SQL, as
/// `class_lab_effects::digest_of` computes the reach digest): "uuid:direction" for each
/// gained pair and "uuid:direction:unmasked" for each unmasked pair (issue 395), so a
/// pair listed as a gain and the same pair listed as unmasked never digest alike. No
/// pair gives the md5 of the empty string, `d41d8cd9...`, and a write that unmasks
/// nothing digests as it did before that list existed. The sort is done in SQL under the
/// "C" collation, so neither the caller's order nor the database's locale can change the
/// digest. The ONE spelling of the no-effect digest: the preview shows it and the guarded
/// write compares against it.
pub(crate) async fn digest_of_pairs(
    connection: &mut PgConnection,
    gained: &BTreeSet<Pair>,
    unmasked: &BTreeSet<Pair>,
) -> Result<String, AppError> {
    let spell = |(moiety, direction): &Pair| format!("{moiety}:{}", direction.as_str());
    let spelled: Vec<String> = gained
        .iter()
        .map(spell)
        .chain(
            unmasked
                .iter()
                .map(|pair| format!("{}:unmasked", spell(pair))),
        )
        .collect();
    Ok(sqlx::query_scalar(
        "SELECT md5(array_to_string( \
             ARRAY(SELECT p FROM unnest($1::text[]) AS u(p) ORDER BY p COLLATE \"C\"), ','))",
    )
    .bind(spelled)
    .fetch_one(connection)
    .await?)
}

/// Gains, unmasked drugs, losses and (for a class) standing after the write, read inside
/// the transaction.
///
/// Call it after the ruling `new_id` is inserted (and the old row superseded, and for a
/// class the reach snapshot written), on the same transaction, with `before` read by
/// [`read_before`] on the same `moieties` before the insert. A gain is a pair ruled
/// out on all four roles now and not before; a loss is the reverse. A pair ruled out
/// on all four roles before AND now is "unmasked" when it reads "no effect" now and did
/// not before: the write removed what masked it (issue 395). Every gain and unmasked
/// pair is returned (no limit: a class of thousands can gain thousands), sorted by
/// display name, then direction. Each names the ruling behind each role; `new_id` is
/// `RoleSource::ThisRuling`. `class` is the class of a class ruling: its standing (the
/// roles its own live rulings rule out, high then low) is read; `None` for a drug ruling.
/// `counts` is passed through: whether this ruling can count toward "no effect".
/// One query per view, never one per drug.
pub(crate) async fn change(
    connection: &mut PgConnection,
    before: &Before,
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
    let mut unmasked = Vec::new();
    let mut losses = Vec::new();
    for (moiety_uuid, direction_text, state, all_roles, display_name, label_read) in rows {
        let direction = direction(&direction_text)?;
        let pair = (moiety_uuid, direction);
        let was = before.ruled_out.contains(&pair);
        let state_after = coverage_state(&state)?;
        // Ruled out before and now, reads "no effect" now, did not before.
        let newly_reads =
            state_after == CoverageState::RuledNoEffect && was && !before.no_effect.contains(&pair);
        if all_roles && (!was || newly_reads) {
            let listed = NoEffectGain {
                moiety_uuid,
                display_name,
                direction,
                state_after,
                label_read,
                roles: Vec::new(),
            };
            if was {
                unmasked.push(listed);
            } else {
                gains.push(listed);
            }
        } else if !all_roles && was {
            losses.push(NoEffectLoss {
                moiety_uuid,
                display_name,
                direction,
            });
        }
    }
    let by_name = |a: &NoEffectGain, b: &NoEffectGain| {
        (&a.display_name, a.direction, a.moiety_uuid).cmp(&(
            &b.display_name,
            b.direction,
            b.moiety_uuid,
        ))
    };
    gains.sort_by(by_name);
    unmasked.sort_by(by_name);
    losses.sort_by(|a, b| {
        (&a.display_name, a.direction, a.moiety_uuid).cmp(&(
            &b.display_name,
            b.direction,
            b.moiety_uuid,
        ))
    });

    // 2. The ruling behind each role of each gained and each unmasked drug (one read).
    let listed: Vec<NoEffectGain> = gains.iter().chain(&unmasked).cloned().collect();
    let mut sources = role_sources(connection, &listed, analyte_code, new_id).await?;
    for gain in gains.iter_mut().chain(&mut unmasked) {
        // A listed drug has all four roles ruled out, but this is a separate statement
        // from the coverage read above and, under READ COMMITTED, sees a newer snapshot:
        // in a preview (not under db/100's lock) a rival commit in between could leave
        // zero to three. A drug must never be shown with fewer than four roles.
        gain.roles = sources
            .remove(&(gain.moiety_uuid, gain.direction))
            .filter(|roles| has_all_four_roles(roles))
            .ok_or_else(|| {
                AppError::internal(format!(
                    "{} is listed as reading \"no effect\" without all four roles ruled out; \
                     preview it again",
                    gain.display_name
                ))
            })?;
    }

    // 3. Where the class stands after the write.
    let standing = match class {
        Some(class_uuid) => Some(standing(connection, class_uuid, analyte_code).await?),
        None => None,
    };

    let pairs = |list: &[NoEffectGain]| -> BTreeSet<Pair> {
        list.iter().map(|g| (g.moiety_uuid, g.direction)).collect()
    };
    let digest = digest_of_pairs(connection, &pairs(&gains), &pairs(&unmasked)).await?;
    Ok(NoEffectPreview {
        counts,
        unchanged: false,
        standing,
        gains,
        unmasked: Some(unmasked),
        losses,
        digest,
    })
}

/// What a ruling write has just done, for [`settle`] to read its consequence: the
/// arguments of [`change`] (see there for each).
pub(crate) struct Written<'a> {
    /// [`read_before`] of `moieties`, read before the insert.
    pub before: &'a Before,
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

/// Refuse a write whose gains and unmasked drugs are not the ones previewed (409,
/// `ApiErrorCode::NoEffectChanged`); nothing is written then, as the caller has not
/// committed.
///
/// `preview` is what [`change`] read in the write's own transaction; `expected_digest` is
/// the digest the client sent. A write that gains and unmasks nothing and was sent no
/// digest passes (an app older than the service sends none). Otherwise the sent digest
/// must equal the preview's: with gains or unmasked drugs, so that the set of drugs a
/// write gives "no effect" is always one a preview showed (spec 5.3; issue 395 for the
/// unmasked ones); without any too, because the reviewer was then shown drugs that are
/// no longer listed and should look again. Losses are never guarded.
pub(crate) fn guard(
    preview: &NoEffectPreview,
    expected_digest: Option<&str>,
) -> Result<(), AppError> {
    let unmasks_none = preview.unmasked.as_ref().is_none_or(Vec::is_empty);
    match expected_digest {
        None if preview.gains.is_empty() && unmasks_none => Ok(()),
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

#[cfg(test)]
#[path = "no_effect_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "no_effect_unit_tests.rs"]
mod unit_tests;

#[cfg(test)]
#[path = "no_effect_change_tests.rs"]
mod change_tests;

#[cfg(test)]
#[path = "no_effect_unmask_tests.rs"]
mod unmask_tests;
