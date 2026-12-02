//! Unit tests of the signing commands' pure helpers, moved verbatim out of
//! `signing.rs` (#295). The two vault tests are in `vault.rs`, beside the vault.

use super::{confirmation_preview, encode_hex, signed_record, validate_challenge_binding};
use reviewer_domain::{CanonicalField, ReviewKind, ReviewSignatureChallenge, ReviewSignatureQuery};

/// Refuse a validly-shaped challenge that binds a different key fingerprint.
#[test]
fn challenge_binding_catches_key_substitution() {
    let query = ReviewSignatureQuery {
        kind: ReviewKind::InteractionRule,
        target_key: "MOIETY:a/CLASS:b/CI_AXIS:CI_with".into(),
        revision_id: 7,
        key_fingerprint: "a".repeat(64),
    };
    let challenge = ReviewSignatureChallenge {
        target_kind: "curated_interaction".into(),
        target_id: 7,
        payload_context: "curated_interaction/v1".into(),
        fields: vec![
            CanonicalField {
                name: "signer_key_fingerprint".into(),
                value: Some("b".repeat(64)),
            },
            CanonicalField {
                name: "signed_at".into(),
                value: Some("2026-08-18T00:00:00.000000Z".into()),
            },
        ],
        payload_digest: encode_hex(&[0; 32]),
        signed_at: "2026-08-18T00:00:00.000000Z".into(),
    };
    assert!(validate_challenge_binding(&query, &challenge).is_err());
}

/// Bind a lab-effect query to a lab-effect challenge and to no other kind.
#[test]
fn challenge_binding_maps_lab_effect_to_its_own_target_kind() {
    let query = ReviewSignatureQuery {
        kind: ReviewKind::LabEffect,
        target_key: "LABEFFECT:3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25:inr".into(),
        revision_id: 7,
        key_fingerprint: "a".repeat(64),
    };
    assert!(validate_challenge_binding(&query, &bound_challenge("curated_lab_effect")).is_ok());
    assert!(validate_challenge_binding(&query, &bound_challenge("curated_interaction")).is_err());
}

/// A challenge for revision 7 of `target_kind`, bound to key `a…a`.
fn bound_challenge(target_kind: &str) -> ReviewSignatureChallenge {
    ReviewSignatureChallenge {
        target_kind: target_kind.into(),
        target_id: 7,
        payload_context: format!("{target_kind}/v1"),
        fields: vec![
            CanonicalField {
                name: "signer_key_fingerprint".into(),
                value: Some("a".repeat(64)),
            },
            CanonicalField {
                name: "signed_at".into(),
                value: Some("2026-08-18T00:00:00.000000Z".into()),
            },
        ],
        payload_digest: encode_hex(&[0; 32]),
        signed_at: "2026-08-18T00:00:00.000000Z".into(),
    }
}

/// Show every already-validated field without returning the canonical byte buffer.
#[test]
fn confirmation_preview_preserves_exact_field_order_and_values() {
    let query = ReviewSignatureQuery {
        kind: ReviewKind::InteractionRule,
        target_key: "MOIETY:a/CLASS:b/CI_AXIS:CI_with".into(),
        revision_id: 7,
        key_fingerprint: "a".repeat(64),
    };
    let fields = vec![CanonicalField {
        name: "management".into(),
        value: Some("Monitor the complete clinical addition.".into()),
    }];
    let challenge = ReviewSignatureChallenge {
        target_kind: "curated_interaction".into(),
        target_id: 7,
        payload_context: "curated_interaction/v1".into(),
        fields: fields.clone(),
        payload_digest: "b".repeat(64),
        signed_at: "2026-08-18T00:00:00.000000Z".into(),
    };

    let preview = confirmation_preview(&query, &challenge, challenge.payload_digest.clone());

    assert_eq!(preview.fields, fields);
    assert_eq!(preview.field_count, preview.fields.len());
}

/// The signed reply decodes as the record of the query's kind, and a reply that
/// does not fit says the signature may already be stored.
#[test]
fn signed_record_decodes_by_query_kind() {
    let decision = serde_json::json!({
        "targetKey": "MOIETY:x/CLASS:y/CI_AXIS:CI_PE",
        "currentRevisionId": null,
        "history": []
    });
    assert!(matches!(
        signed_record(ReviewKind::InteractionRule, decision.clone()),
        Ok(reviewer_domain::SignedRevisionRecord::Decision(_))
    ));
    let error = signed_record(ReviewKind::LabEffect, decision).expect_err("wrong shape");
    assert!(
        error.contains("signature may already be recorded"),
        "{error}"
    );
    assert!(error.contains("missing field"), "{error}");
}

/// A class query's reply decodes as the class record.
#[test]
fn signed_record_decodes_a_class_record() {
    let class = serde_json::json!({
        "targetKey": "LABCLASS:3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25:potassium",
        "classUuid": "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25",
        "className": "Thiazide Diuretic",
        "classSource": "MED-RT",
        "conceptType": "EPC",
        "analyteCode": "potassium",
        "analyteName": "Potassium",
        "analytes": [],
        "memberCount": 0,
        "members": [],
        "reachDigest": "d41d8cd98f00b204e9800998ecf8427e",
        "nextReviewedAgainst": null,
        "rulings": []
    });
    assert!(matches!(
        signed_record(ReviewKind::ClassLabEffect, class),
        Ok(reviewer_domain::SignedRevisionRecord::ClassLabEffect(_))
    ));
}

/// Bind a class lab-effect query to the lab-effect target kind it shares.
#[test]
fn challenge_binding_maps_class_lab_effect_to_curated_lab_effect() {
    let query = ReviewSignatureQuery {
        kind: ReviewKind::ClassLabEffect,
        target_key: "LABCLASS:3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25:potassium".into(),
        revision_id: 7,
        key_fingerprint: "a".repeat(64),
    };
    assert!(validate_challenge_binding(&query, &bound_challenge("curated_lab_effect")).is_ok());
    assert!(validate_challenge_binding(&query, &bound_challenge("curated_condition")).is_err());
}
