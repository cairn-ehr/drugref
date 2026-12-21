//! Unit tests of `signing::verification` (a child module, so `super::` is that module).
//!
//! #299 option 2: the registry calls a ruling `signed` without checking the
//! mathematics, so the service does. Each ruling kind's published vector must verify
//! as recorded, and must stop verifying when anything the signature binds changes.

use std::collections::HashSet;

use chrono::DateTime;
use ed25519_dalek::SigningKey;
use reviewer_domain::SignatureStatus;
use serde_json::Value;
use uuid::Uuid;

use super::{rejection, relabel, Signed, CONDITION, INTERACTION, LAB_EFFECT};
use crate::{
    lab_effect_signing::{tests::row_from, LabEffectPayloadRow},
    signing::{ConditionPayloadRow, InteractionPayloadRow},
    signing_core::decode_hex,
};

/// The committed signing vectors (the Python encoder's reference output).
fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/signing_vectors.json"))
        .expect("signing vectors")
}

/// The first published case under one payload context.
fn case(context: &str) -> Value {
    fixture()["cases"]
        .as_array()
        .expect("cases")
        .iter()
        .find(|case| case["context"] == context)
        .cloned()
        .expect("a vector for the context")
}

/// One named field of a case: `None` for a JSON null (a SQL NULL).
fn field(case: &Value, name: &str) -> Option<String> {
    case["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .find(|pair| pair[0] == name)
        .expect("field present")[1]
        .as_str()
        .map(str::to_string)
}

/// A recorded signature row as the database would return it for `case`, signed by
/// the fixture's test key over `payload`.
fn recorded<P>(case: &Value, payload: P) -> Signed<P> {
    let text = |name: &str| field(case, name).expect(name);
    Signed {
        target_id: 7,
        payload_context: case["context"].as_str().expect("context").into(),
        key_fingerprint: text("signer_key_fingerprint"),
        signed_at: DateTime::parse_from_rfc3339(&text("signed_at"))
            .expect("instant")
            .to_utc(),
        signature: decode_hex(case["signature"].as_str().expect("signature")).expect("hex"),
        public_key: decode_hex(fixture()["test_public_key"].as_str().expect("key")).expect("hex"),
        payload,
    }
}

/// The interaction vector's row.
fn interaction(case: &Value) -> InteractionPayloadRow {
    let text = |name: &str| field(case, name).expect(name);
    let uuid = |name: &str| Uuid::parse_str(&text(name)).expect("uuid");
    InteractionPayloadRow {
        subject_moiety_uuid: uuid("subject_moiety_uuid"),
        object_class_uuid: uuid("object_class_uuid"),
        relationship: text("relationship"),
        applies: text("applies") == "true",
        severity: field(case, "severity"),
        mechanism: field(case, "mechanism"),
        management: field(case, "management"),
        evidence_grade: field(case, "evidence_grade"),
        question_uuid: field(case, "question_uuid").map(|v| Uuid::parse_str(&v).expect("uuid")),
        source: text("source"),
        reviewed_by: text("reviewed_by"),
        reviewed_against: text("reviewed_against"),
        reviewed_at: DateTime::parse_from_rfc3339(&text("reviewed_at"))
            .expect("instant")
            .to_utc(),
    }
}

/// The condition vector's row.
fn condition(case: &Value) -> ConditionPayloadRow {
    let text = |name: &str| field(case, name).expect(name);
    let uuid = |name: &str| Uuid::parse_str(&text(name)).expect("uuid");
    ConditionPayloadRow {
        subject_moiety_uuid: uuid("subject_moiety_uuid"),
        object_condition_uuid: uuid("object_condition_uuid"),
        ruling: text("ruling"),
        severity: field(case, "severity"),
        mechanism: field(case, "mechanism"),
        management: field(case, "management"),
        evidence_grade: field(case, "evidence_grade"),
        question_uuid: field(case, "question_uuid").map(|v| Uuid::parse_str(&v).expect("uuid")),
        source: text("source"),
        reviewed_by: text("reviewed_by"),
        reviewed_against: text("reviewed_against"),
        reviewed_at: DateTime::parse_from_rfc3339(&text("reviewed_at"))
            .expect("instant")
            .to_utc(),
    }
}

/// Each ruling kind's published signature verifies over the row it was made for.
#[test]
fn each_ruling_kinds_published_signature_verifies() {
    let interaction_case = case("curated_interaction/v1");
    let signed = recorded(&interaction_case, interaction(&interaction_case));
    assert_eq!(
        rejection("curated_interaction", &signed, INTERACTION).expect("rebuilt"),
        None
    );
    let condition_case = case("curated_condition/v1");
    let signed = recorded(&condition_case, condition(&condition_case));
    assert_eq!(
        rejection("curated_condition", &signed, CONDITION).expect("rebuilt"),
        None
    );
    // Both lab-effect versions: one signed before db/104, one after (issue 394).
    for context in ["curated_lab_effect/v1", "curated_lab_effect/v2"] {
        let lab_case = case(context);
        let signed = recorded(&lab_case, row_from(&lab_case));
        assert_eq!(
            rejection("curated_lab_effect", &signed, LAB_EFFECT).expect("rebuilt"),
            None,
            "{context}"
        );
    }
}

/// Issue 394: a version-two signature on a class ruling covers the member snapshot, so
/// it stops verifying when the snapshot's digest is another one or is gone. A
/// version-one signature never covered it: the same alteration leaves it verifying,
/// which is why a ruling signed before db/104 has an unproven member list.
#[test]
fn a_v2_class_signature_binds_the_member_snapshot_and_a_v1_one_does_not() {
    let class_case = |context: &str| {
        fixture()["cases"]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["context"] == context && field(case, "subject_class_uuid").is_some())
            .cloned()
            .expect("a class vector")
    };
    let rejected = |row: &Signed<LabEffectPayloadRow>| {
        rejection("curated_lab_effect", row, LAB_EFFECT)
            .expect("rebuilt")
            .is_some()
    };
    let v2 = class_case("curated_lab_effect/v2");
    assert!(row_from(&v2).reach_members_sha256.is_some());
    let mut altered = recorded(&v2, row_from(&v2));
    altered.payload.reach_members_sha256 = Some("0".repeat(64));
    assert!(rejected(&altered));
    let mut gone = recorded(&v2, row_from(&v2));
    gone.payload.reach_members_sha256 = None;
    assert!(rejected(&gone));

    let v1 = class_case("curated_lab_effect/v1");
    let mut old = recorded(&v1, row_from(&v1));
    old.payload.reach_members_sha256 = Some("0".repeat(64));
    assert!(!rejected(&old));
}

/// A recorded signature is rejected, with a reason, when the ruling's content, the
/// signing instant, the key it is checked against or the context differ from what
/// was signed: a row copied onto another ruling, or a ruling altered under it.
#[test]
fn a_ruling_signature_verifies_only_over_the_content_it_signed() {
    let interaction_case = case("curated_interaction/v1");
    let fresh = || recorded(&interaction_case, interaction(&interaction_case));
    let rejected = |row: &Signed<InteractionPayloadRow>| {
        rejection("curated_interaction", row, INTERACTION)
            .expect("rebuilt")
            .is_some()
    };
    let mut altered = fresh();
    altered.payload.management = Some("an altered management".into());
    assert!(rejected(&altered));
    let mut flipped = fresh();
    flipped.payload.applies = !flipped.payload.applies;
    assert!(rejected(&flipped));
    let mut backdated = fresh();
    backdated.signed_at -= chrono::TimeDelta::microseconds(1);
    assert!(rejected(&backdated));
    let mut other_key = fresh();
    other_key.public_key = SigningKey::from_bytes(&[7; 32])
        .verifying_key()
        .as_bytes()
        .to_vec();
    assert!(rejected(&other_key));
    // A context the service cannot rebuild is never trusted unchecked.
    let mut future = fresh();
    future.payload_context = "curated_interaction/v2".into();
    let reason = rejection("curated_interaction", &future, INTERACTION)
        .expect("rebuilt")
        .expect("rejected");
    assert!(reason.contains("curated_interaction/v2"), "{reason}");
    // Malformed recorded bytes are a verdict on that row, never an error that would
    // take the whole pending list down.
    let mut truncated = fresh();
    truncated.signature.truncate(10);
    assert!(rejected(&truncated));
    let mut short_key = fresh();
    short_key.public_key.clear();
    assert!(rejected(&short_key));

    let condition_case = case("curated_condition/v1");
    let mut ruling = recorded(&condition_case, condition(&condition_case));
    ruling.payload.ruling = "indicated".into();
    assert!(rejection("curated_condition", &ruling, CONDITION)
        .expect("rebuilt")
        .is_some());
    let lab_case = case("curated_lab_effect/v1");
    let mut lab: Signed<LabEffectPayloadRow> = recorded(&lab_case, row_from(&lab_case));
    lab.payload.verdict = "withdrawn".into();
    assert!(rejection("curated_lab_effect", &lab, LAB_EFFECT)
        .expect("rebuilt")
        .is_some());
}

/// Only a registry-`signed` revision that no signature confirmed is relabelled; the
/// registry's own verdicts (unsigned, revoked, unknown key) are left as they are.
#[test]
fn only_unconfirmed_signed_statuses_are_relabelled() {
    let mut statuses = [
        SignatureStatus::Signed,
        SignatureStatus::Signed,
        SignatureStatus::Unsigned,
        SignatureStatus::SignedByRevokedKey,
        SignatureStatus::SignedByUnknownKey,
    ];
    let [a, b, c, d, e] = &mut statuses;
    relabel(
        vec![(1, a), (2, b), (3, c), (4, d), (5, e)],
        &HashSet::from([1, 3]),
    );
    assert_eq!(
        statuses,
        [
            SignatureStatus::Signed,
            SignatureStatus::BadSignature,
            SignatureStatus::Unsigned,
            SignatureStatus::SignedByRevokedKey,
            SignatureStatus::SignedByUnknownKey,
        ]
    );
}
