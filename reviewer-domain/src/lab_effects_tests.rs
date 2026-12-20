//! Unit tests for `lab_effects` (its `tests` module, kept in its own file so the
//! wire types stay under the ~500-line aim). No database is needed.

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
        expected_no_effect_digest: None,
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

/// A drug ruling can be taken back (db/096): the withdrawal names the revision it
/// takes back and carries no onset or method, like a class withdrawal.
#[test]
fn drug_withdrawal_needs_the_revision_and_carries_no_detail() {
    let mut input = request();
    input.verdict = LabEffectVerdict::Withdrawn;
    let error = input.clone().validate().expect_err("no revision named");
    assert_eq!(error.0, "expectedRevisionId is required to withdraw");
    input.expected_revision_id = Some(7);
    assert!(input.clone().validate().is_ok());
    input.onset_min_days = Some(1);
    let error = input.validate().expect_err("onset on a withdrawal");
    assert_eq!(error.0, "a withdrawal carries no onset or method");
}

/// Each detail field alone makes a withdrawal invalid, a blank method included: the
/// check runs before `method` is trimmed, so a withdrawal is refused, not normalised.
#[test]
fn a_withdrawal_refuses_each_detail_field() {
    let detail = "a withdrawal carries no onset or method";
    for (min, max, method) in [
        (Some(1), None, None),
        (None, Some(1), None),
        (None, None, Some("immunoassay".to_string())),
        (None, None, Some("  ".to_string())),
    ] {
        let error = check_withdrawal(Some(7), min, max, &method).expect_err("detail");
        assert_eq!(error.0, detail);
    }
    assert!(check_withdrawal(Some(7), None, None, &None).is_ok());
}

/// JSON from a service older than `classRulings` (#311) still parses, and says the list
/// is UNKNOWN (`None`), not empty. An empty list would tell the reviewer that no class
/// ruling reaches the drug, which that service never checked (#322, owner ruling).
#[test]
fn lab_effect_record_without_class_rulings_parses_as_unknown() {
    let mut json = json!({
        "targetKey": "k", "moietyUuid": MOIETY, "subjectName": "D",
        "analyteCode": "inr", "analyteName": "INR", "questionUuid": MOIETY,
        "nextReviewedAgainst": null, "openReadings": [], "evidence": [],
        "evidenceTruncated": false, "rulings": []
    });
    let old: LabEffectRecord = serde_json::from_value(json.clone()).expect("old shape");
    assert!(old.class_rulings.is_none());
    // The desktop shell hands the record on to the screen: unknown must stay unknown.
    assert!(serde_json::to_value(&old).expect("json")["classRulings"].is_null());

    // A current service always sends the list, and an empty one means "none reach it".
    json["classRulings"] = json!([]);
    let current: LabEffectRecord = serde_json::from_value(json).expect("current shape");
    assert!(current.class_rulings.is_some_and(|list| list.is_empty()));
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

/// JSON uses the literal in the `vocabulary!` table, as `as_str` and `parse` do. The
/// variant names here are chosen so that a spelling derived from them would differ.
#[test]
fn vocabulary_spells_json_from_its_table() {
    vocabulary! {
        /// A vocabulary whose spellings are not its variants' snake_case names.
        Sample {
            /// Would be `first` if derived.
            First => "one",
            /// Would be `second` if derived.
            Second => "two",
        }
    }
    for (value, text) in [(Sample::First, "one"), (Sample::Second, "two")] {
        assert_eq!(serde_json::to_value(value).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<Sample>(json!(text)).unwrap(),
            value
        );
        assert_eq!(value.as_str(), text);
        assert_eq!(Sample::parse(text), Some(value));
    }
}

#[test]
fn a_request_without_expected_no_effect_digest_decodes_to_none() {
    let mut wire = serde_json::to_value(request()).unwrap();
    wire.as_object_mut()
        .unwrap()
        .remove("expectedNoEffectDigest");
    let decoded: CreateLabEffectRulingRequest = serde_json::from_value(wire).unwrap();
    assert_eq!(decoded.expected_no_effect_digest, None);
}
