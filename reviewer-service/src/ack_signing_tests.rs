//! Unit tests of `ack_signing` (a child module, so `super::` is `ack_signing`),
//! kept apart to hold that module under the ~500-line cap.

use axum::http::StatusCode;
use chrono::DateTime;
use reviewer_domain::{AckSignature, ReviewSignatureChallenge};
use serde_json::Value;
use uuid::Uuid;

use super::{ack_challenge, paired, verifies, AckPayloadRow, SignedAckRow};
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
/// vector's signature verifies over its ack; the same signature over an ack whose
/// rationale was altered (or onto which it was copied) does not.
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
    let signed = |rationale: String| SignedAckRow {
        payload: AckPayloadRow {
            ack_id: 7,
            rule_grain: field("rule_grain"),
            subject_key: uuid("subject_key"),
            object_class_uuid: uuid("object_class_uuid"),
            relationship: field("relationship"),
            subject_moiety: uuid("subject_moiety"),
            partner_moiety: uuid("partner_moiety"),
            episode_ordinal: field("episode_ordinal").parse().expect("ordinal"),
            rationale,
            reviewed_by: field("reviewed_by"),
            reviewed_against: field("reviewed_against"),
            acknowledged_at: instant("acknowledged_at"),
        },
        key_fingerprint: field("signer_key_fingerprint"),
        signed_at: instant("signed_at"),
        signature: decode_hex(&text(&case["signature"])).expect("signature"),
        public_key: decode_hex(&text(&fixture["test_public_key"])).expect("key"),
    };

    assert!(verifies(signed(field("rationale"))));
    assert!(!verifies(signed("an altered rationale".into())));
}
