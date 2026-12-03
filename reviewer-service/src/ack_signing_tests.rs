//! Unit tests of `ack_signing` (a child module, so `super::` is `ack_signing`),
//! kept apart to hold that module under the ~500-line cap.

use axum::http::StatusCode;
use chrono::{DateTime, TimeDelta};
use ed25519_dalek::SigningKey;
use reviewer_domain::{AckSignature, ReviewSignatureChallenge};
use serde_json::Value;
use uuid::Uuid;

use super::{ack_challenge, paired, rejection, AckPayloadRow, SignedAckRow};
use crate::signing_core::decode_hex;

/// `submit` pairs signatures with the challenges it rebuilt itself, so an
/// unvalidated batch cannot record part of itself (a short batch would zip
/// short) or land a signature under another ack's id.
#[test]
fn a_batch_pairs_only_with_the_acks_it_names_in_order() {
    let challenge = |id| ReviewSignatureChallenge {
        target_kind: String::new(),
        target_id: id,
        payload_context: String::new(),
        fields: Vec::new(),
        payload_digest: String::new(),
        signed_at: String::new(),
    };
    let signed = |id| AckSignature {
        ack_id: id,
        payload_digest: String::new(),
        signature_hex: String::new(),
    };
    let prepared = [challenge(1), challenge(2)];

    assert_eq!(
        paired(&prepared, &[signed(1), signed(2)])
            .expect("matched")
            .len(),
        2
    );
    for wrong in [vec![signed(1)], vec![signed(2), signed(1)], vec![]] {
        assert_eq!(
            paired(&prepared, &wrong).expect_err("refused").status(),
            StatusCode::BAD_REQUEST
        );
    }
}

/// The service renders an ack (uuids, the microsecond UTC timestamp) exactly as
/// the Python reference encoder does: the committed vector's bytes, rebuilt here
/// from a payload-view row.
#[test]
fn an_ack_challenge_reproduces_the_published_vector() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/signing_vectors.json"))
            .expect("signing vectors");
    let case = fixture["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["context"] == "graded_pair_departure_ack/v1")
        .expect("an ack vector");
    let field = |name: &str| -> String {
        case["fields"]
            .as_array()
            .expect("fields")
            .iter()
            .find(|pair| pair[0] == name)
            .and_then(|pair| pair[1].as_str())
            .expect("field")
            .to_string()
    };
    let uuid = |name: &str| Uuid::parse_str(&field(name)).expect("uuid");
    let row = AckPayloadRow {
        ack_id: 7,
        rule_grain: field("rule_grain"),
        subject_key: uuid("subject_key"),
        object_class_uuid: uuid("object_class_uuid"),
        relationship: field("relationship"),
        subject_moiety: uuid("subject_moiety"),
        partner_moiety: uuid("partner_moiety"),
        episode_ordinal: field("episode_ordinal").parse().expect("ordinal"),
        rationale: field("rationale"),
        reviewed_by: field("reviewed_by"),
        reviewed_against: field("reviewed_against"),
        acknowledged_at: DateTime::parse_from_rfc3339(&field("acknowledged_at"))
            .expect("instant")
            .to_utc(),
    };
    let challenge = ack_challenge(row, &field("signer_key_fingerprint"), &field("signed_at"))
        .expect("challenge");
    assert_eq!(
        challenge.canonical_payload().expect("payload"),
        case["payload"].as_str().expect("payload").as_bytes()
    );
    assert_eq!(
        challenge.payload_digest,
        case["digest"].as_str().expect("digest")
    );
}

/// #299: the list checks the mathematics, not just the registry. The published
/// vector's signature verifies over its ack; a recorded signature is rejected, with
/// a reason, when anything it binds differs: the ack's content (altered, or the
/// signature copied onto another ack), the instant (backdated under a revocation),
/// the key it names, the key it is checked against, or its own bytes.
#[test]
fn a_recorded_signature_verifies_only_over_the_content_it_signed() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../tests/fixtures/signing_vectors.json"))
            .expect("signing vectors");
    let text = |value: &Value| value.as_str().expect("text").to_string();
    let case = fixture["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["context"] == "graded_pair_departure_ack/v1")
        .expect("an ack vector");
    let field = |name: &str| {
        text(
            &case["fields"]
                .as_array()
                .expect("fields")
                .iter()
                .find(|pair| pair[0] == name)
                .expect("field")[1],
        )
    };
    let uuid = |name: &str| Uuid::parse_str(&field(name)).expect("uuid");
    let instant = |name: &str| {
        DateTime::parse_from_rfc3339(&field(name))
            .expect("instant")
            .to_utc()
    };
    let signed = || SignedAckRow {
        payload: AckPayloadRow {
            ack_id: 7,
            rule_grain: field("rule_grain"),
            subject_key: uuid("subject_key"),
            object_class_uuid: uuid("object_class_uuid"),
            relationship: field("relationship"),
            subject_moiety: uuid("subject_moiety"),
            partner_moiety: uuid("partner_moiety"),
            episode_ordinal: field("episode_ordinal").parse().expect("ordinal"),
            rationale: field("rationale"),
            reviewed_by: field("reviewed_by"),
            reviewed_against: field("reviewed_against"),
            acknowledged_at: instant("acknowledged_at"),
        },
        payload_context: "graded_pair_departure_ack/v1".into(),
        key_fingerprint: field("signer_key_fingerprint"),
        signed_at: instant("signed_at"),
        signature: decode_hex(&text(&case["signature"])).expect("signature"),
        public_key: decode_hex(&text(&fixture["test_public_key"])).expect("key"),
    };
    let rejected = |row: SignedAckRow| rejection(row).expect("rebuilt").is_some();

    assert_eq!(rejection(signed()).expect("rebuilt"), None);
    let mut altered = signed();
    altered.payload.rationale = "an altered rationale".into();
    assert!(rejected(altered));
    let mut backdated = signed();
    backdated.signed_at -= TimeDelta::microseconds(1);
    assert!(rejected(backdated));
    let mut renamed = signed();
    renamed.key_fingerprint = "0".repeat(64);
    assert!(rejected(renamed));
    let mut other_key = signed();
    other_key.public_key = SigningKey::from_bytes(&[7; 32])
        .verifying_key()
        .as_bytes()
        .to_vec();
    assert!(rejected(other_key));
    let mut short = signed();
    short.signature.pop();
    assert!(rejected(short));
    // A context this service cannot rebuild is never trusted unchecked; the reason
    // says so rather than claiming the mathematics failed.
    let mut future = signed();
    future.payload_context = "graded_pair_departure_ack/v2".into();
    let reason = rejection(future).expect("rebuilt").expect("rejected");
    assert!(reason.contains("graded_pair_departure_ack/v2"), "{reason}");
}
