//! Native-only encrypted signing vault and detached-signature workflow.
//!
//! The WebView can request enrolment, preview, and confirmation, but cannot read key
//! material or ask the Stronghold engine to sign arbitrary bytes. The encrypted vault
//! is opened only for one operation and its key provider is dropped immediately.
//!
//! The Stronghold vault itself (key derivation, the snapshot, salt and fingerprint
//! files, and the one function that signs) is the private submodule `vault` (#295).
//! Nothing outside this module can reach it except through `sign_locally`.

use std::{fs, path::PathBuf, sync::Mutex};

use iota_stronghold::procedures::{Slip10Generate, StrongholdProcedure};
use reqwest::Method;
use reviewer_domain::{
    validate_signing_key_fingerprint, validate_signing_passphrase, AdministerSigningKeyRequest,
    DeviceSigningStatus, EnrolSigningKeyRequest, PendingReviewSignature, ReplaceSigningKeyRequest,
    ReviewSignatureChallenge, ReviewSignaturePreview, ReviewSignatureQuery, SignedRevisionRecord,
    SigningKeyAdministrationResult, SigningKeyReplacement, SigningKeyStatus, SigningKeySummary,
    SigningKeyTrustStatus, SubmitReviewSignatureRequest,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::accounts::{send_json, AccountClient};

mod vault;

#[cfg(test)]
mod tests;

pub(crate) use vault::sign_locally;
use vault::{
    execute, private_key_location, public_key, read_local_fingerprint, remove_vault_files,
    write_local_fingerprint, OpenVault, VaultPaths, KEY_BYTES,
};

const SIGNING_KEYS_PATH: &str = "/v1/signing-keys/current";
const REVIEW_SIGNATURE_PATH: &str = "/v1/review-signature";
const PENDING_SIGNATURES_PATH: &str = "/v1/pending-signatures";
const SIGNING_KEY_TRUST_PATH: &str = "/v1/signing-keys";
const VAULT_FILE_PREFIX: &str = "reviewer-signing-";
const VAULT_FILE_SUFFIX: &str = ".hold";
const SALT_FILE_SUFFIX: &str = ".salt";
const FINGERPRINT_FILE_SUFFIX: &str = ".fingerprint";

/// One exact challenge retained after preview and before local confirmation.
struct PendingSignature {
    query: ReviewSignatureQuery,
    challenge: ReviewSignatureChallenge,
    payload: Vec<u8>,
}

/// Native signing state managed by Tauri without exposing a generic vault plugin.
pub struct SigningClient {
    vault_directory: PathBuf,
    pending: Mutex<Option<PendingSignature>>,
    /// The acknowledgement batch previewed and not yet confirmed (#284).
    pub(crate) pending_acks: Mutex<Option<crate::ack_signing::PendingAckBatch>>,
}

impl SigningClient {
    /// Construct a native signing client rooted in the application's local data path.
    pub fn new(vault_directory: PathBuf) -> Self {
        Self {
            vault_directory,
            pending: Mutex::new(None),
            pending_acks: Mutex::new(None),
        }
    }

    /// Remove every unconfirmed payload, the ruling preview AND the ack batch, so
    /// whatever ends a session or changes the key (and a completed ruling
    /// signature) voids both flows' previews.
    pub fn clear_pending(&self) -> Result<(), String> {
        *self
            .pending
            .lock()
            .map_err(|_| "native signing preview store is unavailable".to_string())? = None;
        *self
            .pending_acks
            .lock()
            .map_err(|_| "native signing preview store is unavailable".to_string())? = None;
        Ok(())
    }

    /// Resolve one reviewer's encrypted snapshot without accepting a client path.
    fn paths(&self, reviewer_uuid: Uuid) -> VaultPaths {
        let stem = format!("{VAULT_FILE_PREFIX}{reviewer_uuid}");
        VaultPaths {
            snapshot: self
                .vault_directory
                .join(format!("{stem}{VAULT_FILE_SUFFIX}")),
            salt: self
                .vault_directory
                .join(format!("{stem}{SALT_FILE_SUFFIX}")),
            fingerprint: self
                .vault_directory
                .join(format!("{stem}{FINGERPRINT_FILE_SUFFIX}")),
        }
    }
}

/// Return service enrolments alongside local encrypted-vault availability.
#[tauri::command]
pub async fn signing_status(
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<DeviceSigningStatus, String> {
    let reviewer = accounts.reviewer()?;
    let paths = signing.paths(reviewer.reviewer_uuid);
    let status: SigningKeyStatus =
        send_json::<(), _>(&accounts, Method::GET, SIGNING_KEYS_PATH, None, true).await?;
    Ok(DeviceSigningStatus {
        local_vault_exists: paths.snapshot.exists(),
        local_key_fingerprint: read_local_fingerprint(&paths)?,
        keys: status.keys,
    })
}

/// Load unsigned current revisions through the authenticated native boundary.
#[tauri::command]
pub async fn load_pending_signatures(
    accounts: tauri::State<'_, AccountClient>,
) -> Result<Vec<PendingReviewSignature>, String> {
    send_json::<(), _>(&accounts, Method::GET, PENDING_SIGNATURES_PATH, None, true).await
}

/// Load the public registry trust projection through the administrator session.
#[tauri::command]
pub async fn load_signing_key_trust(
    accounts: tauri::State<'_, AccountClient>,
) -> Result<SigningKeyTrustStatus, String> {
    send_json::<(), _>(&accounts, Method::GET, SIGNING_KEY_TRUST_PATH, None, true).await
}

/// Append one narrow administrator-confirmed key status through the service.
#[tauri::command]
pub async fn administer_signing_key(
    key_fingerprint: String,
    input: AdministerSigningKeyRequest,
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<SigningKeyAdministrationResult, String> {
    validate_signing_key_fingerprint(&key_fingerprint).map_err(|error| error.0)?;
    let actor = accounts.reviewer()?;
    let path = format!("{SIGNING_KEY_TRUST_PATH}/{key_fingerprint}/status");
    let result: SigningKeyAdministrationResult =
        send_json(&accounts, Method::PUT, &path, Some(&input), true).await?;
    if result.key.reviewer_uuid == Some(actor.reviewer_uuid) {
        signing.clear_pending()?;
    }
    Ok(result)
}

/// Generate or reopen the local key and enrol only its public half with the service.
#[tauri::command]
pub async fn enrol_local_signing_key(
    passphrase: String,
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<SigningKeySummary, String> {
    let passphrase = Zeroizing::new(passphrase);
    validate_signing_passphrase(&passphrase).map_err(|error| error.0)?;
    let reviewer = accounts.reviewer()?;
    let paths = signing.paths(reviewer.reviewer_uuid);
    fs::create_dir_all(&signing.vault_directory)
        .map_err(|error| format!("cannot create the local signing-vault directory: {error}"))?;
    let existing = paths.snapshot.exists();
    let vault = OpenVault::open(&paths, &passphrase)?;
    let client = vault.client(!existing)?;
    if !existing {
        execute(
            &client,
            StrongholdProcedure::Slip10Generate(Slip10Generate {
                output: private_key_location(),
                size_bytes: Some(KEY_BYTES),
            }),
            "generate the local signing key",
        )?;
    }
    let public_key = public_key(&client)?;
    vault.save(&paths.snapshot)?;
    let fingerprint = encode_hex(&Sha256::digest(&public_key));
    write_local_fingerprint(&paths, &fingerprint)?;
    let input = EnrolSigningKeyRequest {
        public_key_hex: encode_hex(&public_key),
    };
    send_json(
        &accounts,
        Method::POST,
        SIGNING_KEYS_PATH,
        Some(&input),
        true,
    )
    .await
}

/// Retire the current public enrolment, then delete its fixed local vault files.
///
/// No passphrase is required because this is the recovery path for a lost passphrase.
/// The service authenticates ownership and records time-scoped rotation before native
/// deletion, while an idempotent retry can finish cleanup after a filesystem failure.
#[tauri::command]
pub async fn replace_local_signing_key(
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<SigningKeyReplacement, String> {
    let reviewer = accounts.reviewer()?;
    let paths = signing.paths(reviewer.reviewer_uuid);
    let key_fingerprint = read_local_fingerprint(&paths)?
        .ok_or_else(|| "this reviewer has no local signing key to replace".to_string())?;
    let input = ReplaceSigningKeyRequest { key_fingerprint };
    let replacement = send_json(
        &accounts,
        Method::DELETE,
        SIGNING_KEYS_PATH,
        Some(&input),
        true,
    )
    .await?;
    remove_vault_files(&paths)?;
    signing.clear_pending()?;
    Ok(replacement)
}

/// Fetch, validate, and retain one exact canonical payload for human confirmation.
#[tauri::command]
pub async fn prepare_review_signature(
    query: ReviewSignatureQuery,
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<ReviewSignaturePreview, String> {
    let query = query.validate().map_err(|error| error.0)?;
    let response = accounts
        .http
        .get(accounts.endpoint(REVIEW_SIGNATURE_PATH)?)
        .bearer_auth(accounts.token()?)
        .query(&query)
        .send()
        .await
        .map_err(|error| format!("cannot reach the review service: {error}"))?;
    let challenge: ReviewSignatureChallenge = crate::accounts::response_json(response).await?;
    validate_challenge_binding(&query, &challenge)?;
    let payload = challenge.canonical_payload().map_err(|error| error.0)?;
    let digest = encode_hex(&Sha256::digest(&payload));
    if digest != challenge.payload_digest {
        return Err("review service returned a signing payload with the wrong digest".into());
    }
    let preview = confirmation_preview(&query, &challenge, digest);
    *signing
        .pending
        .lock()
        .map_err(|_| "native signing preview store is unavailable".to_string())? =
        Some(PendingSignature {
            query,
            challenge,
            payload,
        });
    Ok(preview)
}

/// Preserve every validated named value for human confirmation without exposing bytes.
fn confirmation_preview(
    query: &ReviewSignatureQuery,
    challenge: &ReviewSignatureChallenge,
    payload_digest: String,
) -> ReviewSignaturePreview {
    ReviewSignaturePreview {
        revision_id: query.revision_id,
        payload_context: challenge.payload_context.clone(),
        payload_digest,
        key_fingerprint: query.key_fingerprint.clone(),
        signed_at: challenge.signed_at.clone(),
        field_count: challenge.fields.len(),
        fields: challenge.fields.clone(),
    }
}

/// Unlock the local vault, sign the confirmed bytes, and submit for verification.
#[tauri::command]
pub async fn complete_review_signature(
    query: ReviewSignatureQuery,
    payload_digest: String,
    passphrase: String,
    accounts: tauri::State<'_, AccountClient>,
    signing: tauri::State<'_, SigningClient>,
) -> Result<SignedRevisionRecord, String> {
    let passphrase = Zeroizing::new(passphrase);
    validate_signing_passphrase(&passphrase).map_err(|error| error.0)?;
    let reviewer = accounts.reviewer()?;
    let (challenge, payload) = {
        let pending = signing
            .pending
            .lock()
            .map_err(|_| "native signing preview store is unavailable".to_string())?;
        let pending = pending
            .as_ref()
            .filter(|pending| {
                pending.query == query && pending.challenge.payload_digest == payload_digest
            })
            .ok_or_else(|| "prepare this exact signature again before confirming it".to_string())?;
        (clone_challenge(&pending.challenge), pending.payload.clone())
    };
    let signature = sign_locally(
        &signing,
        reviewer.reviewer_uuid,
        &passphrase,
        &query.key_fingerprint,
        &[payload],
    )?
    .remove(0);
    let input = SubmitReviewSignatureRequest {
        query,
        signed_at: challenge.signed_at,
        payload_digest,
        signature_hex: encode_hex(&signature),
    };
    let kind = input.query.kind;
    let body: serde_json::Value = send_json(
        &accounts,
        Method::POST,
        REVIEW_SIGNATURE_PATH,
        Some(&input),
        true,
    )
    .await?;
    signing.clear_pending()?;
    signed_record(kind, body)
}

/// Decode the service's reply as the record of the signed kind. Decoding by kind keeps
/// serde's field-level error, which an untagged enum would hide; the signature was
/// already accepted by then, so the message says so instead of implying a failure.
fn signed_record(
    kind: reviewer_domain::ReviewKind,
    body: serde_json::Value,
) -> Result<SignedRevisionRecord, String> {
    let record = match kind {
        reviewer_domain::ReviewKind::LabEffect => {
            serde_json::from_value(body).map(SignedRevisionRecord::LabEffect)
        }
        reviewer_domain::ReviewKind::ClassLabEffect => {
            serde_json::from_value(body).map(SignedRevisionRecord::ClassLabEffect)
        }
        reviewer_domain::ReviewKind::InteractionRule
        | reviewer_domain::ReviewKind::ConditionContradiction => {
            serde_json::from_value(body).map(SignedRevisionRecord::Decision)
        }
    };
    record.map_err(|error| {
        format!(
            "the signature may already be recorded, but its reply could not be read \
             ({error}); reload the record before signing again"
        )
    })
}

/// Recreate a challenge without adding Clone to the public contract unnecessarily.
fn clone_challenge(challenge: &ReviewSignatureChallenge) -> ReviewSignatureChallenge {
    ReviewSignatureChallenge {
        target_kind: challenge.target_kind.clone(),
        target_id: challenge.target_id,
        payload_context: challenge.payload_context.clone(),
        fields: challenge.fields.clone(),
        payload_digest: challenge.payload_digest.clone(),
        signed_at: challenge.signed_at.clone(),
    }
}

/// Bind the server challenge back to the target, revision, key, and instant requested.
fn validate_challenge_binding(
    query: &ReviewSignatureQuery,
    challenge: &ReviewSignatureChallenge,
) -> Result<(), String> {
    let expected_kind = match query.kind {
        reviewer_domain::ReviewKind::InteractionRule => "curated_interaction",
        reviewer_domain::ReviewKind::ConditionContradiction => "curated_condition",
        reviewer_domain::ReviewKind::LabEffect | reviewer_domain::ReviewKind::ClassLabEffect => {
            "curated_lab_effect"
        }
    };
    if challenge.target_kind != expected_kind || challenge.target_id != query.revision_id {
        return Err("review service returned a signing challenge for another revision".into());
    }
    let fingerprint = challenge
        .fields
        .iter()
        .find(|field| field.name == "signer_key_fingerprint")
        .and_then(|field| field.value.as_deref());
    let signed_at = challenge
        .fields
        .iter()
        .find(|field| field.name == "signed_at")
        .and_then(|field| field.value.as_deref());
    if fingerprint != Some(query.key_fingerprint.as_str())
        || signed_at != Some(challenge.signed_at.as_str())
    {
        return Err("review service returned an unbound signing challenge".into());
    }
    Ok(())
}

/// Encode bytes as canonical lowercase hexadecimal without exposing private bytes.
pub(crate) fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}
