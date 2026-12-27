//! Shared contracts for the "no effect" answers an ingest created that no reviewer has
//! seen (db/105, #396), and for confirming them under a login (#406).
//!
//! What a finding is, and which still need seeing, is SQL (`ingest_no_effect_unseen`),
//! shared with the Python CLI and the publish refusal. This crate only carries the list.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{signing::validate_lower_hex, LabEffectDirection, ValidationError};

/// Characters of a SHA-256 digest in hexadecimal.
const LIST_DIGEST_LENGTH: usize = 64;

/// One (drug, analyte, direction) that an ingest made read "no effect" and no reviewer
/// has seen. One pair can be found by two ingests: it is then listed once for each.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestNoEffectFinding {
    /// The finding's id in this database.
    pub finding_id: i64,
    /// The ingest run that made the drug read "no effect".
    pub ingest_run_id: i64,
    /// The source that run read, e.g. `MED-RT`.
    pub source: String,
    /// The release of that source.
    pub upstream_release: String,
    /// When the run finished and the finding was recorded (RFC 3339).
    pub found_at: String,
    /// The drug.
    pub moiety_uuid: Uuid,
    /// Display name of the drug.
    pub display_name: String,
    /// The analyte.
    pub analyte_code: String,
    /// Display name of the analyte.
    pub analyte_name: String,
    /// The direction that reads "no effect": high or low.
    pub direction: LabEffectDirection,
    /// False when no label was read for this drug: its "no effect" rests on no label.
    pub label_read: bool,
    /// The registered `LABEFFECT:` key, when the drug's question on this analyte exists
    /// (opens the drug's record); `None` when no label of the drug ever mentioned it.
    pub drug_target_key: Option<String>,
}

/// The whole list, with the digest that names exactly these findings.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestNoEffectList {
    /// Every unseen finding: oldest run first, then by drug, analyte and direction.
    pub findings: Vec<IngestNoEffectFinding>,
    /// SHA-256 (lowercase hexadecimal) over the finding ids; sent back to confirm.
    pub digest: String,
}

/// Request to record that the signed-in reviewer has seen the list. It carries no name:
/// the service takes the reviewer from the session (#406).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmIngestNoEffectRequest {
    /// `IngestNoEffectList::digest` of the list the reviewer was shown.
    pub expected_digest: String,
}

impl ConfirmIngestNoEffectRequest {
    /// Require a well-formed digest before storage is accessed.
    pub fn validate(self) -> Result<Self, ValidationError> {
        validate_lower_hex("expectedDigest", &self.expected_digest, LIST_DIGEST_LENGTH)?;
        Ok(self)
    }
}

/// What one confirmation recorded.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IngestNoEffectConfirmation {
    /// Number of findings recorded as seen.
    pub recorded: u32,
    /// The name they were recorded under: the signed-in reviewer's.
    pub seen_by: String,
}

#[cfg(test)]
mod tests {
    use super::ConfirmIngestNoEffectRequest;

    /// Only a whole lowercase SHA-256 passes; the message names the wire field.
    #[test]
    fn a_malformed_digest_is_refused() {
        let request = |digest: String| ConfirmIngestNoEffectRequest {
            expected_digest: digest,
        };
        assert!(request("a".repeat(64)).validate().is_ok());
        for bad in [String::new(), "a".repeat(63), "A".repeat(64)] {
            let error = request(bad).validate().expect_err("refused");
            assert_eq!(
                error.0,
                "expectedDigest must be 64 lowercase hexadecimal characters"
            );
        }
    }

    /// The wire has no field for a name, so a client that sends one cannot choose who is
    /// recorded: the extra field is dropped.
    #[test]
    fn a_name_in_the_request_is_not_carried() {
        let body = r#"{"expectedDigest":"d","seenBy":"Dr Somebody Else"}"#;
        let request: ConfirmIngestNoEffectRequest = serde_json::from_str(body).expect("parses");
        assert_eq!(
            serde_json::to_value(&request).expect("encodes"),
            serde_json::json!({"expectedDigest": "d"})
        );
    }
}
