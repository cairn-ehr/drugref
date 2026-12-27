//! Tauri commands for the "no effect" answers an ingest created (#406): list the ones no
//! reviewer has seen, and confirm the list as the signed-in reviewer. The service takes
//! the reviewer from the session; no name crosses this boundary.

use reqwest::Method;
use reviewer_domain::{
    ConfirmIngestNoEffectRequest, IngestNoEffectConfirmation, IngestNoEffectList,
};

use crate::{
    accounts::{send_json, AccountClient},
    command_error::{send_json_checked, CommandError},
};

const LIST_PATH: &str = "/v1/ingest-no-effect";
const CONFIRMATIONS_PATH: &str = "/v1/ingest-no-effect/confirmations";

/// Load every ingest-made "no effect" no reviewer has seen, with the list's digest.
#[tauri::command]
pub async fn load_ingest_no_effect(
    client: tauri::State<'_, AccountClient>,
) -> Result<IngestNoEffectList, String> {
    send_json::<(), _>(&client, Method::GET, LIST_PATH, None, true).await
}

/// Record that the signed-in reviewer has seen the list `input` names. The screen branches
/// on the failure (the list changed, or the outcome is unknown), so it gets a
/// [`CommandError`].
#[tauri::command]
pub async fn confirm_ingest_no_effect(
    input: ConfirmIngestNoEffectRequest,
    client: tauri::State<'_, AccountClient>,
) -> Result<IngestNoEffectConfirmation, CommandError> {
    send_json_checked(
        &client,
        Method::POST,
        CONFIRMATIONS_PATH,
        Some(&input),
        true,
    )
    .await
}
