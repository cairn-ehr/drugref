//! Tauri commands for lab-effect review (#294 step 4): load one (drug, analyte) pair's record and
//! append a ruling, and the class screen's search, class record and class ruling, through the
//! authenticated reviewer service. The service holds every rule; this adapter only forwards typed
//! requests (the webview never sees the bearer token).

use reqwest::Method;
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectRecordQuery, ClassSearchQuery, ClassSearchResponse,
    CreateClassLabEffectRulingRequest, CreateLabEffectRulingRequest, LabEffectRecord,
    LabEffectRecordQuery, NoEffectPreview,
};
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;

use crate::accounts::{response_json, AccountClient};
use crate::command_error::{
    decode_response, refusal, route_is_missing, send_json_checked, CommandError,
};

const RECORD_PATH: &str = "/v1/lab-effect-record";
const RULINGS_PATH: &str = "/v1/lab-effect-rulings";
const CLASSES_PATH: &str = "/v1/lab-effect-classes";
const CLASS_RECORD_PATH: &str = "/v1/lab-effect-class-record";
const CLASS_RULINGS_PATH: &str = "/v1/lab-effect-class-rulings";
const RULING_PREVIEW_PATH: &str = "/v1/lab-effect-rulings/preview";
const CLASS_RULING_PREVIEW_PATH: &str = "/v1/lab-effect-class-rulings/preview";

/// Send an authenticated GET with `query` as its query string and decode the JSON reply.
async fn get_json<Q: Serialize, T: DeserializeOwned>(
    client: &AccountClient,
    path: &str,
    query: &Q,
) -> Result<T, String> {
    let response = client
        .http
        .get(client.endpoint(path)?)
        .bearer_auth(client.token()?)
        .query(query)
        .send()
        .await
        .map_err(|error| format!("cannot reach the review service: {error}"))?;
    response_json(response).await
}

/// Load the open readings, quoted evidence and rulings for one `LABEFFECT:<uuid>:<analyte>` key.
#[tauri::command]
pub async fn load_lab_effect_record(
    target_key: String,
    client: tauri::State<'_, AccountClient>,
) -> Result<LabEffectRecord, String> {
    get_json(&client, RECORD_PATH, &LabEffectRecordQuery { target_key }).await
}

/// Append (or revise or withdraw) one lab-effect ruling as the signed-in reviewer. The form
/// branches on the failure (stale, unconfirmed), so it gets a [`CommandError`].
#[tauri::command]
pub async fn create_lab_effect_ruling(
    input: CreateLabEffectRulingRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<LabEffectRecord, CommandError> {
    send_json_checked(&client, Method::POST, RULINGS_PATH, Some(&input), true).await
}

/// Find classes that reach at least one drug, by literal text in their name.
#[tauri::command]
pub async fn search_lab_effect_classes(
    q: String,
    client: tauri::State<'_, AccountClient>,
) -> Result<ClassSearchResponse, String> {
    get_json(&client, CLASSES_PATH, &ClassSearchQuery { q }).await
}

/// Load one class's members, their evidence on the analyte, and the class rulings. With no
/// analyte the service picks (normally the one with readings from the most members).
#[tauri::command]
pub async fn load_class_lab_effect_record(
    class_uuid: Uuid,
    analyte_code: Option<String>,
    client: tauri::State<'_, AccountClient>,
) -> Result<ClassLabEffectRecord, String> {
    let query = ClassLabEffectRecordQuery {
        class_uuid,
        analyte_code,
    };
    get_json(&client, CLASS_RECORD_PATH, &query).await
}

/// Append a class ruling (`holds`) or take one back (`withdrawn`) as the signed-in reviewer.
/// Like a pair ruling, the form branches on a [`CommandError`].
#[tauri::command]
pub async fn create_class_lab_effect_ruling(
    input: CreateClassLabEffectRulingRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<ClassLabEffectRecord, CommandError> {
    send_json_checked(
        &client,
        Method::POST,
        CLASS_RULINGS_PATH,
        Some(&input),
        true,
    )
    .await
}

/// POST a ruling body to a preview route (#321) and read the reply with [`preview_reply`].
async fn post_preview<B: Serialize>(
    client: &AccountClient,
    path: &str,
    body: &B,
) -> Result<Option<NoEffectPreview>, CommandError> {
    let response = client
        .http
        .post(client.endpoint(path)?)
        .json(body)
        .bearer_auth(client.token()?)
        .send()
        .await
        .map_err(|error| CommandError::from(format!("cannot reach the review service: {error}")))?;
    preview_reply(response).await
}

/// Read a preview route's reply. `Ok(None)` means the service has no such route (see
/// [`route_is_missing`]), so the screen can still write, unguarded, against an older service;
/// a 404 in the service's own error envelope (an unknown class or analyte) and every other
/// failure is the usual [`CommandError`].
async fn preview_reply(
    response: reqwest::Response,
) -> Result<Option<NoEffectPreview>, CommandError> {
    let status = response.status();
    if status != reqwest::StatusCode::NOT_FOUND {
        return decode_response(response).await.map(Some);
    }
    let bytes = response.bytes().await.unwrap_or_default();
    if route_is_missing(status, &bytes) {
        Ok(None)
    } else {
        Err(refusal(status, &bytes))
    }
}

/// Preview what a drug ruling would leave ruled out on all four roles (drugref's "no effect"),
/// without writing anything. Takes the same body as `create_lab_effect_ruling`. `None`: the
/// service is too old to preview.
#[tauri::command]
pub async fn preview_lab_effect_ruling(
    input: CreateLabEffectRulingRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<Option<NoEffectPreview>, CommandError> {
    post_preview(&client, RULING_PREVIEW_PATH, &input).await
}

/// Like [`preview_lab_effect_ruling`], for a class ruling; takes the same body as
/// `create_class_lab_effect_ruling`.
#[tauri::command]
pub async fn preview_class_lab_effect_ruling(
    input: CreateClassLabEffectRulingRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<Option<NoEffectPreview>, CommandError> {
    post_preview(&client, CLASS_RULING_PREVIEW_PATH, &input).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No analyte leaves `analyteCode` out of the URL: sent empty, the service would look up
    /// an analyte named "" and answer 404 instead of picking one.
    #[test]
    fn a_class_record_request_omits_an_absent_analyte() {
        let url = |analyte_code: Option<&str>| {
            let query = ClassLabEffectRecordQuery {
                class_uuid: Uuid::nil(),
                analyte_code: analyte_code.map(String::from),
            };
            reqwest::Client::new()
                .get("http://localhost/")
                .query(&query)
                .build()
                .expect("request")
                .url()
                .query()
                .map(String::from)
        };
        let class = "classUuid=00000000-0000-0000-0000-000000000000";
        assert_eq!(url(None).as_deref(), Some(class));
        let named = format!("{class}&analyteCode=sodium");
        assert_eq!(url(Some("sodium")), Some(named));
    }

    /// Read one canned HTTP reply the way a preview command would.
    fn reply(status: u16, body: &str) -> Result<Option<NoEffectPreview>, CommandError> {
        let response = tauri::http::Response::builder()
            .status(status)
            .body(body.to_string())
            .expect("canned response");
        tauri::async_runtime::block_on(preview_reply(reqwest::Response::from(response)))
    }

    /// An older service (a bare 404) is "no preview", not an error; the service's own 404 and
    /// a refusal stay errors with their message and code; a 200 is the preview.
    #[test]
    fn a_missing_preview_route_is_no_preview_and_a_refusal_stays_an_error() {
        assert_eq!(reply(404, "").expect("an older service"), None);
        let unknown = reply(404, r#"{"error":"unknown class"}"#).expect_err("the service's 404");
        assert_eq!(unknown.message, "unknown class");
        let stale = reply(409, r#"{"error":"changed","code":"stale_form"}"#).expect_err("409");
        assert_eq!(stale.code, Some(reviewer_domain::ApiErrorCode::StaleForm));
        let body = r#"{"counts":true,"unchanged":false,"standing":null,"gains":[],"unmasked":[],"losses":[],
                      "digest":"d41d8cd98f00b204e9800998ecf8427e"}"#;
        let shown = reply(200, body).expect("a preview").expect("some");
        assert!(shown.counts && shown.gains.is_empty());
        assert_eq!(shown.unmasked, Some(Vec::new()));
    }
}
