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
//! administrator session. The request of each route in `REFUSALS` carries input the
//! route must refuse, and `REFUSALS` states the message expected. THE MESSAGE IS THE
//! POINT: a 400 alone could come from anywhere, but each text is written in one place
//! only (`reviewer-domain`'s validation, with the one exception marked in the list),
//! and each was chosen so that nothing behind the validation says the same (checked
//! by deleting each validation statement in turn and watching this fail).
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

/// Method, path, and the message the route must answer the request in
/// `authenticated_requests()` with. Unless marked, the text is `reviewer-domain`'s and
/// the validation step is in the handler.
const REFUSALS: &[(&str, &str, &str)] = &[
    ("GET", "/v1/review-queue", "page must be between 1 and 1000000"),
    ("GET", "/v1/review-record", "targetKey is not a canonical review target key"),
    ("GET", "/v1/review-decision", "targetKey is not a canonical review target key"),
    ("POST", "/v1/review-decision", "targetKey is not a canonical review target key"),
    ("POST", "/v1/review-annotations", "targetKey is not a canonical review target key"),
    // No handler step: `lab_effects::load` parses the key itself, and the text is the
    // service's own (`lab_effects.rs`), not the domain's.
    ("GET", "/v1/lab-effect-record", "targetKey is not canonical"),
    ("POST", "/v1/lab-effect-rulings", "targetKey is not a canonical lab-effect key"),
    ("POST", "/v1/lab-effect-rulings/preview", "targetKey is not a canonical lab-effect key"),
    // Validated in `create_class` / `preview_class`, the functions behind the handlers.
    ("POST", "/v1/lab-effect-class-rulings", "expectedReachDigest is required for holds and does_not_hold"),
    ("POST", "/v1/lab-effect-class-rulings/preview", "expectedReachDigest is required for holds and does_not_hold"),
    ("POST", "/v1/graded-pair-departures/acknowledgements", "rulingId must be positive"),
    ("POST", "/v1/ingest-no-effect/confirmations", "expectedDigest must be 64 lowercase hexadecimal characters"),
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

/// Routes that take a query string, have no validation step, and have no refusal to
/// pin here: the extractor types the input and the function behind each handles it.
const PARSED_BEHIND_THE_HANDLER: &[(&str, &str)] = &[
    ("GET", "/v1/lab-effect-classes"), // free search text, escaped for ILIKE
    ("GET", "/v1/lab-effect-class-record"), // a UUID; `load_class` looks up or picks the analyte
];

/// Routes that take no body and no query string, so there is nothing to validate. A
/// path parameter here is typed by the extractor (a UUID). A route that VALIDATES a
/// path parameter belongs in `REFUSALS`, as `PUT /v1/signing-keys/{..}/status` is.
const NO_INPUT: &[(&str, &str)] = &[
    ("POST", "/v1/sessions/current"),
    ("GET", "/v1/graded-pair-departures"),
    ("GET", "/v1/ingest-no-effect"),
    ("GET", "/v1/signing-keys/current"),
    ("GET", "/v1/signing-keys"),
    ("GET", "/v1/pending-signatures"),
    ("GET", "/v1/departure-acks/unsigned"),
    ("GET", "/v1/users"),
    (
        "POST",
        "/v1/users/00000000-0000-0000-0000-000000000000/sessions/revoke",
    ),
];

/// The handler files that take a query string, for the extractor count below.
const QUERY_HANDLER_SOURCES: &[&str] = &[
    include_str!("lib.rs"),
    include_str!("class_lab_effects.rs"),
    include_str!("signing_routes.rs"),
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

/// Every authenticated route must be in exactly one of the three lists, and each
/// list entry must be a real route. Needs no database, so a new route fails here on
/// any machine until someone decides where its input is validated.
///
/// NOT COVERED: the public routes (bootstrap is pinned by hand in the live test
/// below; login has no validation step).
#[test]
fn every_route_with_input_says_where_it_is_validated() {
    let cases = authenticated_requests();
    for case in &cases {
        let no_input = NO_INPUT.contains(&key(case));
        assert_eq!(
            usize::from(refusal(case).is_some())
                + usize::from(PARSED_BEHIND_THE_HANDLER.contains(&key(case)))
                + usize::from(no_input),
            1,
            "{} {} must be in exactly one of REFUSALS, PARSED_BEHIND_THE_HANDLER and \
             NO_INPUT",
            case.0,
            case.1,
        );
        assert!(
            !(no_input && (case.2.is_some() || case.1.contains('?'))),
            "{} {} is in NO_INPUT but its request carries a body or a query string",
            case.0,
            case.1,
        );
    }
    let listed = REFUSALS
        .iter()
        .map(|(method, path, _)| (*method, *path))
        .chain(PARSED_BEHIND_THE_HANDLER.iter().copied())
        .chain(NO_INPUT.iter().copied());
    for entry in listed {
        assert_eq!(
            cases.iter().filter(|case| key(case) == entry).count(),
            1,
            "{entry:?} is listed here but is not a route",
        );
    }

    // A handler whose query string is all-optional could be listed without one and
    // filed under NO_INPUT. So every `Query<..>` extractor in the source must have a
    // request with a query string.
    // shortcut: counts three files, add a new handler file that takes a query here.
    let extractors: usize = QUERY_HANDLER_SOURCES
        .iter()
        .map(|source| source.matches(": Query<").count())
        .sum();
    assert_eq!(
        extractors,
        cases.iter().filter(|case| case.1.contains('?')).count(),
        "a handler takes a query string that its request in router_auth_tests.rs lacks",
    );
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
