//! Tauri commands for lab-effect review (#294 step 4): load one (drug, analyte) pair's record and
//! append a ruling, and the class screen's search, class record and class ruling, through the
//! authenticated reviewer service. The service holds every rule; this adapter only forwards typed
//! requests (the webview never sees the bearer token).

use reqwest::Method;
use reviewer_domain::{
    ClassLabEffectRecord, ClassLabEffectRecordQuery, ClassSearchQuery, ClassSearchResponse,
    CreateClassLabEffectRulingRequest, CreateLabEffectRulingRequest, LabEffectRecord,
    LabEffectRecordQuery,
};
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;

use crate::accounts::{response_json, AccountClient};
use crate::command_error::{send_json_checked, CommandError};

const RECORD_PATH: &str = "/v1/lab-effect-record";
const RULINGS_PATH: &str = "/v1/lab-effect-rulings";
const CLASSES_PATH: &str = "/v1/lab-effect-classes";
const CLASS_RECORD_PATH: &str = "/v1/lab-effect-class-record";
const CLASS_RULINGS_PATH: &str = "/v1/lab-effect-class-rulings";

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
}
