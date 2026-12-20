//! The per-member reads behind the class lab-effect record (#294): each member drug's
//! label readings, its own live rulings, other classes' rulings that reach it, and the
//! members each live class "no" does not cover (issue 321).
//!
//! Every query takes the class's member UUIDs as an array (`= ANY($1)`), read once by
//! `class_lab_effects::members_of`, so the recursive class view is not re-walked per
//! query and the planner sees how many drugs it is looking up (spec §5.2: the record of
//! a 3,626-member class must still load).

use std::collections::HashMap;

use reviewer_domain::{
    ClassMemberEvidence, LabEffectRole, LabEffectVerdict, MemberReading, MemberRuling, MemberState,
    ReachingClassRuling, UncoveredMember, UncoveredMembers,
};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::{
    lab_effects::{co_medication, direction},
    AppError,
};

/// Parse a database vocabulary value; an unknown spelling is a 500, never echoed on.
fn vocab<T>(parsed: Option<T>, what: &str, value: &str) -> Result<T, AppError> {
    parsed.ok_or_else(|| AppError::internal(format!("unknown {what} {value}")))
}

/// One member of the class, with what decides its state.
#[derive(FromRow)]
pub(crate) struct MemberRow {
    /// The member drug.
    pub moiety_uuid: Uuid,
    display_name: String,
    /// Any label for the drug was read (a `spl_lab_label_subject` row exists).
    label_read: bool,
    /// The drug's (drug, analyte) worklist question is registered.
    has_question: bool,
}

/// Each member's name, whether any label of it was read and whether its (drug, analyte)
/// question is registered.
pub(crate) async fn member_rows(
    connection: &mut PgConnection,
    members: &[Uuid],
    analyte_code: &str,
) -> Result<Vec<MemberRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT sm.moiety_uuid, sm.display_name, \
                EXISTS (SELECT 1 FROM drugref.spl_lab_label_subject s \
                        WHERE s.moiety_uuid = sm.moiety_uuid) AS label_read, \
                EXISTS (SELECT 1 FROM drugref.open_question q \
                        WHERE q.gap_kind = 'unconfirmed_label_lab_effect' \
                          AND q.gap_key = 'LABEFFECT:' || sm.moiety_uuid || ':' || $2) \
                    AS has_question \
         FROM drugref.substance_moiety sm WHERE sm.moiety_uuid = ANY($1)",
    )
    .bind(members)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?)
}

/// One `lab_effect_label_statement` row: a member's reading on the analyte per
/// (direction, role read, co-medication).
#[derive(FromRow)]
struct ReadingRow {
    moiety_uuid: Uuid,
    direction: String,
    role_read: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    label_count: i64,
    strongest_section: String,
}

/// Each member's label readings on the analyte: ALL of them, answered ones included
/// (this is evidence, not a worklist), strongest section first. The statement view
/// already drops `not_an_effect` ("do not use in hyperkalemia"), which is no reading.
pub(crate) async fn readings_by_member(
    connection: &mut PgConnection,
    members: &[Uuid],
    analyte_code: &str,
) -> Result<HashMap<Uuid, Vec<MemberReading>>, AppError> {
    let rows: Vec<ReadingRow> = sqlx::query_as(
        "SELECT subject_moiety AS moiety_uuid, direction, role_read, co_medication_kind, \
                co_medication_uuid, label_count, strongest_section \
         FROM drugref.lab_effect_label_statement \
         WHERE subject_moiety = ANY($1) AND analyte_code = $2 \
         ORDER BY section_rank, direction, role_read, co_medication_uuid",
    )
    .bind(members)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?;
    let mut readings: HashMap<Uuid, Vec<MemberReading>> = HashMap::new();
    for r in rows {
        readings
            .entry(r.moiety_uuid)
            .or_default()
            .push(MemberReading {
                direction: direction(&r.direction)?,
                role_read: r.role_read,
                co_medication: co_medication(&r.co_medication_kind, r.co_medication_uuid)?,
                label_count: r.label_count,
                strongest_section: r.strongest_section,
            });
    }
    Ok(readings)
}

/// One member's own live ruling on the analyte.
#[derive(FromRow)]
struct OwnRulingRow {
    moiety_uuid: Uuid,
    direction: String,
    role: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    verdict: String,
}

/// Each member's own live (not superseded) rulings on the analyte. A `withdrawn` row
/// (db/096) is left out: it is live, but it says no ruling stands on its key.
pub(crate) async fn own_rulings_by_member(
    connection: &mut PgConnection,
    members: &[Uuid],
    analyte_code: &str,
) -> Result<HashMap<Uuid, Vec<MemberRuling>>, AppError> {
    let rows: Vec<OwnRulingRow> = sqlx::query_as(
        "SELECT subject_uuid AS moiety_uuid, direction, role, co_medication_kind, \
                co_medication_uuid, verdict \
         FROM drugref.curated_lab_effect \
         WHERE superseded_by IS NULL AND subject_kind = 'moiety' \
           AND verdict <> 'withdrawn' \
           AND subject_uuid = ANY($1) AND analyte_code = $2 \
         ORDER BY direction, role, co_medication_kind, co_medication_uuid",
    )
    .bind(members)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?;
    let mut own: HashMap<Uuid, Vec<MemberRuling>> = HashMap::new();
    for r in rows {
        own.entry(r.moiety_uuid).or_default().push(MemberRuling {
            direction: direction(&r.direction)?,
            role: vocab(LabEffectRole::parse(&r.role), "role", &r.role)?,
            co_medication: co_medication(&r.co_medication_kind, r.co_medication_uuid)?,
            verdict: vocab(LabEffectVerdict::parse(&r.verdict), "verdict", &r.verdict)?,
        });
    }
    Ok(own)
}

/// One live class ruling and one drug it reaches: a `holds` (every current member) or a
/// `does_not_hold` that covers the drug (`db/103`).
#[derive(FromRow)]
struct ReachingRow {
    moiety_uuid: Uuid,
    revision_id: i64,
    class_uuid: Uuid,
    class_name: String,
    class_source: String,
    direction: String,
    role: String,
    co_medication_kind: String,
    co_medication_uuid: Uuid,
    co_medication_name: Option<String>,
    carved_out: bool,
    verdict: String,
}

impl TryFrom<ReachingRow> for ReachingClassRuling {
    type Error = AppError;

    /// Parse the database vocabularies into the typed wire ruling.
    fn try_from(row: ReachingRow) -> Result<Self, AppError> {
        Ok(Self {
            revision_id: row.revision_id,
            class_uuid: row.class_uuid,
            class_name: row.class_name,
            class_source: row.class_source,
            direction: direction(&row.direction)?,
            role: vocab(LabEffectRole::parse(&row.role), "role", &row.role)?,
            co_medication: co_medication(&row.co_medication_kind, row.co_medication_uuid)?,
            co_medication_name: row.co_medication_name,
            carved_out: row.carved_out,
            verdict: Some(vocab(
                LabEffectVerdict::parse(&row.verdict),
                "verdict",
                &row.verdict,
            )?),
        })
    }
}

/// Live class rulings on the analyte that reach any of `moieties`, each with the drug it
/// reaches, by drug, then class name, then revision. Two arms:
/// - a `holds` reaches every current member (db/092 rule 2). `carved_out` = that drug's
///   own live `does_not_hold` on the same direction, role and co-medication (rule 3);
/// - a `does_not_hold` reaches only the members `drugref.lab_effect_class_no_cover`
///   marks `covered` (`db/103`: in the ruling's snapshot and still a member). The cover
///   rule lives in that view and nowhere in Rust. A carve-out is a `holds` notion (a
///   drug's own `holds` does not lift a class "no" in `lab_effect_coverage`), so this
///   arm's `carved_out` is always false.
async fn reaching_rows(
    connection: &mut PgConnection,
    moieties: &[Uuid],
    analyte_code: &str,
) -> Result<Vec<ReachingRow>, AppError> {
    Ok(sqlx::query_as(
        "SELECT m.moiety_uuid, r.curated_lab_effect_id AS revision_id, \
                r.subject_class_uuid AS class_uuid, k.class_name, k.source AS class_source, \
                r.direction, r.role, r.co_medication_kind, r.co_medication_uuid, \
                coalesce(cm.display_name, cc.class_name) AS co_medication_name, \
                EXISTS (SELECT 1 FROM drugref.curated_lab_effect x \
                        WHERE x.superseded_by IS NULL AND x.subject_kind = 'moiety' \
                          AND x.subject_uuid = m.moiety_uuid \
                          AND x.analyte_code = r.analyte_code AND x.direction = r.direction \
                          AND x.role = r.role AND x.co_medication_kind = r.co_medication_kind \
                          AND x.co_medication_uuid = r.co_medication_uuid \
                          AND x.verdict = 'does_not_hold') AS carved_out, \
                r.verdict \
         FROM drugref.curated_lab_effect r \
         JOIN drugref.lab_effect_class_member m ON m.class_uuid = r.subject_class_uuid \
         JOIN drugref.substance_class k ON k.class_uuid = r.subject_class_uuid \
         LEFT JOIN drugref.substance_moiety cm ON cm.moiety_uuid = r.co_medication_moiety_uuid \
         LEFT JOIN drugref.substance_class cc ON cc.class_uuid = r.co_medication_class_uuid \
         WHERE r.superseded_by IS NULL AND r.subject_kind = 'class' AND r.verdict = 'holds' \
           AND r.analyte_code = $2 AND m.moiety_uuid = ANY($1) \
         UNION ALL \
         SELECT c.moiety_uuid, r.curated_lab_effect_id, r.subject_class_uuid, k.class_name, \
                k.source, r.direction, r.role, r.co_medication_kind, r.co_medication_uuid, \
                coalesce(cm.display_name, cc.class_name), false, r.verdict \
         FROM drugref.lab_effect_class_no_cover c \
         JOIN drugref.curated_lab_effect r ON r.curated_lab_effect_id = c.curated_lab_effect_id \
         JOIN drugref.substance_class k ON k.class_uuid = r.subject_class_uuid \
         LEFT JOIN drugref.substance_moiety cm ON cm.moiety_uuid = r.co_medication_moiety_uuid \
         LEFT JOIN drugref.substance_class cc ON cc.class_uuid = r.co_medication_class_uuid \
         WHERE c.covered AND c.analyte_code = $2 AND c.moiety_uuid = ANY($1) \
         ORDER BY moiety_uuid, class_name, revision_id",
    )
    .bind(moieties)
    .bind(analyte_code)
    .fetch_all(connection)
    .await?)
}

/// Every live class ruling on the analyte that reaches the drug: each `holds` of a class
/// it is in, and each class `does_not_hold` that covers it (the drug panel's "class
/// rulings" list, #311, issue 321).
pub(crate) async fn reaching_class_rulings(
    connection: &mut PgConnection,
    moiety_uuid: Uuid,
    analyte_code: &str,
) -> Result<Vec<ReachingClassRuling>, AppError> {
    reaching_rows(connection, &[moiety_uuid], analyte_code)
        .await?
        .into_iter()
        .map(ReachingClassRuling::try_from)
        .collect()
}

/// For each member, the live class rulings reaching it (as `reaching_rows` defines it)
/// from classes OTHER than `own_class` (the record's own rulings are its `rulings` list).
pub(crate) async fn other_class_rulings_by_member(
    connection: &mut PgConnection,
    members: &[Uuid],
    analyte_code: &str,
    own_class: Uuid,
) -> Result<HashMap<Uuid, Vec<ReachingClassRuling>>, AppError> {
    let mut others: HashMap<Uuid, Vec<ReachingClassRuling>> = HashMap::new();
    for row in reaching_rows(connection, members, analyte_code).await? {
        if row.class_uuid != own_class {
            others
                .entry(row.moiety_uuid)
                .or_default()
                .push(row.try_into()?);
        }
    }
    Ok(others)
}

/// One member a live class `does_not_hold` does not cover.
#[derive(FromRow)]
struct UncoveredRow {
    revision_id: i64,
    moiety_uuid: Uuid,
    display_name: String,
}

/// For each live `does_not_hold` of `class_uuid` on the analyte (any co-medication), the
/// current members it does not cover (they joined after its snapshot; with no snapshot
/// row, fail closed, every member), read from `drugref.lab_effect_class_no_cover` where
/// NOT `covered` (the cover rule's one home, `db/103`). Only rulings with such a member
/// get an entry, in revision order; members are in name order. Limited to `members` (the record's one membership read), so the list
/// never names a drug the record does not show.
pub(crate) async fn uncovered_by_ruling(
    connection: &mut PgConnection,
    class_uuid: Uuid,
    analyte_code: &str,
    members: &[Uuid],
) -> Result<Vec<UncoveredMembers>, AppError> {
    let rows: Vec<UncoveredRow> = sqlx::query_as(
        "SELECT c.curated_lab_effect_id AS revision_id, c.moiety_uuid, sm.display_name \
         FROM drugref.lab_effect_class_no_cover c \
         JOIN drugref.substance_moiety sm ON sm.moiety_uuid = c.moiety_uuid \
         WHERE c.class_uuid = $1 AND c.analyte_code = $2 AND NOT c.covered \
           AND c.moiety_uuid = ANY($3) \
         ORDER BY c.curated_lab_effect_id, sm.display_name, c.moiety_uuid",
    )
    .bind(class_uuid)
    .bind(analyte_code)
    .bind(members)
    .fetch_all(connection)
    .await?;
    Ok(group_uncovered(rows))
}

/// Group rows sorted by revision into one entry per ruling, keeping the row order.
fn group_uncovered(rows: Vec<UncoveredRow>) -> Vec<UncoveredMembers> {
    let mut grouped: Vec<UncoveredMembers> = Vec::new();
    for row in rows {
        let member = UncoveredMember {
            moiety_uuid: row.moiety_uuid,
            display_name: row.display_name,
        };
        match grouped.last_mut() {
            Some(last) if last.revision_id == row.revision_id => last.members.push(member),
            _ => grouped.push(UncoveredMembers {
                revision_id: row.revision_id,
                members: vec![member],
            }),
        }
    }
    grouped
}

/// What a member's labels say about the analyte. "Labels read, nothing found" and "no
/// label read" are both absence, never a contradiction of the class.
fn member_state(has_readings: bool, label_read: bool) -> MemberState {
    match (has_readings, label_read) {
        (true, _) => MemberState::HasReadings,
        (false, true) => MemberState::LabelsReadNothingFound,
        (false, false) => MemberState::NoLabelRead,
    }
}

/// Assemble one row per member from the per-member maps, members with readings first,
/// then by name (the UUID breaks name ties, so the order is stable).
pub(crate) fn build_members(
    rows: Vec<MemberRow>,
    mut readings: HashMap<Uuid, Vec<MemberReading>>,
    mut own: HashMap<Uuid, Vec<MemberRuling>>,
    mut others: HashMap<Uuid, Vec<ReachingClassRuling>>,
    analyte_code: &str,
) -> Vec<ClassMemberEvidence> {
    let mut members: Vec<ClassMemberEvidence> = rows
        .into_iter()
        .map(|m| {
            let readings = readings.remove(&m.moiety_uuid).unwrap_or_default();
            ClassMemberEvidence {
                state: member_state(!readings.is_empty(), m.label_read),
                drug_target_key: m
                    .has_question
                    .then(|| format!("LABEFFECT:{}:{analyte_code}", m.moiety_uuid)),
                own_rulings: own.remove(&m.moiety_uuid).unwrap_or_default(),
                other_class_rulings: others.remove(&m.moiety_uuid).unwrap_or_default(),
                moiety_uuid: m.moiety_uuid,
                display_name: m.display_name,
                readings,
            }
        })
        .collect();
    members.sort_by(|a, b| {
        (a.readings.is_empty(), &a.display_name, a.moiety_uuid).cmp(&(
            b.readings.is_empty(),
            &b.display_name,
            b.moiety_uuid,
        ))
    });
    members
}

#[cfg(test)]
mod tests {
    use super::*;
    use reviewer_domain::{CoMedication, LabEffectDirection};

    /// A member row with no question.
    fn row(name: &str, label_read: bool) -> MemberRow {
        MemberRow {
            moiety_uuid: Uuid::new_v4(),
            display_name: name.into(),
            label_read,
            has_question: false,
        }
    }

    /// States come from readings first, then whether a label was read; members with
    /// readings sort first, the rest by name.
    #[test]
    fn members_get_their_state_and_a_stable_order() {
        let (a, b, c) = (row("a", false), row("b", true), row("z", false));
        let z_uuid = c.moiety_uuid;
        let reading = MemberReading {
            direction: LabEffectDirection::High,
            role_read: "causes".into(),
            co_medication: CoMedication::None,
            label_count: 1,
            strongest_section: "warnings".into(),
        };
        let readings = HashMap::from([(z_uuid, vec![reading])]);
        let members = build_members(
            vec![a, b, c],
            readings,
            HashMap::new(),
            HashMap::new(),
            "potassium",
        );
        let order: Vec<_> = members.iter().map(|m| m.display_name.as_str()).collect();
        assert_eq!(order, ["z", "a", "b"]);
        let states: Vec<_> = members.iter().map(|m| m.state).collect();
        assert_eq!(
            states,
            [
                MemberState::HasReadings,
                MemberState::NoLabelRead,
                MemberState::LabelsReadNothingFound
            ]
        );
    }

    /// Rows sorted by revision become one entry per ruling, members in row order.
    #[test]
    fn uncovered_rows_group_per_ruling() {
        let row = |revision_id, name: &str| UncoveredRow {
            revision_id,
            moiety_uuid: Uuid::new_v4(),
            display_name: name.into(),
        };
        let grouped = group_uncovered(vec![row(3, "a"), row(3, "b"), row(8, "c")]);
        let shape: Vec<(i64, Vec<&str>)> = grouped
            .iter()
            .map(|g| {
                let names = g.members.iter().map(|m| m.display_name.as_str()).collect();
                (g.revision_id, names)
            })
            .collect();
        assert_eq!(shape, [(3, vec!["a", "b"]), (8, vec!["c"])]);
        assert!(group_uncovered(Vec::new()).is_empty());
    }
}
