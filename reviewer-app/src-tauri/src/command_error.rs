//! The error a Tauri command hands the GUI when it must branch on WHY a request failed (#320).
//!
//! Most commands return a plain `String` message, which the GUI only displays. A ruling form
//! must also tell two failures apart from every other one, and it must not do that by
//! matching message text (rewording either side would silently break it):
//!
//! - `code == Some(StaleForm)`: the service refused because the record changed since the form
//!   was loaded. The service sets this code; the GUI reloads and lets the reviewer decide again.
//! - `unconfirmed == true`: the request or its reply was lost, or the reply could not be read.
//!   The service commits before it replies, so the ruling MAY already be live: the GUI must
//!   say "not confirmed", never "refused".

use reqwest::Method;
use reviewer_domain::{ApiErrorBody, ApiErrorCode};
use serde::{de::DeserializeOwned, Serialize};

use crate::accounts::AccountClient;

/// A failed command, serialised to the webview as `{ message, code, unconfirmed }`.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    /// Safe human-readable text, shown to the reviewer as it is.
    pub message: String,
    /// The service's machine-readable refusal reason, when it gave one.
    pub code: Option<ApiErrorCode>,
    /// True when the outcome is unknown: the write may have committed.
    pub unconfirmed: bool,
}

impl CommandError {
    /// A failure whose outcome is unknown (see the module docs).
    fn unconfirmed(message: String) -> Self {
        Self {
            message,
            code: None,
            unconfirmed: true,
        }
    }
}

/// A local failure (no service URL, not signed in): nothing was sent, nothing committed.
impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
            unconfirmed: false,
        }
    }
}

/// Decode a successful JSON response, or turn a refusal into its message and code.
pub(crate) async fn decode_response<T: DeserializeOwned>(
    response: reqwest::Response,
) -> Result<T, CommandError> {
    let status = response.status();
    if status.is_success() {
        // The service committed and replied; only the reading failed.
        return response.json::<T>().await.map_err(|error| {
            CommandError::unconfirmed(format!("review service returned invalid JSON: {error}"))
        });
    }
    // A non-2xx is a refusal: the service wrote nothing, whatever its body says.
    Err(match response.json::<ApiErrorBody>().await {
        Ok(body) => CommandError {
            message: body.error,
            code: body.code,
            unconfirmed: false,
        },
        Err(_) => format!("review service request failed ({status})").into(),
    })
}

/// Send one authenticated JSON request and decode its reply into a [`CommandError`] on failure.
pub(crate) async fn send_json_checked<B: Serialize, T: DeserializeOwned>(
    client: &AccountClient,
    method: Method,
    path: &str,
    body: Option<&B>,
    authenticated: bool,
) -> Result<T, CommandError> {
    let mut request = client.http.request(method, client.endpoint(path)?);
    if let Some(body) = body {
        request = request.json(body);
    }
    if authenticated {
        request = request.bearer_auth(client.token()?);
    }
    let response = request.send().await.map_err(|error| {
        CommandError::unconfirmed(format!("cannot reach the review service: {error}"))
    })?;
    decode_response(response).await
}

#[cfg(test)]
mod tests {
    use reviewer_domain::ApiErrorCode;
    use tauri::http;

    use super::{decode_response, CommandError};

    /// Decode one canned HTTP reply the way a command would.
    fn decode(status: u16, body: &str) -> Result<serde_json::Value, CommandError> {
        let response = http::Response::builder()
            .status(status)
            .body(body.to_string())
            .expect("canned response");
        tauri::async_runtime::block_on(decode_response(reqwest::Response::from(response)))
    }

    /// The service's stale code reaches the GUI; another 409 does not look stale.
    #[test]
    fn a_refusal_carries_the_service_code_and_is_confirmed() {
        let stale = decode(409, r#"{"error":"changed","code":"stale_form"}"#).unwrap_err();
        assert_eq!(stale.code, Some(ApiErrorCode::StaleForm));
        assert!(!stale.unconfirmed);
        let other = decode(409, r#"{"error":"no readings left"}"#).unwrap_err();
        assert_eq!(other.code, None);
        assert_eq!(other.message, "no readings left");
        assert!(!other.unconfirmed);
    }

    /// A refusal with an unreadable body is still a refusal, never "unconfirmed".
    #[test]
    fn an_unreadable_refusal_is_still_confirmed() {
        let error = decode(500, "<html>").unwrap_err();
        assert!(!error.unconfirmed);
        assert!(error.message.contains("500"));
    }

    /// A 2xx the adapter cannot read may have committed: unconfirmed.
    #[test]
    fn an_unreadable_success_is_unconfirmed() {
        let error = decode(200, "not json").unwrap_err();
        assert!(error.unconfirmed);
        assert_eq!(error.code, None);
    }

    /// Pin the webview's field names.
    #[test]
    fn serialises_in_camel_case() {
        let error = CommandError {
            message: "m".into(),
            code: Some(ApiErrorCode::StaleForm),
            unconfirmed: false,
        };
        assert_eq!(
            serde_json::to_value(&error).expect("encode"),
            serde_json::json!({"message": "m", "code": "stale_form", "unconfirmed": false})
        );
    }
}
