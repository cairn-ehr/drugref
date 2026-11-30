//! Tauri commands for lab-effect review (#294 step 4): load one (drug, analyte) pair's record and
//! append a ruling, through the authenticated reviewer service. The service holds every rule; this
//! adapter only forwards typed requests (the webview never sees the bearer token).

use reqwest::Method;
use reviewer_domain::{CreateLabEffectRulingRequest, LabEffectRecord, LabEffectRecordQuery};

use crate::accounts::{response_json, send_json, AccountClient};

const RECORD_PATH: &str = "/v1/lab-effect-record";
const RULINGS_PATH: &str = "/v1/lab-effect-rulings";

/// Load the open readings, quoted evidence and rulings for one `LABEFFECT:<uuid>:<analyte>` key.
#[tauri::command]
pub async fn load_lab_effect_record(
    target_key: String,
    client: tauri::State<'_, AccountClient>,
) -> Result<LabEffectRecord, String> {
    let response = client
        .http
        .get(client.endpoint(RECORD_PATH)?)
        .bearer_auth(client.token()?)
        .query(&LabEffectRecordQuery { target_key })
        .send()
        .await
        .map_err(|error| format!("cannot reach the review service: {error}"))?;
    response_json(response).await
}

/// Append (or revise) one lab-effect ruling as the signed-in reviewer.
#[tauri::command]
pub async fn create_lab_effect_ruling(
    input: CreateLabEffectRulingRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<LabEffectRecord, String> {
    send_json(&client, Method::POST, RULINGS_PATH, Some(&input), true).await
}
