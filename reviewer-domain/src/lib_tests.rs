//! Unit tests of the crate root (`lib.rs`): moved out verbatim to keep that file under
//! the 500-line guide.

use super::{
    validate_username, ApiErrorBody, ApiErrorCode, CreateAccountRequest, ReviewKind,
    ReviewQueueQuery, ReviewerRole, RotateReviewerPasswordRequest, UpdateReviewerProfileRequest,
    DEFAULT_PAGE_SIZE, FIRST_PAGE, MAXIMUM_PAGE_SIZE,
};

/// Pin the error code's wire form, and that a body without one still decodes (#320).
#[test]
fn api_error_code_is_snake_case_and_optional() {
    let stale = ApiErrorBody {
        error: "changed".to_string(),
        code: Some(ApiErrorCode::StaleForm),
    };
    assert_eq!(
        serde_json::to_value(&stale).expect("encode"),
        serde_json::json!({"error": "changed", "code": "stale_form"})
    );
    let plain: ApiErrorBody =
        serde_json::from_value(serde_json::json!({"error": "no"})).expect("decode");
    assert_eq!(plain.code, None);
    let encoded = serde_json::to_value(&plain).expect("encode");
    assert!(encoded.get("code").is_none());
}

const FILTER_TEST_PAGE: u32 = 3;
const FILTER_TEST_PAGE_SIZE: u16 = 20;
const FILTER_TEST_OFFSET: i64 = 40;

/// Return one valid account request that tests can mutate in isolation.
fn request() -> CreateAccountRequest {
    CreateAccountRequest {
        username: "maya.chen".into(),
        full_name: "Maya Chen".into(),
        qualifications: "MD".into(),
        bio_markdown: String::new(),
        role: ReviewerRole::Administrator,
        password: "a long passphrase".into(),
    }
}

/// Confirm the complete representative account request passes validation.
#[test]
fn valid_account_input_is_accepted() {
    request().validate().expect("valid account input");
}

/// Pin the username grammar shared with the database constraint.
#[test]
fn username_validation_matches_the_database_constraint() {
    for bad in ["MC", "Maya.Chen", "-maya", "maya chen", "a@b"] {
        assert!(validate_username(bad).is_err(), "{bad} should be rejected");
    }
    assert!(validate_username("maya_chen-2").is_ok());
}

/// Reject passwords below the named domain minimum before hashing begins.
#[test]
fn short_password_is_rejected_before_hashing() {
    let mut input = request();
    input.password = "too short".into();
    assert!(input.validate().is_err());
}

/// Apply profile bounds to corrections and reject an invalid concurrency token.
#[test]
fn profile_correction_requires_complete_content_and_a_revision() {
    let valid = UpdateReviewerProfileRequest {
        full_name: "Maya Chen".into(),
        qualifications: "MD".into(),
        bio_markdown: String::new(),
        role: ReviewerRole::Reviewer,
        active: true,
        expected_profile_revision_id: 1,
    };
    valid.validate().expect("valid profile correction");

    let invalid = UpdateReviewerProfileRequest {
        expected_profile_revision_id: 0,
        ..valid
    };
    assert!(invalid.validate().is_err());
}

/// Keep administrative password rotation on the initial password bounds.
#[test]
fn password_rotation_uses_shared_password_bounds() {
    assert!(RotateReviewerPasswordRequest {
        password: "a new long passphrase".into()
    }
    .validate()
    .is_ok());
    assert!(RotateReviewerPasswordRequest {
        password: "short".into()
    }
    .validate()
    .is_err());
}

/// Pin one-based paging defaults and their zero SQL offset.
#[test]
fn queue_query_defaults_are_bounded() {
    let query = ReviewQueueQuery::default();
    let validated = query.validate().expect("default queue query");

    assert_eq!(validated.page, FIRST_PAGE);
    assert_eq!(validated.page_size, DEFAULT_PAGE_SIZE);
    assert_eq!(validated.offset(), 0);
}

/// Reject page sizes above the named bound and whitespace-only filters.
#[test]
fn queue_query_rejects_unbounded_pages_and_blank_filters() {
    let too_large = ReviewQueueQuery {
        page_size: Some(MAXIMUM_PAGE_SIZE + 1),
        ..Default::default()
    };
    assert!(too_large.validate().is_err());

    let blank_source = ReviewQueueQuery {
        source: Some("  ".into()),
        ..Default::default()
    };
    assert!(blank_source.validate().is_err());
}

/// Trim filter boundaries without treating SQL wildcard characters specially.
#[test]
fn queue_query_trims_filters_without_changing_literal_search() {
    let query = ReviewQueueQuery {
        page: Some(FILTER_TEST_PAGE),
        page_size: Some(FILTER_TEST_PAGE_SIZE),
        kind: Some(ReviewKind::InteractionRule),
        source: Some("  MED-RT ".into()),
        relationship: Some(" CI_PE ".into()),
        search: Some("  50% dextrose_  ".into()),
    };
    let validated = query.validate().expect("valid queue query");

    assert_eq!(validated.offset(), FILTER_TEST_OFFSET);
    assert_eq!(validated.source.as_deref(), Some("MED-RT"));
    assert_eq!(validated.relationship.as_deref(), Some("CI_PE"));
    assert_eq!(validated.search.as_deref(), Some("50% dextrose_"));
}
