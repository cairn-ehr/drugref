//! The reviewer's local Stronghold signing vault, moved verbatim out of `signing.rs`
//! to keep that module under the ~500-line cap (#295).
//!
//! This is the key-custody code: the Argon2id key derivation, the encrypted snapshot,
//! the salt and fingerprint files beside it, and `sign_locally`, the only function
//! that asks Stronghold to sign. It is a private child of `signing`, and its items are
//! `pub(super)`: outside `signing` the only way in is `sign_locally`, which `signing`
//! re-exports for acknowledgement signing. The private key never leaves Stronghold.

use std::{
    convert::TryFrom,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use argon2::{Algorithm, Argon2, Params, Version};
use iota_stronghold::{
    procedures::{Ed25519Sign, KeyType, PublicKey, StrongholdProcedure},
    Client, KeyProvider, Location, SnapshotPath, Stronghold,
};
use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use super::{encode_hex, SigningClient};

const STRONGHOLD_CLIENT: &[u8] = b"drugref-reviewer/v1";
const STRONGHOLD_VAULT: &[u8] = b"clinical-signing";
const STRONGHOLD_RECORD: &[u8] = b"ed25519";
pub(super) const KEY_BYTES: usize = 32;
const SALT_BYTES: usize = 32;
const ARGON2_MEMORY_KIB: u32 = 19 * 1024;
const ARGON2_ITERATIONS: u32 = 2;
const ARGON2_LANES: u32 = 1;

/// Stronghold snapshot and independent Argon2 salt paths for one reviewer.
pub(super) struct VaultPaths {
    pub(super) snapshot: PathBuf,
    pub(super) salt: PathBuf,
    pub(super) fingerprint: PathBuf,
}

/// Open encrypted Stronghold state plus the key provider required to commit it.
pub(super) struct OpenVault {
    stronghold: Stronghold,
    snapshot: SnapshotPath,
    key_provider: KeyProvider,
}

impl OpenVault {
    /// Open an existing snapshot or initialise empty in-memory Stronghold state.
    pub(super) fn open(paths: &VaultPaths, passphrase: &str) -> Result<Self, String> {
        // Stronghold's default snapshot work factor assumes its input is a weak,
        // password-derived key. This client supplies an independent Argon2id
        // 256-bit key, so a second exponential password KDF would add latency
        // without strengthening that already-derived snapshot key.
        iota_stronghold::engine::snapshot::try_set_encrypt_work_factor(0)
            .map_err(|error| format!("cannot configure signing-vault encryption: {error}"))?;
        let salt = load_or_create_salt(paths)?;
        let mut derived = Zeroizing::new([0_u8; KEY_BYTES]);
        let params = Params::new(
            ARGON2_MEMORY_KIB,
            ARGON2_ITERATIONS,
            ARGON2_LANES,
            Some(KEY_BYTES),
        )
        .map_err(|error| format!("cannot configure signing-vault KDF: {error}"))?;
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(passphrase.as_bytes(), &salt, &mut *derived)
            .map_err(|_| "cannot derive the signing-vault key".to_string())?;
        let key_provider = KeyProvider::try_from(Zeroizing::new(derived.to_vec()))
            .map_err(|error| format!("cannot initialise signing-vault key: {error}"))?;
        let stronghold = Stronghold::default();
        let snapshot = SnapshotPath::from_path(&paths.snapshot);
        if paths.snapshot.exists() {
            stronghold
                .load_snapshot(&key_provider, &snapshot)
                .map_err(|_| {
                    "cannot unlock the local signing vault; check its passphrase".to_string()
                })?;
        }
        Ok(Self {
            stronghold,
            snapshot,
            key_provider,
        })
    }

    /// Load the fixed native client, creating it only for a genuinely new snapshot.
    pub(super) fn client(&self, create: bool) -> Result<Client, String> {
        if create {
            self.stronghold
                .create_client(STRONGHOLD_CLIENT)
                .map_err(|error| format!("cannot create signing-vault client: {error}"))
        } else {
            self.stronghold
                .load_client(STRONGHOLD_CLIENT)
                .map_err(|_| "local signing vault is incomplete".to_string())
        }
    }

    /// Encrypt and atomically commit the current Stronghold snapshot.
    pub(super) fn save(&self, path: &Path) -> Result<(), String> {
        self.stronghold
            .commit_with_keyprovider(&self.snapshot, &self.key_provider)
            .map_err(|error| format!("cannot save the local signing vault: {error}"))?;
        restrict_file_permissions(path)
    }
}

/// Unlock the reviewer's vault once and sign each confirmed payload with its key,
/// refusing when the vault's key is not the confirmed enrolment. The private key
/// never leaves Stronghold; only signatures come back.
pub(crate) fn sign_locally(
    signing: &SigningClient,
    reviewer_uuid: Uuid,
    passphrase: &str,
    key_fingerprint: &str,
    payloads: &[Vec<u8>],
) -> Result<Vec<Vec<u8>>, String> {
    let paths = signing.paths(reviewer_uuid);
    if !paths.snapshot.exists() {
        return Err("this reviewer has no local signing vault on this device".into());
    }
    let vault = OpenVault::open(&paths, passphrase)?;
    let client = vault.client(false)?;
    let public_key = public_key(&client)?;
    if encode_hex(&Sha256::digest(&public_key)) != key_fingerprint {
        return Err("the local signing key does not match the confirmed enrolment".into());
    }
    payloads
        .iter()
        .map(|payload| {
            execute(
                &client,
                StrongholdProcedure::Ed25519Sign(Ed25519Sign {
                    private_key: private_key_location(),
                    msg: payload.clone(),
                }),
                "sign the confirmed review payload",
            )
        })
        .collect()
}

/// Derive the Ed25519 public key while the private bytes remain inside Stronghold.
pub(super) fn public_key(client: &Client) -> Result<Vec<u8>, String> {
    execute(
        client,
        StrongholdProcedure::PublicKey(PublicKey {
            ty: KeyType::Ed25519,
            private_key: private_key_location(),
        }),
        "derive the local signing public key",
    )
}

/// Execute one constrained Stronghold procedure and return only its public output.
pub(super) fn execute(
    client: &Client,
    procedure: StrongholdProcedure,
    action: &str,
) -> Result<Vec<u8>, String> {
    client
        .execute_procedure(procedure)
        .map(Into::into)
        .map_err(|error| format!("cannot {action}: {error}"))
}

/// Return the one fixed private-key location that no WebView input can alter.
pub(super) fn private_key_location() -> Location {
    Location::generic(STRONGHOLD_VAULT, STRONGHOLD_RECORD)
}

/// Read the existing KDF salt or create it once with restrictive local permissions.
fn load_or_create_salt(paths: &VaultPaths) -> Result<[u8; SALT_BYTES], String> {
    if paths.snapshot.exists() && !paths.salt.exists() {
        return Err(
            "the local signing vault salt is missing; refusing unrecoverable regeneration".into(),
        );
    }
    let mut salt = [0_u8; SALT_BYTES];
    if paths.salt.exists() {
        File::open(&paths.salt)
            .and_then(|mut file| file.read_exact(&mut salt))
            .map_err(|error| format!("cannot read the signing-vault salt: {error}"))?;
        return Ok(salt);
    }
    OsRng.fill_bytes(&mut salt);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&paths.salt)
        .and_then(|mut file| file.write_all(&salt))
        .map_err(|error| format!("cannot create the signing-vault salt: {error}"))?;
    Ok(salt)
}

/// Restrict a vault file to its owner on Unix; encryption remains cross-platform.
fn restrict_file_permissions(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("cannot restrict signing-vault permissions: {error}"))?;
    }
    Ok(())
}

/// Read the non-secret public fingerprint used to select the matching enrolment.
pub(super) fn read_local_fingerprint(paths: &VaultPaths) -> Result<Option<String>, String> {
    if !paths.fingerprint.exists() {
        return Ok(None);
    }
    let value = fs::read_to_string(&paths.fingerprint)
        .map_err(|error| format!("cannot read the local signing-key fingerprint: {error}"))?;
    let value = value.trim();
    if value.len() != KEY_BYTES * 2
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("the local signing-key fingerprint metadata is invalid".into());
    }
    Ok(Some(value.into()))
}

/// Persist only the public fingerprint beside the encrypted Stronghold snapshot.
pub(super) fn write_local_fingerprint(paths: &VaultPaths, fingerprint: &str) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&paths.fingerprint)
        .and_then(|mut file| file.write_all(fingerprint.as_bytes()))
        .map_err(|error| format!("cannot save the local signing-key fingerprint: {error}"))?;
    restrict_file_permissions(&paths.fingerprint)
}

/// Remove only the three fixed files belonging to the authenticated reviewer.
///
/// The public fingerprint is removed last so a retry can still identify an already
/// retired service enrolment if an earlier filesystem operation fails.
pub(super) fn remove_vault_files(paths: &VaultPaths) -> Result<(), String> {
    remove_file_if_present(&paths.snapshot, "encrypted signing vault")?;
    remove_file_if_present(&paths.salt, "signing-vault salt")?;
    remove_file_if_present(&paths.fingerprint, "local signing-key fingerprint")
}

/// Delete one fixed local file while treating an already-absent file as success.
fn remove_file_if_present(path: &Path, label: &str) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot remove the {label}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        execute, private_key_location, public_key, remove_vault_files, OpenVault, SigningClient,
        KEY_BYTES,
    };
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    use iota_stronghold::procedures::{Ed25519Sign, Slip10Generate, StrongholdProcedure};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };
    use uuid::Uuid;

    /// Persist an encrypted key, reject a wrong passphrase, and sign after reopening.
    #[test]
    fn stronghold_vault_survives_restart_without_exposing_private_bytes() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "drugref-reviewer-stronghold-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&directory).expect("test vault directory");
        let signing = SigningClient::new(directory.clone());
        let paths = signing.paths(Uuid::nil());
        let passphrase = "test signing passphrase";

        let vault = OpenVault::open(&paths, passphrase).expect("new vault");
        let client = vault.client(true).expect("new client");
        execute(
            &client,
            StrongholdProcedure::Slip10Generate(Slip10Generate {
                output: private_key_location(),
                size_bytes: Some(KEY_BYTES),
            }),
            "generate test key",
        )
        .expect("generated key");
        let expected_public_key = public_key(&client).expect("public key");
        vault.save(&paths.snapshot).expect("saved vault");

        assert!(OpenVault::open(&paths, "wrong signing passphrase").is_err());
        let reopened = OpenVault::open(&paths, passphrase).expect("reopened vault");
        let client = reopened.client(false).expect("loaded client");
        let payload = b"drugref signing persistence test".to_vec();
        let signature = execute(
            &client,
            StrongholdProcedure::Ed25519Sign(Ed25519Sign {
                private_key: private_key_location(),
                msg: payload.clone(),
            }),
            "sign test payload",
        )
        .expect("signature");
        let public_key: [u8; KEY_BYTES] =
            expected_public_key.try_into().expect("public key length");
        VerifyingKey::from_bytes(&public_key)
            .expect("valid public key")
            .verify(
                &payload,
                &Signature::from_slice(&signature).expect("valid signature length"),
            )
            .expect("signature verifies");
        fs::remove_dir_all(directory).expect("remove test vault directory");
    }

    /// Delete every fixed vault file without accepting a WebView-controlled path.
    #[test]
    fn replacement_removes_only_the_reviewers_fixed_vault_files() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "drugref-reviewer-replacement-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir(&directory).expect("test vault directory");
        let signing = SigningClient::new(directory.clone());
        let paths = signing.paths(Uuid::nil());
        fs::write(&paths.snapshot, b"snapshot").expect("snapshot");
        fs::write(&paths.salt, b"salt").expect("salt");
        fs::write(&paths.fingerprint, b"fingerprint").expect("fingerprint");
        let unrelated = directory.join("keep-me");
        fs::write(&unrelated, b"unrelated").expect("unrelated file");

        remove_vault_files(&paths).expect("vault cleanup");
        assert!(!paths.snapshot.exists());
        assert!(!paths.salt.exists());
        assert!(!paths.fingerprint.exists());
        assert!(unrelated.exists());

        remove_vault_files(&paths).expect("idempotent cleanup");
        fs::remove_dir_all(directory).expect("remove test vault directory");
    }
}
