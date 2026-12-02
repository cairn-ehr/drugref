//! Only a live session of an active reviewer gets past the router (#326 item 1).
//!
//! `router_auth_tests.rs` proves that a request with NO token is refused, and needs
//! no database. This file proves the other half: which tokens are accepted. That is
//! decided by one SQL statement, `store::authenticate`, which had no test at all:
//! deleting its expiry check, its revocation check or its `p.active` check left every
//! test green, and so did deleting `require_admin` from an administrator route.
//!
//! Each refusal below is paired with a CONTROL that is let in (200), so a 401 can
//! only come from the one thing that case changes, not from a mistake in the seeding.
//!
//! Sessions are written straight into `drugref.auth_session` because the service
//! itself can only issue one that is live now; an expired one has to be back-dated.
//! The rows are uniquely keyed and left in place, like every other live test's.

use axum::{
    body::Body,
    http::{header, Request, StatusCode},
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use tower::ServiceExt;
use uuid::Uuid;

use crate::{auth::token_digest, live_accounts::TEST_ADMIN_PREFIX, router, AppState};

/// Any authenticated route a plain reviewer may read, with no side effect.
const REVIEWER_ROUTE: &str = "/v1/signing-keys/current";
/// A route only an administrator may read.
const ADMINISTRATOR_ROUTE: &str = "/v1/users";

/// Seed an account with this role (`reviewer` or `administrator`) whose current
/// profile is active or not.
///
/// An administrator gets the `TEST_ADMIN_PREFIX` username, so the account
/// administration test can retire it afterwards (it needs a database with no
/// administrator). A caller that seeds one must also hold `live_accounts::serialise`.
pub(super) async fn seed_reviewer(pool: &PgPool, role: &str, active: bool) -> Uuid {
    let reviewer_uuid = Uuid::new_v4();
    let prefix = if role == "administrator" {
        TEST_ADMIN_PREFIX
    } else {
        "s"
    };
    sqlx::query("INSERT INTO drugref.reviewer_account (reviewer_uuid, username) VALUES ($1, $2)")
        .bind(reviewer_uuid)
        .bind(format!("{prefix}{}", reviewer_uuid.simple()))
        .execute(pool)
        .await
        .expect("test reviewer");
    sqlx::query(
        "INSERT INTO drugref.reviewer_profile \
         (reviewer_uuid, full_name, role, active, recorded_by) \
         VALUES ($1, 'Session Test Reviewer', $2, $3, $1)",
    )
    .bind(reviewer_uuid)
    .bind(role)
    .bind(active)
    .execute(pool)
    .await
    .expect("test reviewer profile");
    reviewer_uuid
}

/// Seed a session issued two hours ago that expires `expires_in_hours` from now
/// (negative = already expired), and return its raw bearer token.
pub(super) async fn seed_session(
    pool: &PgPool,
    reviewer_uuid: Uuid,
    expires_in_hours: i32,
) -> String {
    let token = format!("live-session-test-{}", Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO drugref.auth_session \
         (session_uuid, reviewer_uuid, token_digest, issued_at, expires_at) \
         VALUES ($1, $2, $3, now() - interval '2 hours', now() + $4 * interval '1 hour')",
    )
    .bind(Uuid::new_v4())
    .bind(reviewer_uuid)
    .bind(token_digest(&token).as_slice())
    .bind(expires_in_hours)
    .execute(pool)
    .await
    .expect("test session");
    token
}

/// Send `GET path` with this bearer token through the real router.
async fn status_of(pool: &PgPool, path: &str, token: &str) -> StatusCode {
    let request = Request::builder()
        .uri(path)
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .expect("request");
    router(AppState::new(pool.clone()))
        .oneshot(request)
        .await
        .expect("the router never fails")
        .status()
}

#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_only_a_live_session_of_an_active_reviewer_is_let_in() {
    let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated test database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("session test database");
    let reviewer = seed_reviewer(&pool, "reviewer", true).await;

    // CONTROL: a live session of an active reviewer is let in.
    let live = seed_session(&pool, reviewer, 1).await;
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, &live).await,
        StatusCode::OK
    );

    // A token no session was ever issued for.
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, "never-issued").await,
        StatusCode::UNAUTHORIZED,
        "unknown token"
    );

    // The same reviewer's session, expired an hour ago.
    let expired = seed_session(&pool, reviewer, -1).await;
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, &expired).await,
        StatusCode::UNAUTHORIZED,
        "expired session"
    );

    // A session that works, is revoked (as logout does), and then no longer works.
    let revoked = seed_session(&pool, reviewer, 1).await;
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, &revoked).await,
        StatusCode::OK
    );
    sqlx::query(
        "INSERT INTO drugref.auth_session_revocation (session_uuid, reason) \
         SELECT session_uuid, 'logout' FROM drugref.auth_session WHERE token_digest = $1",
    )
    .bind(token_digest(&revoked).as_slice())
    .execute(&pool)
    .await
    .expect("revocation");
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, &revoked).await,
        StatusCode::UNAUTHORIZED,
        "revoked session"
    );

    // An unexpired, unrevoked session of a reviewer whose profile is inactive.
    let inactive = seed_reviewer(&pool, "reviewer", false).await;
    let inactive_session = seed_session(&pool, inactive, 1).await;
    assert_eq!(
        status_of(&pool, REVIEWER_ROUTE, &inactive_session).await,
        StatusCode::UNAUTHORIZED,
        "inactive reviewer"
    );

    // A reviewer is who they say they are, but is not an administrator: 403, not 401.
    assert_eq!(
        status_of(&pool, ADMINISTRATOR_ROUTE, &live).await,
        StatusCode::FORBIDDEN,
        "reviewer on an administrator route"
    );
}
