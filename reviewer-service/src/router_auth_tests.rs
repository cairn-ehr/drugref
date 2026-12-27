//! Every authenticated route answers 401 to a request without a bearer token (#319).
//!
//! The other tests call the handlers' inner functions (`lab_effects::load`, ...) and
//! never go through `router()`, so deleting `authenticate_headers` from a handler
//! would pass all of them. These tests send one well-formed request per route
//! through the real router and expect 401 Unauthorized.
//!
//! No database is needed: a missing token is refused before any query runs. The pool
//! is lazy and points at a closed port, so a handler that skipped the check and went
//! to the database would answer 500 here, not 401.
//!
//! The requests must be WELL-FORMED because axum parses the path parameters, the query
//! string and the JSON body before the handler (and its token check) runs: a malformed
//! one is refused with 400/415/422 whether or not the handler authenticates. The
//! bodies are built from the request types themselves, so a changed field is a compile
//! error here. The query strings are written by hand: a renamed query field shows up
//! as this test failing with 400, not as a compile error.
//!
//! WELL-FORMED BUT INVALID. Every request below whose handler validates its input
//! carries input that validation refuses (a target key of `k`, a ruling id of 0).
//! That costs this file nothing, because the token check comes first, and it lets
//! `router_validation_tests.rs` send the same list with a real session and expect 400.
//!
//! NOT COVERED HERE: a token that is well-formed but unknown, expired or revoked
//! (`router_session_tests.rs`), and the validation each handler runs after
//! authenticating (`router_validation_tests.rs`). Both are live tests: they need a
//! database.

use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use reviewer_domain::{
    AckSignatureQuery, AcknowledgeDepartureRequest, AdministerSigningKeyRequest,
    AdministrativeSigningKeyStatus, CoMedication, ConfirmIngestNoEffectRequest,
    CreateAccountRequest, CreateAnnotationRequest, CreateClassLabEffectRulingRequest,
    CreateEvidenceReferenceRequest, CreateLabEffectRulingRequest, CreateReviewDecisionRequest,
    EnrolSigningKeyRequest, EvidenceReferenceScheme, LabEffectDirection, LabEffectRole,
    LabEffectVerdict, ReplaceSigningKeyRequest, ReviewDecision, ReviewKind, ReviewSignatureQuery,
    ReviewerRole, RotateReviewerPasswordRequest, RuleGrain, SubmitAckSignaturesRequest,
    SubmitReviewSignatureRequest, UpdateReviewerProfileRequest,
};
use serde::Serialize;
use serde_json::Value;
use sqlx::postgres::PgPoolOptions;
use std::{collections::HashSet, time::Duration};
use tower::ServiceExt;
use uuid::Uuid;

use crate::{router, AppState};

/// The routes that are open by design: `/health`, the two bootstrap routes and login.
const PUBLIC_HANDLERS: usize = 4;

/// One request: its method, its path with any query string, and its JSON body.
pub(super) type Case = (Method, String, Option<Value>);

/// Serialise a request type into the JSON body the route expects.
fn body<T: Serialize>(input: T) -> Option<Value> {
    Some(serde_json::to_value(input).expect("request serialises"))
}

/// One well-formed request for every authenticated route, in `router()` order (the
/// routes `router()` merges in from `lab_effect_routes.rs` after the drug ruling write).
pub(super) fn authenticated_requests() -> Vec<Case> {
    let nil = Uuid::nil();
    // The wire spelling of a review kind, for the query strings below.
    let kind = serde_json::to_value(ReviewKind::LabEffect).expect("kind serialises");
    let kind = kind.as_str().expect("kind is a string").to_owned();
    let signature_query = ReviewSignatureQuery {
        kind: ReviewKind::LabEffect,
        target_key: "k".into(),
        revision_id: 1,
        key_fingerprint: "f".into(),
    };
    let lab_effect_ruling = CreateLabEffectRulingRequest {
        target_key: "k".into(),
        direction: LabEffectDirection::High,
        role: LabEffectRole::Causes,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::Holds,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
        expected_no_effect_digest: None,
    };
    let class_ruling = CreateClassLabEffectRulingRequest {
        class_uuid: nil,
        analyte_code: "potassium".into(),
        direction: LabEffectDirection::High,
        role: LabEffectRole::Causes,
        co_medication: CoMedication::None,
        verdict: LabEffectVerdict::Holds,
        onset_min_days: None,
        onset_max_days: None,
        method: None,
        expected_revision_id: None,
        expected_reach_digest: None,
        expected_no_effect_digest: None,
    };
    let ack_query = AckSignatureQuery {
        ack_ids: vec![1],
        key_fingerprint: "f".into(),
    };
    vec![
        (Method::POST, "/v1/sessions/current".into(), None),
        (Method::GET, "/v1/review-queue?page=0".into(), None),
        (
            Method::GET,
            format!("/v1/review-record?kind={kind}&targetKey=k"),
            None,
        ),
        (
            Method::GET,
            format!("/v1/review-decision?kind={kind}&targetKey=k"),
            None,
        ),
        (
            Method::POST,
            "/v1/review-decision".into(),
            body(CreateReviewDecisionRequest {
                kind: ReviewKind::InteractionRule,
                target_key: "k".into(),
                decision: ReviewDecision::Applies,
                severity: None,
                mechanism: None,
                management: None,
                evidence_grade: None,
                expected_revision_id: None,
            }),
        ),
        (
            Method::POST,
            "/v1/review-annotations".into(),
            body(CreateAnnotationRequest {
                kind: ReviewKind::LabEffect,
                target_key: "k".into(),
                annotation_markdown: "note".into(),
            }),
        ),
        (
            Method::GET,
            "/v1/lab-effect-record?targetKey=k".into(),
            None,
        ),
        (
            Method::POST,
            "/v1/lab-effect-rulings".into(),
            body(lab_effect_ruling.clone()),
        ),
        (
            Method::POST,
            "/v1/lab-effect-rulings/preview".into(),
            body(lab_effect_ruling),
        ),
        (Method::GET, "/v1/lab-effect-classes?q=ace".into(), None),
        (
            Method::GET,
            format!("/v1/lab-effect-class-record?classUuid={nil}&analyteCode=potassium"),
            None,
        ),
        (
            Method::POST,
            "/v1/lab-effect-class-rulings".into(),
            body(class_ruling.clone()),
        ),
        (
            Method::POST,
            "/v1/lab-effect-class-rulings/preview".into(),
            body(class_ruling),
        ),
        (Method::GET, "/v1/graded-pair-departures".into(), None),
        (
            Method::POST,
            "/v1/graded-pair-departures/acknowledgements".into(),
            body(AcknowledgeDepartureRequest {
                rule_grain: RuleGrain::MoietyRule,
                ruling_id: 0,
                moiety_uuid: nil,
                rationale: "r".into(),
            }),
        ),
        (Method::GET, "/v1/ingest-no-effect".into(), None),
        (
            Method::POST,
            "/v1/ingest-no-effect/confirmations".into(),
            body(ConfirmIngestNoEffectRequest {
                expected_digest: "d".into(),
            }),
        ),
        (
            Method::POST,
            "/v1/review-evidence-references".into(),
            body(CreateEvidenceReferenceRequest {
                kind: ReviewKind::LabEffect,
                target_key: "k".into(),
                reference_scheme: EvidenceReferenceScheme::PMID,
                reference_value: "1".into(),
                note_markdown: "n".into(),
            }),
        ),
        (Method::GET, "/v1/signing-keys/current".into(), None),
        (
            Method::POST,
            "/v1/signing-keys/current".into(),
            body(EnrolSigningKeyRequest {
                public_key_hex: "00".into(),
            }),
        ),
        (
            Method::DELETE,
            "/v1/signing-keys/current".into(),
            body(ReplaceSigningKeyRequest {
                key_fingerprint: "f".into(),
            }),
        ),
        (Method::GET, "/v1/signing-keys".into(), None),
        (
            Method::PUT,
            "/v1/signing-keys/f/status".into(),
            body(AdministerSigningKeyRequest {
                status: AdministrativeSigningKeyStatus::Retired,
            }),
        ),
        (
            Method::GET,
            format!("/v1/review-signature?kind={kind}&targetKey=k&revisionId=1&keyFingerprint=f"),
            None,
        ),
        (
            Method::POST,
            "/v1/review-signature".into(),
            body(SubmitReviewSignatureRequest {
                query: signature_query,
                signed_at: "t".into(),
                payload_digest: "d".into(),
                signature_hex: "00".into(),
            }),
        ),
        (Method::GET, "/v1/pending-signatures".into(), None),
        (Method::GET, "/v1/departure-acks/unsigned".into(), None),
        (
            Method::POST,
            "/v1/departure-ack-signatures/challenges".into(),
            body(ack_query.clone()),
        ),
        (
            Method::POST,
            "/v1/departure-ack-signatures".into(),
            body(SubmitAckSignaturesRequest {
                query: ack_query,
                signed_at: "t".into(),
                signatures: Vec::new(),
            }),
        ),
        (Method::GET, "/v1/users".into(), None),
        (
            Method::POST,
            "/v1/users".into(),
            body(CreateAccountRequest {
                username: "u".into(),
                full_name: "n".into(),
                qualifications: "q".into(),
                bio_markdown: "b".into(),
                role: ReviewerRole::Reviewer,
                password: "p".into(),
            }),
        ),
        (
            Method::PUT,
            format!("/v1/users/{nil}/profile"),
            body(UpdateReviewerProfileRequest {
                full_name: "n".into(),
                qualifications: "q".into(),
                bio_markdown: "b".into(),
                role: ReviewerRole::Reviewer,
                active: true,
                expected_profile_revision_id: 0,
            }),
        ),
        (
            Method::PUT,
            format!("/v1/users/{nil}/password"),
            body(RotateReviewerPasswordRequest {
                password: "p".into(),
            }),
        ),
        (
            Method::POST,
            format!("/v1/users/{nil}/sessions/revoke"),
            None,
        ),
    ]
}

/// Send one request through the real router and return the reply's status.
async fn status_of(case: &Case, authorization: Option<&str>) -> StatusCode {
    // Port 1 is closed: any handler that reached the database would fail with 500.
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_secs(2))
        .connect_lazy("postgres://postgres@127.0.0.1:1/none")
        .expect("lazy pool");
    let (method, uri, json) = case;
    let mut request = Request::builder().method(method.clone()).uri(uri);
    if let Some(value) = authorization {
        request = request.header(header::AUTHORIZATION, value);
    }
    let request = match json {
        Some(json) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => request.body(Body::empty()),
    }
    .expect("request");
    router(AppState::new(pool))
        .oneshot(request)
        .await
        .expect("the router never fails")
        .status()
}

#[tokio::test]
async fn every_authenticated_route_refuses_a_request_without_a_bearer_token() {
    for case in authenticated_requests() {
        // No header at all, a non-bearer scheme, and a bearer with no token.
        for authorization in [None, Some("Basic dTpw"), Some("Bearer ")] {
            assert_eq!(
                status_of(&case, authorization).await,
                StatusCode::UNAUTHORIZED,
                "{} {} with Authorization {authorization:?}",
                case.0,
                case.1,
            );
        }
    }
}

/// How often `name(` is called in `text`: `get(` counts, `budget(` does not.
fn calls(text: &str, name: &str) -> usize {
    text.match_indices(&format!("{name}("))
        .filter(|(at, _)| !text[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        .count()
}

/// The source text of the function that starts with `signature`, up to its closing brace.
fn function_body<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source.find(signature).expect("the function exists");
    let end = start + source[start..].find("\n}\n").expect("the function ends");
    &source[start..end]
}

/// A route added to `router()` must be added to the list above (or to
/// `PUBLIC_HANDLERS`, if it is open on purpose), or this fails.
///
/// axum cannot list a router's routes, so this counts the method calls in the
/// source text of `router()` and of `lab_effect_routes::routes()`, the one router it
/// merges in. Crude, but it turns "forgot the test" into a failure.
#[test]
fn every_route_in_the_router_is_covered() {
    let body = function_body(include_str!("lib.rs"), "pub fn router(");
    let merged = function_body(
        include_str!("lab_effect_routes.rs"),
        "pub(crate) fn routes(",
    );
    // The one merge this test knows how to count: its routes are counted below.
    assert_eq!(
        calls(body, "merge"),
        1,
        "router() merges an uncounted router"
    );
    assert!(body.contains(".merge(lab_effect_routes::routes())"));
    let body_without_merge = body.replace(".merge(lab_effect_routes::routes())", "");

    // The count below sees only these four methods, written in these functions. Any
    // other way of adding a route would be invisible to it, so each is refused until
    // this test is taught to count it.
    for unseen in [
        "patch",
        "head",
        "options",
        "trace",
        "connect",
        "any",
        "on",
        "nest",
        "nest_service",
        "merge",
        "route_service",
        "fallback",
        "fallback_service",
    ] {
        for text in [body_without_merge.as_str(), merged] {
            assert_eq!(
                calls(text, unseen),
                0,
                "a router calls {unseen}(, which this test cannot count",
            );
        }
    }

    let handlers: usize = ["get", "post", "put", "delete"]
        .iter()
        .map(|method| calls(body, method) + calls(merged, method))
        .sum();
    let listed = authenticated_requests();
    assert_eq!(
        handlers,
        PUBLIC_HANDLERS + listed.len(),
        "router() has a route this file does not list",
    );

    // A case listed twice would balance the count against a route left out.
    let distinct: HashSet<(String, &str)> = listed
        .iter()
        .map(|(method, uri, _)| {
            let path = uri.split('?').next().expect("split yields one item");
            (method.to_string(), path)
        })
        .collect();
    assert_eq!(distinct.len(), listed.len(), "a route is listed twice");
}
