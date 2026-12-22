//! Lab-effect signing contracts (#294 step 4): the frozen `curated_lab_effect/v1` and
//! `/v2` field orders and the record a signature returns. Kept apart from `signing.rs` so
//! that module stays under the ~500-line cap; `lib.rs` re-exports both names, so
//! callers keep their `reviewer_domain::` paths.

use serde::{Deserialize, Serialize};

use crate::{ClassLabEffectRecord, LabEffectRecord, ReviewDecisionRecord};

/// Frozen field order for a version-one curated lab-effect signature; the Python
/// reference is `CURATED_LAB_EFFECT_V1` in `src/drugref/signing_contexts.py`.
pub const CURATED_LAB_EFFECT_V1_FIELDS: [&str; 22] = [
    "subject_class_uuid",
    "subject_moiety_uuid",
    "analyte_code",
    "direction",
    "role",
    "co_medication_moiety_uuid",
    "co_medication_class_uuid",
    "subject_kind",
    "subject_uuid",
    "co_medication_kind",
    "co_medication_uuid",
    "verdict",
    "onset_min_days",
    "onset_max_days",
    "method",
    "question_uuid",
    "source",
    "reviewed_by",
    "reviewed_against",
    "reviewed_at",
    "signer_key_fingerprint",
    "signed_at",
];

/// Frozen field order for a version-two signature (db/104, issue 394): version one,
/// then `reach_members_sha256` (the digest of a class ruling's member snapshot; null
/// for a drug ruling), then the two attestation fields. Every new signature is made
/// under this version; version one is kept so that older signatures still verify. The
/// Python reference is `CURATED_LAB_EFFECT_V2` in `src/drugref/signing_contexts.py`.
pub const CURATED_LAB_EFFECT_V2_FIELDS: [&str; 23] = [
    "subject_class_uuid",
    "subject_moiety_uuid",
    "analyte_code",
    "direction",
    "role",
    "co_medication_moiety_uuid",
    "co_medication_class_uuid",
    "subject_kind",
    "subject_uuid",
    "co_medication_kind",
    "co_medication_uuid",
    "verdict",
    "onset_min_days",
    "onset_max_days",
    "method",
    "question_uuid",
    "source",
    "reviewed_by",
    "reviewed_against",
    "reviewed_at",
    "reach_members_sha256",
    "signer_key_fingerprint",
    "signed_at",
];

/// The record returned after a signature, whichever kind of ruling it covered.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SignedRevisionRecord {
    /// An interaction or condition decision history.
    Decision(ReviewDecisionRecord),
    /// A lab-effect ruling history.
    LabEffect(LabEffectRecord),
    /// A class lab-effect ruling history; last so the older shapes decode first.
    ClassLabEffect(ClassLabEffectRecord),
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    /// The untagged enum keeps its variant through a wire round trip: a decision
    /// history and a lab-effect record each lack a field the other requires.
    #[test]
    fn a_signed_revision_record_round_trips_each_variant() {
        use super::SignedRevisionRecord;
        let decision = serde_json::json!({
            "targetKey": "MOIETY:x/CLASS:y/CI_AXIS:CI_PE",
            "currentRevisionId": null,
            "history": []
        });
        let lab = serde_json::json!({
            "targetKey": "LABEFFECT:3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25:potassium",
            "moietyUuid": "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25",
            "subjectName": "Drug",
            "analyteCode": "potassium",
            "analyteName": "Potassium",
            "questionUuid": "e2c47a90-5b18-5d3f-8a61-9d0b3f6e7c14",
            "nextReviewedAgainst": null,
            "openReadings": [],
            "evidence": [],
            "evidenceTruncated": false,
            "rulings": []
        });
        for (json, is_lab) in [(decision, false), (lab, true)] {
            let record: SignedRevisionRecord = serde_json::from_value(json).expect("deserialize");
            assert_eq!(matches!(record, SignedRevisionRecord::LabEffect(_)), is_lab);
            let again: SignedRevisionRecord =
                serde_json::from_str(&serde_json::to_string(&record).expect("serialize"))
                    .expect("round trip");
            assert_eq!(matches!(again, SignedRevisionRecord::LabEffect(_)), is_lab);
        }
    }

    /// A serialised class record decodes as the class variant, not as a lab-effect
    /// record or a decision history (it lacks `moietyUuid` and `history`).
    #[test]
    fn a_class_record_decodes_as_the_class_variant() {
        use super::SignedRevisionRecord;
        use crate::ClassLabEffectRecord;
        let class_uuid = uuid::Uuid::parse_str("3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25").unwrap();
        let record = ClassLabEffectRecord {
            target_key: format!("LABCLASS:{class_uuid}:potassium"),
            class_uuid,
            class_name: "Thiazide Diuretic".into(),
            class_source: "MED-RT".into(),
            concept_type: Some("EPC".into()),
            analyte_code: "potassium".into(),
            analyte_name: "Potassium".into(),
            analytes: vec![],
            member_count: 0,
            members: vec![],
            reach_digest: "d41d8cd98f00b204e9800998ecf8427e".into(),
            next_reviewed_against: None,
            rulings: vec![],
            uncovered: None,
        };
        let json = serde_json::to_string(&record).expect("serialize");
        let decoded: SignedRevisionRecord = serde_json::from_str(&json).expect("deserialize");
        assert!(matches!(
            decoded,
            SignedRevisionRecord::ClassLabEffect(ref class) if class.class_uuid == class_uuid
        ));
    }

    /// Keep both Rust field lists identical to the Python reference vectors, and
    /// version two equal to version one plus the member digest.
    #[test]
    fn lab_effect_field_lists_match_the_published_vectors() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/signing_vectors.json"))
                .expect("signing vectors");
        let names = |context: &str| -> Vec<String> {
            let case = fixture["cases"]
                .as_array()
                .expect("cases")
                .iter()
                .find(|case| case["context"] == context)
                .expect("lab-effect vector");
            case["fields"]
                .as_array()
                .expect("fields")
                .iter()
                .map(|pair| pair[0].as_str().expect("field name").to_string())
                .collect()
        };
        assert_eq!(
            names("curated_lab_effect/v1"),
            super::CURATED_LAB_EFFECT_V1_FIELDS
        );
        assert_eq!(
            names("curated_lab_effect/v2"),
            super::CURATED_LAB_EFFECT_V2_FIELDS
        );
        let mut grown = super::CURATED_LAB_EFFECT_V1_FIELDS.to_vec();
        grown.insert(20, "reach_members_sha256");
        assert_eq!(grown, super::CURATED_LAB_EFFECT_V2_FIELDS);
    }
}
