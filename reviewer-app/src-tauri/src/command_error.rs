//! The error a Tauri command hands the GUI when it must branch on WHY a request failed (#320).
//!
//! Most commands return a plain `String` message, which the GUI only displays. A ruling form
//! must also tell two failures apart from every other one, and it must not do that by
//! matching message text (rewording either side would silently break it):
//!
//! - `code == Some(StaleForm)`: the service refused because the record changed since the form
//!   was loaded. The service sets this code; the GUI reloads and lets the reviewer decide again.
//! - `code == Some(NoEffectChanged)`: the "no effect" preview the reviewer saw no longer matches
//!   what the write would do (#321); the GUI previews again before the reviewer decides.
//! - `code == Some(RecordedNotReloaded)`: a 500 from the service itself saying the ruling WAS
//!   committed but its record could not be read back (#397); the GUI reloads and says so.
//! - `unconfirmed == true`: the request or its reply was lost, a success reply could not be
//!   read, or a 5xx came from something other than the service (a proxy). The service commits
//!   before it replies, so the ruling MAY already be live: the GUI must say "not confirmed",
//!   never "refused".

use reqwest::{Method, StatusCode};
use reviewer_domain::ApiErrorCode;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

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

    /// A failure that certainly wrote nothing, with no code to branch on.
    fn refused(message: String) -> Self {
        Self {
            message,
            code: None,
            unconfirmed: false,
        }
    }
}

/// A local failure (no service URL, not signed in): nothing was sent, nothing committed.
impl From<String> for CommandError {
    fn from(message: String) -> Self {
        Self::refused(message)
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
    let bytes = response.bytes().await.unwrap_or_default();
    Err(refusal(status, &bytes))
}

/// Turn a non-success reply into the error the GUI receives.
pub(crate) fn refusal(status: StatusCode, body: &[u8]) -> CommandError {
    match serde_json::from_slice::<RefusalBody>(body) {
        // The service's own envelope: it knows the outcome. Mostly a refusal that wrote
        // nothing; `RecordedNotReloaded` says it committed (#397). Either way not unconfirmed.
        Ok(body) => CommandError {
            message: body.error,
            // A code this build does not know (a newer service) is dropped, not the message.
            code: body.code.and_then(|code| serde_json::from_value(code).ok()),
            unconfirmed: false,
        },
        // Not the service's envelope, so something in front of it answered. A 5xx (a proxy's
        // 502/504) can follow a commit; a 4xx (e.g. axum's plain-text extractor rejection)
        // was refused before any handler ran.
        Err(_) if status.is_server_error() => CommandError::unconfirmed(format!(
            "review service request failed ({status}); its outcome is unknown"
        )),
        Err(_) => CommandError::refused(format!("review service request failed ({status})")),
    }
}

/// True when a reply says "this service has no such route": a 404 whose body is NOT the
/// service's own error envelope (an older service, or a proxy in front of one). A 404 that
/// carries the envelope (unknown class or analyte) is a real refusal and stays an error.
pub(crate) fn route_is_missing(status: StatusCode, body: &[u8]) -> bool {
    status == StatusCode::NOT_FOUND && serde_json::from_slice::<RefusalBody>(body).is_err()
}

/// [`reviewer_domain::ApiErrorBody`] with its code left undecoded, so an unknown code cannot
/// cost the message.
#[derive(Deserialize)]
struct RefusalBody {
    error: String,
    #[serde(default)]
    code: Option<serde_json::Value>,
}

/// Send one JSON request (bearer-authenticated when `authenticated`) and decode its reply into a
/// [`CommandError`] on failure.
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
    use reqwest::Method;
    use reviewer_domain::ApiErrorCode;
    use tauri::http;

    use super::{decode_response, route_is_missing, send_json_checked, CommandError};
    use crate::accounts::AccountClient;
    use reqwest::StatusCode;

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

    /// The service committed but could not read the record back (#397): its envelope and
    /// code reach the GUI, which reloads; it is not "unconfirmed" (the service knows).
    #[test]
    fn a_recorded_but_not_reloaded_reply_keeps_its_code() {
        let body = r#"{"error":"the ruling was recorded","code":"recorded_not_reloaded"}"#;
        let error = decode(500, body).unwrap_err();
        assert_eq!(error.code, Some(ApiErrorCode::RecordedNotReloaded));
        assert_eq!(error.message, "the ruling was recorded");
        assert!(!error.unconfirmed);
    }

    /// A 4xx with an unreadable body (e.g. axum's own plain-text extractor rejection) was
    /// refused before any handler ran: still a confirmed refusal.
    #[test]
    fn an_unreadable_client_error_is_still_confirmed() {
        let error = decode(422, "Failed to deserialize the JSON body").unwrap_err();
        assert!(!error.unconfirmed);
        assert!(error.message.contains("422"));
    }

    /// A 5xx the service did not write (a proxy's HTML 502/504) may follow a commit: unconfirmed.
    #[test]
    fn an_unreadable_server_error_is_unconfirmed() {
        for status in [500, 502, 504] {
            let error = decode(status, "<html>Bad Gateway</html>").unwrap_err();
            assert!(error.unconfirmed, "{status}");
            assert!(error.message.contains(&status.to_string()));
        }
    }

    /// A code this build does not know (a newer service) keeps the service's message.
    #[test]
    fn an_unknown_code_keeps_the_message() {
        let error = decode(409, r#"{"error":"clear reason","code":"some_new_code"}"#).unwrap_err();
        assert_eq!(error.message, "clear reason");
        assert_eq!(error.code, None);
        assert!(!error.unconfirmed);
    }

    /// A request that never got a reply may have committed; one never sent did not.
    #[test]
    fn a_lost_request_is_unconfirmed_but_a_local_failure_is_not() {
        let send = |client: &AccountClient, authenticated: bool| {
            tauri::async_runtime::block_on(send_json_checked::<(), serde_json::Value>(
                client,
                Method::POST,
                "/v1/anything",
                None,
                authenticated,
            ))
            .unwrap_err()
        };
        // Port 1 on loopback refuses the connection: the request was attempted and lost.
        let signed_in = AccountClient::for_tests("http://127.0.0.1:1", Some("token"));
        let lost = send(&signed_in, true);
        assert!(lost.unconfirmed);
        assert_eq!(lost.code, None);
        // Not signed in: nothing left the machine.
        let signed_out = AccountClient::for_tests("http://127.0.0.1:1", None);
        let local = send(&signed_out, true);
        assert!(!local.unconfirmed);
        assert!(local.message.contains("sign in"));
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

    /// Only a 404 without the service's envelope means "no such route"; every other reply keeps
    /// its normal error mapping.
    #[test]
    fn only_a_404_without_an_error_envelope_means_the_route_is_missing() {
        let envelope = br#"{"error":"unknown class","code":null}"#;
        assert!(route_is_missing(StatusCode::NOT_FOUND, b""));
        assert!(route_is_missing(StatusCode::NOT_FOUND, b"Not Found"));
        // A JSON body with no `error` field is no service refusal either.
        assert!(route_is_missing(StatusCode::NOT_FOUND, b"{}"));
        assert!(!route_is_missing(StatusCode::NOT_FOUND, envelope));
        assert!(!route_is_missing(StatusCode::CONFLICT, b""));
        assert!(!route_is_missing(StatusCode::BAD_GATEWAY, b"<html>"));
    }
}
