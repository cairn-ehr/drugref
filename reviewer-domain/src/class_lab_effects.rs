//! Wire types for class-subject lab-effect rulings (#294): a reviewer rules once for a
//! whole drug class and analyte, seeing every member's label evidence.
//!
//! A class target key is `LABCLASS:<class uuid>:<analyte code>`. From the reviewer app a
//! class ruling is `holds` or `withdrawn` (db/095); a drug ruling can be withdrawn too
//! (db/096), under the same `check_withdrawal` rule.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::lab_effects::{check_method_and_onset, check_withdrawal, is_analyte_code};
use crate::no_effect::UncoveredMembers;
use crate::{
    CoMedication, LabEffectDirection, LabEffectRole, LabEffectRuling, LabEffectVerdict,
    ValidationError,
};

/// Prefix of a class lab-effect target key: `LABCLASS:<class uuid>:<analyte code>`.
pub const CLASS_LAB_EFFECT_KEY_PREFIX: &str = "LABCLASS:";

/// A parsed class lab-effect target key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClassLabEffectTarget {
    /// The class the ruling is about.
    pub class_uuid: Uuid,
    /// The analyte, as a lowercase vocabulary code.
    pub analyte_code: String,
}

impl ClassLabEffectTarget {
    /// Parse exactly `LABCLASS:<uuid>:<code>`: lowercase hyphenated UUID, `[a-z0-9_]+` code.
    pub fn parse_target_key(key: &str) -> Result<Self, ValidationError> {
        let invalid =
            || ValidationError("targetKey is not a canonical class lab-effect key".into());
        let body = key
            .strip_prefix(CLASS_LAB_EFFECT_KEY_PREFIX)
            .ok_or_else(invalid)?;
        let (uuid, code) = body.split_once(':').ok_or_else(invalid)?;
        let class_uuid = Uuid::parse_str(uuid).map_err(|_| invalid())?;
        // Only the lowercase hyphenated form matches the registered key and its signing lock.
        if !is_analyte_code(code) || class_uuid.to_string() != uuid {
            return Err(invalid());
        }
        Ok(Self {
            class_uuid,
            analyte_code: code.into(),
        })
    }

    /// Render the canonical key.
    pub fn target_key(&self) -> String {
        format!(
            "{CLASS_LAB_EFFECT_KEY_PREFIX}{}:{}",
            self.class_uuid, self.analyte_code
        )
    }
}

/// Query string of the class search endpoint.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSearchQuery {
    /// Literal text to look for in class names.
    pub q: String,
}

/// One class found by a search.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSearchResult {
    /// The class.
    pub class_uuid: Uuid,
    /// Display name.
    pub class_name: String,
    /// Source vocabulary the class comes from.
    pub source: String,
    /// The source's concept type, when it has one.
    pub concept_type: Option<String>,
    /// Number of member moieties.
    pub member_count: i64,
}

/// Class search results.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassSearchResponse {
    /// Matching classes.
    pub classes: Vec<ClassSearchResult>,
    /// Whether more matched than were returned.
    pub truncated: bool,
}

/// Query string of the class lab-effect record endpoint.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassLabEffectRecordQuery {
    /// The class.
    pub class_uuid: Uuid,
    /// Analyte vocabulary code; absent = the service picks: the analyte with readings from
    /// the most members, or with no reading at all the class's standing ruling's.
    pub analyte_code: Option<String>,
}

/// What a class member's labels say about the analyte.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberState {
    /// At least one label reading names the analyte.
    HasReadings,
    /// Labels were read and none named the analyte.
    LabelsReadNothingFound,
    /// No label for the member has been read.
    NoLabelRead,
}

/// One label reading of a member, collapsed to what the class reviewer needs.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberReading {
    /// Direction the label states.
    pub direction: LabEffectDirection,
    /// Role the reader inferred.
    pub role_read: String,
    /// Co-medication the label names.
    pub co_medication: CoMedication,
    /// Number of labels supporting it.
    pub label_count: i64,
    /// The strongest label section supporting it.
    pub strongest_section: String,
}

/// A member's own live ruling.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberRuling {
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// The finding.
    pub verdict: LabEffectVerdict,
}

/// A live class ruling that reaches a drug.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReachingClassRuling {
    /// Revision of the class ruling.
    pub revision_id: i64,
    /// The ruling's class.
    pub class_uuid: Uuid,
    /// Display name of the class.
    pub class_name: String,
    /// Source vocabulary of the class.
    pub class_source: String,
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// Display name of the co-medication.
    pub co_medication_name: Option<String>,
    /// Whether the drug's own ruling carves it out of the class ruling.
    pub carved_out: bool,
    /// The class ruling's finding. `None`: an older service did not send it, meaning
    /// `holds`.
    #[serde(default)]
    pub verdict: Option<LabEffectVerdict>,
}

/// Everything known about one class member for one analyte.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassMemberEvidence {
    /// The member moiety.
    pub moiety_uuid: Uuid,
    /// Display name.
    pub display_name: String,
    /// What the member's labels say.
    pub state: MemberState,
    /// Its label readings.
    pub readings: Vec<MemberReading>,
    /// Its own live rulings (a withdrawn one states nothing and is left out).
    pub own_rulings: Vec<MemberRuling>,
    /// Other classes' rulings that reach it.
    pub other_class_rulings: Vec<ReachingClassRuling>,
    /// The registered `LABEFFECT:` key, when the member's question exists.
    pub drug_target_key: Option<String>,
}

/// One analyte of the vocabulary, with how many of the class's members have a label
/// reading on it (0 when none).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyteChoice {
    /// Analyte vocabulary code.
    pub analyte_code: String,
    /// Display name.
    pub analyte_name: String,
    /// Members with at least one reading of it.
    pub members_with_readings: i64,
}

/// Everything the reviewer needs to rule on one class and analyte.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassLabEffectRecord {
    /// Canonical `LABCLASS:` key.
    pub target_key: String,
    /// The class.
    pub class_uuid: Uuid,
    /// Display name.
    pub class_name: String,
    /// Source vocabulary of the class.
    pub class_source: String,
    /// The source's concept type, when it has one.
    pub concept_type: Option<String>,
    /// Analyte vocabulary code.
    pub analyte_code: String,
    /// Display name of the analyte.
    pub analyte_name: String,
    /// Every analyte, with how many members have a label reading on it.
    pub analytes: Vec<AnalyteChoice>,
    /// Number of members.
    pub member_count: i64,
    /// Every member (uncapped; the summary needs them all, the GUI pages the display).
    pub members: Vec<ClassMemberEvidence>,
    /// Digest (md5) of the sorted member UUIDs; a `holds` write must echo it back.
    pub reach_digest: String,
    /// Release a new ruling would be made against.
    pub next_reviewed_against: Option<String>,
    /// Ruling history, oldest first.
    pub rulings: Vec<LabEffectRuling>,
    /// Members each live class `does_not_hold` does not cover, one entry per ruling that
    /// has any. `None`: an older service did not send it.
    #[serde(default)]
    pub uncovered: Option<Vec<UncoveredMembers>>,
}

/// A reviewer's class-level ruling: `holds`, `does_not_hold`, or taking one back
/// (`withdrawn`).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateClassLabEffectRulingRequest {
    /// The class.
    pub class_uuid: Uuid,
    /// Analyte vocabulary code.
    pub analyte_code: String,
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// The finding: `holds`, `does_not_hold` or `withdrawn`.
    pub verdict: LabEffectVerdict,
    /// Earliest onset, in days after starting the drug.
    pub onset_min_days: Option<i32>,
    /// Latest onset, in days after starting the drug.
    pub onset_max_days: Option<i32>,
    /// Assay method affected; only meaningful for `interferes`.
    pub method: Option<String>,
    /// Revision the reviewer saw as current; required to withdraw.
    pub expected_revision_id: Option<i64>,
    /// Reach digest the reviewer saw; required for `holds` and `does_not_hold`, ignored
    /// for `withdrawn`
    /// (a membership change never blocks taking a ruling back).
    pub expected_reach_digest: Option<String>,
    /// `NoEffectPreview::digest` the reviewer saw; the write is refused with
    /// `no_effect_changed` when the preview would now differ. `None`: not sent (older
    /// client).
    #[serde(default)]
    pub expected_no_effect_digest: Option<String>,
}

impl CreateClassLabEffectRulingRequest {
    /// Check the analyte code's shape (as the class key does), the verdict and the fields
    /// it needs, then the method and onset rules shared with drug rulings. `holds` and
    /// `does_not_hold` need the reach digest; `withdrawn` needs the revision being taken back and carries no
    /// onset or method.
    pub fn validate(mut self) -> Result<Self, ValidationError> {
        if !is_analyte_code(&self.analyte_code) {
            return Err(ValidationError(
                "analyteCode must be a lowercase [a-z0-9_] vocabulary code".into(),
            ));
        }
        match self.verdict {
            LabEffectVerdict::Holds | LabEffectVerdict::DoesNotHold => {
                if self
                    .expected_reach_digest
                    .as_deref()
                    .is_none_or(str::is_empty)
                {
                    return Err(ValidationError(
                        "expectedReachDigest is required for holds and does_not_hold".into(),
                    ));
                }
            }
            LabEffectVerdict::Withdrawn => check_withdrawal(
                self.expected_revision_id,
                self.onset_min_days,
                self.onset_max_days,
                &self.method,
            )?,
            _ => {
                return Err(ValidationError(
                    "class rulings are holds, does_not_hold or withdrawn".into(),
                ))
            }
        }
        check_method_and_onset(
            self.role,
            &mut self.method,
            self.onset_min_days,
            self.onset_max_days,
        )?;
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::validated_target_key;
    use crate::ReviewKind;
    use serde_json::json;

    const CLASS: &str = "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25";

    fn request() -> CreateClassLabEffectRulingRequest {
        CreateClassLabEffectRulingRequest {
            class_uuid: CLASS.parse().unwrap(),
            analyte_code: "potassium".into(),
            direction: LabEffectDirection::High,
            role: LabEffectRole::Causes,
            co_medication: CoMedication::None,
            verdict: LabEffectVerdict::Holds,
            onset_min_days: None,
            onset_max_days: None,
            method: None,
            expected_revision_id: None,
            expected_reach_digest: Some("abc".into()),
            expected_no_effect_digest: None,
        }
    }

    #[test]
    fn class_target_key_parses_only_the_canonical_shape() {
        let target = ClassLabEffectTarget::parse_target_key(&format!("LABCLASS:{CLASS}:potassium"))
            .expect("canonical key");
        assert_eq!(target.class_uuid.to_string(), CLASS);
        assert_eq!(target.target_key(), format!("LABCLASS:{CLASS}:potassium"));
        for bad in [
            "LABCLASS:not-a-uuid:potassium".to_string(),
            format!("LABCLASS:{CLASS}:"),
            format!("LABCLASS:{CLASS}:Potassium"),
            format!("LABEFFECT:{CLASS}:potassium"),
            format!("LABCLASS:{}:potassium", CLASS.to_uppercase()),
            format!("LABCLASS:{}:potassium", CLASS.replace('-', "")),
            format!("LABCLASS:{{{CLASS}}}:potassium"),
        ] {
            assert!(
                ClassLabEffectTarget::parse_target_key(&bad).is_err(),
                "{bad}"
            );
        }
        assert!(validated_target_key(
            ReviewKind::ClassLabEffect,
            &format!(" LABCLASS:{CLASS}:inr ")
        )
        .is_ok());
        assert!(validated_target_key(ReviewKind::ClassLabEffect, "LABEFFECT:a:b").is_err());
    }

    #[test]
    fn class_request_accepts_holds_does_not_hold_and_withdrawn() {
        let mut input = request();
        input.verdict = LabEffectVerdict::CannotEstablish;
        assert!(input.validate().is_err(), "cannot_establish is refused");
        let mut input = request();
        input.verdict = LabEffectVerdict::DoesNotHold;
        assert!(input.clone().validate().is_ok());
        input.expected_reach_digest = None;
        let refusal = input.validate().expect_err("no digest");
        assert_eq!(
            refusal.0,
            "expectedReachDigest is required for holds and does_not_hold"
        );
        assert!(request().validate().is_ok());
    }

    #[test]
    fn old_json_without_the_new_fields_still_decodes() {
        let mut wire = serde_json::to_value(request()).unwrap();
        wire.as_object_mut()
            .unwrap()
            .remove("expectedNoEffectDigest");
        let decoded: CreateClassLabEffectRulingRequest = serde_json::from_value(wire).unwrap();
        assert_eq!(decoded.expected_no_effect_digest, None);
        let ruling: ReachingClassRuling = serde_json::from_value(json!({
            "revisionId": 1, "classUuid": CLASS, "className": "C", "classSource": "S",
            "direction": "high", "role": "causes", "coMedication": {"kind": "none"},
            "coMedicationName": null, "carvedOut": false
        }))
        .unwrap();
        assert_eq!(ruling.verdict, None);
    }

    #[test]
    fn withdrawal_needs_an_expected_revision_and_no_onset_or_method() {
        let mut input = request();
        input.verdict = LabEffectVerdict::Withdrawn;
        input.expected_reach_digest = None;
        assert!(input.clone().validate().is_err(), "no revision");
        input.expected_revision_id = Some(7);
        assert!(input.clone().validate().is_ok());
        let mut with_onset = input.clone();
        with_onset.onset_min_days = Some(1);
        assert!(with_onset.validate().is_err());
        input.role = LabEffectRole::Interferes;
        input.method = Some("immunoassay".into());
        assert!(input.validate().is_err());
    }

    #[test]
    fn holds_needs_an_expected_reach_digest() {
        let mut input = request();
        input.expected_reach_digest = None;
        assert!(input.clone().validate().is_err());
        input.expected_reach_digest = Some(String::new());
        assert!(input.validate().is_err());
    }

    #[test]
    fn class_request_needs_a_canonical_analyte_code() {
        for code in ["", "Potassium", "potassium ", "k+", "po-tassium"] {
            let mut input = request();
            input.analyte_code = code.into();
            assert!(input.validate().is_err(), "{code:?} accepted");
        }
        let mut input = request();
        input.analyte_code = "inr_2".into();
        assert!(input.validate().is_ok());
    }

    #[test]
    fn class_request_shares_the_drug_method_and_onset_rules() {
        let mut input = request();
        input.method = Some("immunoassay".into());
        assert!(input.clone().validate().is_err(), "method needs interferes");
        input.role = LabEffectRole::Interferes;
        assert!(input.clone().validate().is_ok());
        input.method = Some("é".repeat(crate::decisions::CLINICAL_PROSE_MAX_LENGTH + 1));
        assert!(input.validate().is_err(), "prose bound");
        let mut onset = request();
        onset.onset_min_days = Some(10);
        onset.onset_max_days = Some(3);
        assert!(onset.clone().validate().is_err(), "ordered");
        onset.onset_min_days = Some(-1);
        onset.onset_max_days = None;
        assert!(onset.validate().is_err(), "non-negative");
    }

    #[test]
    fn class_wire_spellings_are_stable() {
        assert_eq!(
            serde_json::to_value(ReviewKind::ClassLabEffect).unwrap(),
            json!("class_lab_effect")
        );
        assert_eq!(
            serde_json::to_value(MemberState::LabelsReadNothingFound).unwrap(),
            json!("labels_read_nothing_found")
        );
        assert_eq!(
            serde_json::to_value(LabEffectVerdict::Withdrawn).unwrap(),
            json!("withdrawn")
        );
        assert_eq!(ReviewKind::ClassLabEffect.as_str(), "class_lab_effect");
    }
}
