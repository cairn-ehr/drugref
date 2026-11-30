//! Wire types for ruling on lab-effect claims (a drug's effect on a lab analyte).
//!
//! The vocabularies mirror the CHECK constraints on `drugref.curated_lab_effect`
//! (db/090; db/095 adds the class-only `withdrawn` verdict), so a request that passes
//! here cannot trip a CHECK constraint; foreign keys (an unknown analyte or
//! co-medication) are still checked by the database.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{decisions::normalised_optional, SignatureStatus, ValidationError};

/// Prefix of a lab-effect target key: `LABEFFECT:<moiety uuid>:<analyte code>`.
pub(crate) const LAB_EFFECT_KEY_PREFIX: &str = "LABEFFECT:";

/// Define a closed snake_case vocabulary with `as_str` and `parse` over one spelling table.
macro_rules! vocabulary {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Return the stable database and wire spelling.
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            /// Parse the stable spelling; `None` for anything else.
            pub fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

vocabulary! {
    /// Which way the drug moves the analyte.
    LabEffectDirection {
        /// The analyte rises.
        High => "high",
        /// The analyte falls.
        Low => "low",
        /// The label names the analyte without a direction.
        Unspecified => "unspecified",
    }
}

vocabulary! {
    /// What the label's statement means clinically.
    LabEffectRole {
        /// The drug changes the analyte's true level.
        Causes => "causes",
        /// An existing abnormality is more dangerous with the drug.
        MoreDangerous => "more_dangerous",
        /// The analyte should be monitored on the drug.
        Monitoring => "monitoring",
        /// The drug disturbs the measurement, not the patient.
        Interferes => "interferes",
    }
}

vocabulary! {
    /// The reviewer's finding on the claim.
    LabEffectVerdict {
        /// The label supports the claim.
        Holds => "holds",
        /// The label does not support the claim.
        DoesNotHold => "does_not_hold",
        /// The label cannot settle the question.
        CannotEstablish => "cannot_establish",
        /// A class-level ruling the reviewer has taken back (class rows only).
        Withdrawn => "withdrawn",
    }
}

/// The co-medication a lab effect depends on, if any.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CoMedication {
    /// The effect holds on the drug alone.
    None,
    /// The effect needs one specific co-prescribed moiety.
    Moiety {
        /// The co-prescribed moiety.
        uuid: Uuid,
    },
    /// The effect needs a co-prescribed member of one class.
    Class {
        /// The co-prescribed class.
        uuid: Uuid,
    },
}

/// A parsed lab-effect target key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LabEffectTarget {
    /// The drug the claim is about.
    pub moiety_uuid: Uuid,
    /// The analyte, as a lowercase vocabulary code.
    pub analyte_code: String,
}

impl LabEffectTarget {
    /// Parse exactly `LABEFFECT:<uuid>:<code>`, with a non-empty `[a-z0-9_]+` code.
    pub fn parse_target_key(key: &str) -> Result<Self, ValidationError> {
        let invalid = || ValidationError("targetKey is not a canonical lab-effect key".into());
        let body = key
            .strip_prefix(LAB_EFFECT_KEY_PREFIX)
            .ok_or_else(invalid)?;
        let (uuid, code) = body.split_once(':').ok_or_else(invalid)?;
        if !is_analyte_code(code) {
            return Err(invalid());
        }
        let moiety_uuid = Uuid::parse_str(uuid).map_err(|_| invalid())?;
        // `parse_str` also takes uppercase, unhyphenated and braced spellings; only the
        // lowercase hyphenated form matches the registered `gap_key` and its signing lock.
        if moiety_uuid.to_string() != uuid {
            return Err(invalid());
        }
        Ok(Self {
            moiety_uuid,
            analyte_code: code.into(),
        })
    }
}

/// Whether `code` has the analyte vocabulary's shape, non-empty `[a-z0-9_]+`: the one
/// check behind both target keys and the class ruling request.
pub(crate) fn is_analyte_code(code: &str) -> bool {
    !code.is_empty()
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Trim `method` (blank = none, prose-bounded) and check the method and onset rules the
/// database enforces; shared by the drug and class ruling requests.
pub(crate) fn check_method_and_onset(
    role: LabEffectRole,
    method: &mut Option<String>,
    onset_min_days: Option<i32>,
    onset_max_days: Option<i32>,
) -> Result<(), ValidationError> {
    *method = normalised_optional("method", method.take())?;
    if method.is_some() && role != LabEffectRole::Interferes {
        return Err(ValidationError(
            "method applies only to an interferes ruling".into(),
        ));
    }
    if onset_min_days.is_some_and(|d| d < 0) || onset_max_days.is_some_and(|d| d < 0) {
        return Err(ValidationError("onset days must not be negative".into()));
    }
    if let (Some(min), Some(max)) = (onset_min_days, onset_max_days) {
        if min > max {
            return Err(ValidationError(
                "onsetMinDays must not exceed onsetMaxDays".into(),
            ));
        }
    }
    Ok(())
}

/// A reviewer's ruling on one lab-effect claim.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateLabEffectRulingRequest {
    /// Canonical `LABEFFECT:<moiety uuid>:<analyte code>` key.
    pub target_key: String,
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// The finding.
    pub verdict: LabEffectVerdict,
    /// Earliest onset, in days after starting the drug.
    pub onset_min_days: Option<i32>,
    /// Latest onset, in days after starting the drug.
    pub onset_max_days: Option<i32>,
    /// Assay method affected; only meaningful for `interferes`.
    pub method: Option<String>,
    /// Revision the reviewer saw as current, for optimistic concurrency.
    pub expected_revision_id: Option<i64>,
}

impl CreateLabEffectRulingRequest {
    /// Check the key shape and the constraints the database enforces; trim `method`
    /// (blank = none) and bound it like the decisions' other clinical prose.
    pub fn validate(mut self) -> Result<Self, ValidationError> {
        self.target_key = self.target_key.trim().to_string();
        LabEffectTarget::parse_target_key(&self.target_key)?;
        if self.verdict == LabEffectVerdict::Withdrawn {
            return Err(ValidationError(
                "withdrawn applies only to class rulings".into(),
            ));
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

/// One open (not yet fully ruled) reading of a label's lab-effect claim.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabEffectReading {
    /// Direction the label states.
    pub direction: LabEffectDirection,
    /// Role the reader inferred.
    pub role_read: String,
    /// Co-medication the label names.
    pub co_medication: CoMedication,
    /// Display name of the co-medication.
    pub co_medication_name: Option<String>,
    /// Directions still unruled for this reading.
    pub open_directions: Vec<String>,
    /// The strongest label section supporting it, e.g. `warnings_and_cautions`.
    pub strongest_section: String,
    /// Rank of the best label section supporting it (lower is stronger).
    pub section_rank: i32,
    /// Number of labels supporting it.
    pub label_count: i64,
}

/// One quoted piece of label evidence behind a lab-effect claim.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabEffectEvidence {
    /// Label set identifier.
    pub set_id: String,
    /// Label version.
    pub version: String,
    /// Label section.
    pub section: String,
    /// Matched vocabulary term.
    pub term_id: String,
    /// Role the reader inferred.
    pub role_read: String,
    /// Role a rule assigned, when one did.
    pub role_rule: Option<String>,
    /// Direction the label states.
    pub direction: LabEffectDirection,
    /// Co-medication the label names.
    pub co_medication: CoMedication,
    /// The label text around the match.
    pub quote_text: Option<String>,
    /// Offset of the match inside `quote_text`.
    pub span_start_in_quote: Option<i32>,
    /// Length of the match.
    pub span_length: i32,
}

/// One immutable ruling revision on a lab-effect claim.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabEffectRuling {
    /// Immutable revision identifier.
    pub revision_id: i64,
    /// Direction ruled on.
    pub direction: LabEffectDirection,
    /// Role ruled on.
    pub role: LabEffectRole,
    /// Co-medication condition ruled on.
    pub co_medication: CoMedication,
    /// Display name of the co-medication.
    pub co_medication_name: Option<String>,
    /// The finding.
    pub verdict: LabEffectVerdict,
    /// Earliest onset in days.
    pub onset_min_days: Option<i32>,
    /// Latest onset in days.
    pub onset_max_days: Option<i32>,
    /// Assay method affected, for interference.
    pub method: Option<String>,
    /// Reviewer display label.
    pub reviewed_by: String,
    /// Release the ruling was made against.
    pub reviewed_against: String,
    /// RFC 3339 review time.
    pub reviewed_at: String,
    /// Later revision that replaced this one.
    pub superseded_by: Option<i64>,
    /// Detached-signature status.
    pub signature_status: SignatureStatus,
}

/// Query string of `GET /v1/lab-effect-record`, shared by the service route and the native client.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabEffectRecordQuery {
    /// Canonical `LABEFFECT:<moiety uuid>:<analyte code>` key of the pair.
    pub target_key: String,
}

/// Everything the reviewer needs to rule on one drug and analyte.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LabEffectRecord {
    /// Canonical target key.
    pub target_key: String,
    /// The drug.
    pub moiety_uuid: Uuid,
    /// Display name of the drug.
    pub subject_name: String,
    /// Analyte vocabulary code.
    pub analyte_code: String,
    /// Display name of the analyte.
    pub analyte_name: String,
    /// Open-question UUID the rulings answer.
    pub question_uuid: Uuid,
    /// Release a new ruling would be made against.
    pub next_reviewed_against: Option<String>,
    /// Readings still awaiting a ruling.
    pub open_readings: Vec<LabEffectReading>,
    /// Quoted label evidence, possibly truncated.
    pub evidence: Vec<LabEffectEvidence>,
    /// Whether `evidence` was cut short.
    pub evidence_truncated: bool,
    /// Ruling history, oldest first.
    pub rulings: Vec<LabEffectRuling>,
    /// Class rulings that reach this drug (#311); empty when none or from an older service.
    #[serde(default)]
    pub class_rulings: Vec<crate::ReachingClassRuling>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{records::validated_target_key, ReviewKind};
    use serde_json::json;

    const MOIETY: &str = "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25";

    #[test]
    fn record_query_serialises_to_camel_case() {
        let query = LabEffectRecordQuery {
            target_key: "k".into(),
        };
        assert_eq!(
            serde_json::to_value(query).unwrap(),
            json!({"targetKey": "k"})
        );
    }

    fn request() -> CreateLabEffectRulingRequest {
        CreateLabEffectRulingRequest {
            target_key: format!("LABEFFECT:{MOIETY}:potassium"),
            direction: LabEffectDirection::High,
            role: LabEffectRole::Causes,
            co_medication: CoMedication::None,
            verdict: LabEffectVerdict::Holds,
            onset_min_days: None,
            onset_max_days: None,
            method: None,
            expected_revision_id: None,
        }
    }

    /// The one canonical key shape parses; everything else is refused.
    #[test]
    fn target_key_parses_only_the_canonical_shape() {
        let target = LabEffectTarget::parse_target_key(&format!("LABEFFECT:{MOIETY}:potassium"))
            .expect("canonical key");
        assert_eq!(target.moiety_uuid.to_string(), MOIETY);
        assert_eq!(target.analyte_code, "potassium");
        for bad in [
            "LABEFFECT:not-a-uuid:potassium".to_string(),
            format!("LABEFFECT:{MOIETY}:"),
            format!("LABEFFECT:{MOIETY}:Potassium"),
            format!("MOIETY:{MOIETY}/CONDITION:{MOIETY}"),
            format!("LABEFFECT:{}:potassium", MOIETY.to_uppercase()),
            format!("LABEFFECT:{}:potassium", MOIETY.replace('-', "")),
            format!("LABEFFECT:{{{MOIETY}}}:potassium"),
        ] {
            assert!(LabEffectTarget::parse_target_key(&bad).is_err(), "{bad}");
        }
    }

    /// Method belongs to interference rulings only.
    #[test]
    fn method_is_refused_unless_the_role_interferes() {
        let mut input = request();
        input.method = Some("immunoassay".into());
        assert!(input.clone().validate().is_err());
        input.role = LabEffectRole::Interferes;
        assert_eq!(
            input.validate().expect("interferes").method.as_deref(),
            Some("immunoassay")
        );
    }

    /// Onset must be non-negative and ordered; equal bounds are fine.
    #[test]
    fn onset_bounds_are_ordered_and_non_negative() {
        let mut input = request();
        input.onset_min_days = Some(10);
        input.onset_max_days = Some(3);
        assert!(input.clone().validate().is_err());
        input.onset_min_days = Some(-1);
        input.onset_max_days = None;
        assert!(input.clone().validate().is_err());
        input.onset_min_days = Some(3);
        input.onset_max_days = Some(3);
        assert!(input.validate().is_ok());
    }

    /// A blank method is no method.
    #[test]
    fn blank_method_becomes_none() {
        let mut input = request();
        input.role = LabEffectRole::Interferes;
        input.method = Some("  ".into());
        assert_eq!(input.validate().expect("valid").method, None);
    }

    /// Method is prose: it shares the decisions' clinical-prose bound, counted in characters.
    #[test]
    fn method_longer_than_the_prose_bound_is_refused() {
        let mut input = request();
        input.role = LabEffectRole::Interferes;
        input.method = Some("é".repeat(crate::decisions::CLINICAL_PROSE_MAX_LENGTH));
        assert!(input.clone().validate().is_ok(), "exactly at the bound");
        input.method = Some("é".repeat(crate::decisions::CLINICAL_PROSE_MAX_LENGTH + 1));
        let error = input.validate().expect_err("over the bound");
        assert!(error.0.contains("method"), "{}", error.0);
    }

    /// The shared key validator accepts the new kind and trims.
    #[test]
    fn validated_target_key_accepts_lab_effect_keys() {
        let key = validated_target_key(ReviewKind::LabEffect, &format!(" LABEFFECT:{MOIETY}:inr "))
            .expect("valid key");
        assert_eq!(key, format!("LABEFFECT:{MOIETY}:inr"));
        assert!(validated_target_key(ReviewKind::LabEffect, "MOIETY:a/CONDITION:b").is_err());
    }

    /// A drug ruling cannot be `withdrawn`; only class rows carry that verdict.
    #[test]
    fn drug_request_refuses_withdrawn() {
        let mut input = request();
        input.verdict = LabEffectVerdict::Withdrawn;
        assert!(input.validate().is_err());
    }

    /// JSON from before `classRulings` existed still parses.
    #[test]
    fn lab_effect_record_without_class_rulings_still_parses() {
        let record: LabEffectRecord = serde_json::from_value(json!({
            "targetKey": "k", "moietyUuid": MOIETY, "subjectName": "D",
            "analyteCode": "inr", "analyteName": "INR", "questionUuid": MOIETY,
            "nextReviewedAgainst": null, "openReadings": [], "evidence": [],
            "evidenceTruncated": false, "rulings": []
        }))
        .expect("old shape");
        assert!(record.class_rulings.is_empty());
    }

    /// Wire spellings are frozen.
    #[test]
    fn wire_spellings_are_stable() {
        assert_eq!(
            serde_json::to_value(ReviewKind::LabEffect).unwrap(),
            json!("lab_effect")
        );
        let uuid = MOIETY.parse().unwrap();
        assert_eq!(
            serde_json::to_value(CoMedication::Moiety { uuid }).unwrap(),
            json!({"kind": "moiety", "uuid": MOIETY})
        );
        assert_eq!(
            LabEffectRole::parse("more_dangerous"),
            Some(LabEffectRole::MoreDangerous)
        );
        assert_eq!(
            LabEffectVerdict::CannotEstablish.as_str(),
            "cannot_establish"
        );
        assert_eq!(LabEffectDirection::parse("sideways"), None);
    }
}
