//! Native trust boundary for the Drugref Reviewer desktop application.
//!
//! The Tauri core retains bearer tokens in process memory and exposes only typed,
//! narrowly scoped commands to the WebView.
#![deny(missing_docs)]

mod accounts;
mod ack_signing;
mod command_error;
mod departures;
mod ingest_no_effect;
mod lab_effects;
mod signing;

use tauri::Manager;

/// Configure native state, expose approved commands, and run the Tauri event loop.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(accounts::AccountClient::new())
        .setup(|app| {
            let directory = app
                .path()
                .app_local_data_dir()
                .map_err(|error| format!("cannot resolve local signing-vault path: {error}"))?;
            app.manage(signing::SigningClient::new(directory));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            accounts::startup_state,
            accounts::bootstrap_admin,
            accounts::login,
            accounts::load_review_queue,
            accounts::load_review_record,
            accounts::load_review_decision,
            accounts::create_review_decision,
            accounts::create_review_annotation,
            accounts::create_evidence_reference,
            departures::load_graded_pair_departures,
            departures::acknowledge_graded_pair_departure,
            ingest_no_effect::load_ingest_no_effect,
            ingest_no_effect::confirm_ingest_no_effect,
            lab_effects::load_lab_effect_record,
            lab_effects::create_lab_effect_ruling,
            lab_effects::search_lab_effect_classes,
            lab_effects::load_class_lab_effect_record,
            lab_effects::create_class_lab_effect_ruling,
            lab_effects::preview_lab_effect_ruling,
            lab_effects::preview_class_lab_effect_ruling,
            accounts::list_users,
            accounts::create_user,
            accounts::update_user_profile,
            accounts::rotate_user_password,
            accounts::revoke_user_sessions,
            signing::signing_status,
            signing::load_pending_signatures,
            signing::load_signing_key_trust,
            signing::administer_signing_key,
            signing::enrol_local_signing_key,
            signing::replace_local_signing_key,
            signing::prepare_review_signature,
            signing::complete_review_signature,
            ack_signing::load_unsigned_departure_acks,
            ack_signing::prepare_ack_signatures,
            ack_signing::complete_ack_signatures,
            accounts::logout,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
