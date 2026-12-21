//! Wire types for the "no effect" preview (#321): before a `does_not_hold` ruling is
//! written, the service names every drug the write would leave ruled out on all four
//! roles (drugref's only "no effect"), so the reviewer decides with the consequence in view.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{LabEffectDirection, LabEffectRole};

/// How well one drug and direction are covered across the four roles.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageState {
    /// A direction is stated for at least one role.
    Stated,
    /// A ruling says the effect cannot be established.
    CannotEstablish,
    /// All four roles are ruled out: drugref's "no effect".
    RuledNoEffect,
    /// Labels were read and nothing was found.
    ExaminedNothingFound,
    /// No label for the drug has been read.
    NotExamined,
}

/// Where a ruled-out role comes from.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoleSource {
    /// The ruling being previewed.
    ThisRuling,
    /// The drug's own live ruling.
    #[serde(rename_all = "camelCase")]
    OwnRuling {
        /// Revision of that ruling.
        revision_id: i64,
    },
    /// A live ruling of a class the drug belongs to.
    #[serde(rename_all = "camelCase")]
    ClassRuling {
        /// Revision of the class ruling.
        revision_id: i64,
        /// The ruling's class.
        class_uuid: Uuid,
        /// Display name of the class.
        class_name: String,
    },
}

/// One role found ruled out for a drug, and why.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleRuledOut {
    /// The role ruled out.
    pub role: LabEffectRole,
    /// The ruling that rules it out.
    pub source: RoleSource,
}

/// A drug the write would leave with a state it did not have.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEffectGain {
    /// The drug.
    pub moiety_uuid: Uuid,
    /// Display name of the drug.
    pub display_name: String,
    /// Direction concerned: `high` or `low` only.
    pub direction: LabEffectDirection,
    /// The drug's state after the write: `ruled_no_effect` means "no effect" at once;
    /// anything else means the roles are ruled out but something masks the result.
    pub state_after: CoverageState,
    /// False when no label was read for this drug.
    pub label_read: bool,
    /// One entry per ruling that rules a role out, so each of the four roles appears at
    /// least once and a role ruled out by several rulings appears once per ruling (none is
    /// hidden). Ordered by role (causes, more dangerous, monitoring, interferes), then
    /// within a role `ThisRuling` first, then `OwnRuling`, then `ClassRuling`, then by
    /// revision id.
    pub roles: Vec<RoleRuledOut>,
}

/// A drug that stops being "no effect" because of the write.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEffectLoss {
    /// The drug.
    pub moiety_uuid: Uuid,
    /// Display name of the drug.
    pub display_name: String,
    /// Direction concerned: `high` or `low` only.
    pub direction: LabEffectDirection,
}

/// What a class already has ruled out in one direction.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassStanding {
    /// Direction concerned.
    pub direction: LabEffectDirection,
    /// Roles the class's live rulings already rule out in that direction.
    pub ruled_out_roles: Vec<LabEffectRole>,
}

/// The consequence of a `does_not_hold` ruling, computed before anything is written.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoEffectPreview {
    /// True for a `does_not_hold` with no co-medication, the only kind that counts.
    pub counts: bool,
    /// True when the write would write nothing.
    pub unchanged: bool,
    /// Class previews only: the standing for `[high, low]`; `None` for a drug preview.
    pub standing: Option<Vec<ClassStanding>>,
    /// Drugs the write newly leaves ruled out.
    pub gains: Vec<NoEffectGain>,
    /// Drugs whose four roles were ALREADY ruled out and that the write newly leaves
    /// reading "no effect", because it removes what masked them: it takes back or
    /// revises a "holds" or a "cannot be established", or answers the last open label
    /// reading (issue 395). Every entry's `state_after` is `ruled_no_effect`; a (drug,
    /// direction) pair is never in both `gains` and `unmasked`, though one drug can be,
    /// once per direction. `None` only when decoded from a service older than this
    /// field, which never looked: the screen must then say so.
    #[serde(default)]
    pub unmasked: Option<Vec<NoEffectGain>>,
    /// Drugs that stop being "no effect".
    pub losses: Vec<NoEffectLoss>,
    /// Digest of `gains` and `unmasked` that the write must echo back as
    /// `expectedNoEffectDigest`.
    pub digest: String,
}

/// A current class member a live `does_not_hold` does not cover (it joined after the
/// ruling's reach snapshot).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UncoveredMember {
    /// The member.
    pub moiety_uuid: Uuid,
    /// Display name of the member.
    pub display_name: String,
}

/// Members that joined a class after one of its live `does_not_hold` rulings was
/// written, so that ruling does not cover them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UncoveredMembers {
    /// Revision of the class `does_not_hold` ruling.
    pub revision_id: i64,
    /// The members it does not cover.
    pub members: Vec<UncoveredMember>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ApiErrorCode;
    use serde_json::json;

    #[test]
    fn class_ruling_source_is_tagged_with_its_kind() {
        let source = RoleSource::ClassRuling {
            revision_id: 7,
            class_uuid: "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25".parse().unwrap(),
            class_name: "Thiazide Diuretic".into(),
        };
        let wire = serde_json::to_value(&source).unwrap();
        assert_eq!(wire["kind"], "class_ruling");
        assert_eq!(wire["revisionId"], 7);
        assert_eq!(
            serde_json::to_value(RoleSource::ThisRuling).unwrap(),
            json!({"kind": "this_ruling"})
        );
        // The TypeScript mirror (noEffectTypes.ts) reads `{ kind: "own_ruling"; revisionId }`.
        assert_eq!(
            serde_json::to_value(RoleSource::OwnRuling { revision_id: 17 }).unwrap(),
            json!({"kind": "own_ruling", "revisionId": 17})
        );
        assert_eq!(serde_json::from_value::<RoleSource>(wire).unwrap(), source);
    }

    #[test]
    fn coverage_states_and_the_error_code_have_stable_spellings() {
        assert_eq!(
            serde_json::to_value(CoverageState::ExaminedNothingFound).unwrap(),
            json!("examined_nothing_found")
        );
        assert_eq!(
            serde_json::to_value(ApiErrorCode::NoEffectChanged).unwrap(),
            json!("no_effect_changed")
        );
        assert_eq!(
            serde_json::to_value(ApiErrorCode::RecordedNotReloaded).unwrap(),
            json!("recorded_not_reloaded")
        );
    }

    #[test]
    fn an_older_class_record_without_uncovered_decodes_to_none() {
        // `uncovered` is Option: an older service never sent it.
        let wire = json!({
            "targetKey": "k", "classUuid": "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25",
            "className": "C", "classSource": "S", "conceptType": null,
            "analyteCode": "potassium", "analyteName": "Potassium", "analytes": [],
            "memberCount": 0, "members": [], "reachDigest": "d",
            "nextReviewedAgainst": null, "rulings": []
        });
        let record: crate::ClassLabEffectRecord = serde_json::from_value(wire).unwrap();
        assert_eq!(record.uncovered, None);
    }

    /// Issue 395: a preview from a service older than `unmasked` decodes to `None`
    /// ("never looked"), which is not the empty list ("looked, none"); the app says
    /// "unavailable" for the first.
    #[test]
    fn an_older_preview_without_unmasked_decodes_to_none() {
        let mut wire = json!({
            "counts": true, "unchanged": false, "standing": null,
            "gains": [], "losses": [], "digest": "d"
        });
        let older: NoEffectPreview = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(older.unmasked, None);
        wire["unmasked"] = json!([]);
        let current: NoEffectPreview = serde_json::from_value(wire).unwrap();
        assert_eq!(current.unmasked, Some(Vec::new()));
        assert_eq!(
            serde_json::to_value(&older).unwrap()["unmasked"],
            json!(null)
        );
    }
}
