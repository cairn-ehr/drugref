//! Every route that validates its input answers 400 with the validation's own message
//! (#326 item 2).
//!
//! `router_auth_tests.rs` catches a handler that stops authenticating. It cannot
//! catch a handler that stops VALIDATING: the token check comes first, so without a
//! session no request gets that far. Deleting `.validate()` from
//! `create_lab_effect_ruling` compiled and left every test green; the request then
//! reached the write path un-normalised, with only the database CHECKs behind it.
//!
//! This file sends the same request list as `router_auth_tests.rs`, now with a live
//! administrator session. Each request carries input its handler must refuse, and
//! `REFUSALS` states the message expected. THE MESSAGE IS THE POINT: a 400 alone could
//! come from anywhere, but these texts are written only in `reviewer-domain`'s
//! validation, and each was chosen so that nothing behind the handler says the same
//! (checked by deleting each handler's validation in turn and watching this fail).
//!
//! The messages are restated here by hand, not computed by calling `validate()`: an
//! expectation driven off the code under test would agree with whatever it said.

use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
};
use reviewer_domain::{ApiErrorBody, CreateAccountRequest, ReviewerRole};
use sqlx::PgPool;
use tower::ServiceExt;

use crate::{
    live_accounts,
    live_graded_seed::live_pool,
    router,
    router_auth_tests::{authenticated_requests, Case},
    router_session_tests::{seed_reviewer, seed_session},
    AppState,
};

/// Method, path, and the message the route's validation must answer the request in
/// `authenticated_requests()` with.
const REFUSALS: &[(&str, &str, &str)] = &[
    ("GET", "/v1/review-queue", "page must be between 1 and 1000000"),
    ("GET", "/v1/review-record", "targetKey is not a canonical review target key"),
    ("GET", "/v1/review-decision", "targetKey is not a canonical review target key"),
    ("POST", "/v1/review-decision", "targetKey is not a canonical review target key"),
    ("POST", "/v1/review-annotations", "targetKey is not a canonical review target key"),
    ("POST", "/v1/lab-effect-rulings", "targetKey is not a canonical lab-effect key"),
    ("POST", "/v1/lab-effect-class-rulings", "expectedReachDigest is required for holds"),
    ("POST", "/v1/graded-pair-departures/acknowledgements", "rulingId must be positive"),
    ("POST", "/v1/review-evidence-references", "targetKey is not a canonical review target key"),
    ("POST", "/v1/signing-keys/current", "publicKeyHex must be 64 lowercase hexadecimal characters"),
    ("DELETE", "/v1/signing-keys/current", "keyFingerprint must be 64 lowercase hexadecimal characters"),
    ("PUT", "/v1/signing-keys/f/status", "keyFingerprint must be 64 lowercase hexadecimal characters"),
    ("GET", "/v1/review-signature", "targetKey is not a canonical review target key"),
    ("POST", "/v1/review-signature", "targetKey is not a canonical review target key"),
    ("POST", "/v1/departure-ack-signatures/challenges", "keyFingerprint must be 64 lowercase hexadecimal characters"),
    ("POST", "/v1/departure-ack-signatures", "keyFingerprint must be 64 lowercase hexadecimal characters"),
    ("POST", "/v1/users", "username must be 3-64 lowercase letters, digits, dots, underscores or hyphens, and start with a letter"),
    (
        "PUT",
        "/v1/users/00000000-0000-0000-0000-000000000000/profile",
        "expected profile revision id must be positive",
    ),
    (
        "PUT",
        "/v1/users/00000000-0000-0000-0000-000000000000/password",
        "password must contain between 12 and 256 characters",
    ),
];

/// Routes that take a query string but have no validation step in the handler: the
/// function behind each parses the input itself, so no caller can skip it.
const PARSED_BEHIND_THE_HANDLER: &[(&str, &str)] = &[
    ("GET", "/v1/lab-effect-record"), // `lab_effects::load` parses the target key
    ("GET", "/v1/lab-effect-classes"), // free search text, escaped for ILIKE
    ("GET", "/v1/lab-effect-class-record"), // `load_class` checks the analyte code
];

/// A case's method and its path without the query string: the key of both lists.
fn key(case: &Case) -> (&str, &str) {
    let path = case.1.split('?').next().expect("split yields one item");
    (case.0.as_str(), path)
}

/// The message `REFUSALS` expects for this case, if its route validates.
fn refusal(case: &Case) -> Option<&'static str> {
    REFUSALS
        .iter()
        .find(|(method, path, _)| (*method, *path) == key(case))
        .map(|(_, _, message)| *message)
}

/// Send one request through the real router; return the status and the error text.
async fn reply_of(pool: &PgPool, case: &Case, token: Option<&str>) -> (StatusCode, String) {
    let (method, uri, json) = case;
    let mut request = Request::builder().method(method.clone()).uri(uri);
    if let Some(token) = token {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let request = match json {
        Some(json) => request
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json.to_string())),
        None => request.body(Body::empty()),
    }
    .expect("request");
    let response = router(AppState::new(pool.clone()))
        .oneshot(request)
        .await
        .expect("the router never fails");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("response body");
    // A success carries no error body; report it as empty text.
    let error = serde_json::from_slice::<ApiErrorBody>(&bytes)
        .map(|body| body.error)
        .unwrap_or_default();
    (status, error)
}

/// A route that takes a body or a query string must be in one of the two lists, and
/// each list entry must be a real route. Needs no database, so a new input-taking
/// route fails here on any machine until someone decides where it is validated.
#[test]
fn every_route_with_input_says_where_it_is_validated() {
    let cases = authenticated_requests();
    for case in &cases {
        let takes_input = case.2.is_some() || case.1.contains('?');
        let parsed_behind = PARSED_BEHIND_THE_HANDLER.contains(&key(case));
        assert_eq!(
            usize::from(refusal(case).is_some()) + usize::from(parsed_behind),
            usize::from(takes_input),
            "{} {} must be in exactly one of REFUSALS and PARSED_BEHIND_THE_HANDLER \
             if it takes input, and in neither if it does not",
            case.0,
            case.1,
        );
    }
    let listed = REFUSALS
        .iter()
        .map(|(method, path, _)| (*method, *path))
        .chain(PARSED_BEHIND_THE_HANDLER.iter().copied());
    for entry in listed {
        assert_eq!(
            cases.iter().filter(|case| key(case) == entry).count(),
            1,
            "{entry:?} is listed here but is not a route",
        );
    }
}

#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_every_validating_route_refuses_invalid_input_with_its_message() {
    let pool = live_pool().await;
    // Held to the end of the test: the account administration test needs a database
    // with no administrator, and this test adds one (`live_accounts.rs`).
    let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL").expect("checked above");
    let _serialised = live_accounts::serialise(&database_url).await;
    let administrator = seed_reviewer(&pool, "administrator", true).await;
    let token = seed_session(&pool, administrator, 1).await;

    // CONTROL: the session is let in on an administrator route, so no 400 below can
    // be a refusal of the session.
    let users: Case = (Method::GET, "/v1/users".into(), None);
    assert_eq!(
        reply_of(&pool, &users, Some(&token)).await.0,
        StatusCode::OK
    );

    for case in authenticated_requests() {
        let Some(message) = refusal(&case) else {
            continue;
        };
        let (status, error) = reply_of(&pool, &case, Some(&token)).await;
        assert_eq!(
            (status, error.as_str()),
            (StatusCode::BAD_REQUEST, message),
            "{} {}",
            case.0,
            case.1,
        );
    }

    // The one PUBLIC route that validates: bootstrap. Validation runs before the
    // database is asked whether a first administrator is still needed.
    let bootstrap: Case = (
        Method::POST,
        "/v1/bootstrap/admin".into(),
        Some(
            serde_json::to_value(CreateAccountRequest {
                username: "u".into(),
                full_name: "n".into(),
                qualifications: "q".into(),
                bio_markdown: "b".into(),
                role: ReviewerRole::Reviewer,
                password: "p".into(),
            })
            .expect("request serialises"),
        ),
    );
    assert_eq!(
        reply_of(&pool, &bootstrap, None).await,
        (StatusCode::BAD_REQUEST, "username must be 3-64 lowercase letters, digits, dots, underscores or hyphens, and start with a letter".into()),
    );
}
