//! Safe HTTP error translation for reviewer service failures.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use reviewer_domain::{ApiErrorBody, ApiErrorCode};

/// HTTP status and client-safe message returned by reviewer service handlers.
#[derive(Debug)]
pub struct AppError {
    status: StatusCode,
    message: String,
    /// Machine-readable reason a client branches on (#320); `None` for most errors.
    code: Option<ApiErrorCode>,
}

impl AppError {
    /// Construct a client-visible validation failure.
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    /// Construct the deliberately generic authentication failure.
    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "invalid username or password")
    }

    /// Construct an authorisation failure for administrator-only operations.
    pub fn forbidden() -> Self {
        Self::new(StatusCode::FORBIDDEN, "administrator access required")
    }

    /// Construct an authorisation failure with a workflow-specific safe message.
    pub fn forbidden_message(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, message)
    }

    /// Construct a client-visible uniqueness or state conflict. For a form loaded against
    /// something that changed meanwhile, use [`Self::stale`] so clients can branch on it.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, message)
    }

    /// Construct the 409 for a form loaded against something that changed meanwhile. The
    /// `stale_form` code, not the wording, is what tells the GUI to reload (#320).
    pub fn stale(message: impl Into<String>) -> Self {
        Self {
            code: Some(ApiErrorCode::StaleForm),
            ..Self::new(StatusCode::CONFLICT, message)
        }
    }

    /// Construct the 409 for a ruling write whose "no effect" gains are not the ones the
    /// reviewer previewed (issue 321). The `no_effect_changed` code tells the app to run the
    /// preview again and ask the reviewer to confirm what changed; nothing was written.
    pub fn no_effect_changed(message: impl Into<String>) -> Self {
        Self {
            code: Some(ApiErrorCode::NoEffectChanged),
            ..Self::new(StatusCode::CONFLICT, message)
        }
    }

    /// Construct the 500 for a ruling write that COMMITTED but whose refreshed record could
    /// not then be read (#397). The record is read after commit, so the table-wide lock is
    /// not held for it; if that read fails the ruling is still live, so the answer must say
    /// "recorded" (code `recorded_not_reloaded`: the app reloads) and never read as a failed
    /// write. `cause` is logged with the committed `ruling_id`, not shown; a database
    /// cause's detail is in the `internal` log line just before (its message is generic).
    pub fn recorded_not_reloaded(cause: AppError, ruling_id: i64) -> Self {
        tracing::error!(
            ruling_id,
            error = %cause.message,
            "ruling recorded; reading the record failed"
        );
        Self {
            code: Some(ApiErrorCode::RecordedNotReloaded),
            ..Self::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "the ruling was recorded, but the updated record could not be read; reload the record to see it",
            )
        }
    }

    /// Construct a client-visible missing-resource response.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
    }

    /// Construct a temporary-unavailability response with a safe message.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(StatusCode::SERVICE_UNAVAILABLE, message)
    }

    /// The HTTP status, for tests that assert which refusal a path returns.
    #[cfg(test)]
    pub(crate) fn status(&self) -> StatusCode {
        self.status
    }

    /// The machine-readable code, for tests that assert a 409 is (or is not) a stale form.
    #[cfg(test)]
    pub(crate) fn code(&self) -> Option<ApiErrorCode> {
        self.code
    }

    /// The client-visible message: what a refusal says, for tests and for logs
    /// that record why a signature was rejected.
    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    /// Construct the fixed response used when login rate limits are exhausted.
    pub fn too_many_requests() -> Self {
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too many login attempts; try again shortly",
        )
    }

    /// Log internal detail and return a non-sensitive service failure.
    pub fn internal(message: impl Into<String>) -> Self {
        let detail = message.into();
        tracing::error!(error = %detail, "review service internal error");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "review service error")
    }

    /// Construct an error from an explicit status and safe message.
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            code: None,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ApiErrorBody {
                error: self.message,
                code: self.code,
            }),
        )
            .into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::internal(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::to_bytes, http::StatusCode, response::IntoResponse};
    use reviewer_domain::{ApiErrorBody, ApiErrorCode};

    use super::AppError;

    /// Decode the status and JSON error body one `AppError` turns into.
    async fn wire(error: AppError) -> (StatusCode, ApiErrorBody) {
        let response = error.into_response();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 64 * 1024)
            .await
            .expect("response body");
        (status, serde_json::from_slice(&bytes).expect("error body"))
    }

    /// A stale form is a 409 that SAYS so in a code (#320); any other 409 carries none, so
    /// the GUI cannot mistake "no readings left" for "reload".
    #[tokio::test]
    async fn only_a_stale_form_carries_the_stale_code() {
        let (status, body) = wire(AppError::stale("changed meanwhile")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body.error, "changed meanwhile");
        assert_eq!(body.code, Some(ApiErrorCode::StaleForm));
        let (status, body) = wire(AppError::conflict("no readings left")).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body.code, None);
    }

    /// A ruling that committed but whose refreshed record could not be read (#397) must
    /// not read as a failed write: a 500 that SAYS it was recorded, with a code the app
    /// branches on to reload. The cause is logged, never shown.
    #[tokio::test]
    async fn a_failed_reload_after_commit_says_recorded() {
        let cause = AppError::internal("connection reset while reading the record");
        let (status, body) = wire(AppError::recorded_not_reloaded(cause, 7)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(body.code, Some(ApiErrorCode::RecordedNotReloaded));
        assert!(body.error.contains("was recorded"), "{}", body.error);
        assert!(!body.error.contains("connection reset"), "{}", body.error);
    }
}
