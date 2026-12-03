//! Device-local sync storage: account settings, tokens, and per-ledger state.
//!
//! Nothing in this module is stored in a ledger database or sent to the server
//! in plaintext. Secrets are protected by the platform key protector; the JSON
//! files hold routing metadata only.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::error::SyncError;

/// The sync directory layout under the application data directory.
#[derive(Debug, Clone)]
pub struct SyncPaths {
    root: PathBuf,
}

impl SyncPaths {
    /// Builds the layout for a data directory.
    #[must_use]
    pub fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join("sync"),
        }
    }

    /// Returns the sync root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the account file.
    #[must_use]
    pub fn account(&self) -> PathBuf {
        self.root.join("account.json")
    }

    /// Returns the device-level server configuration file.
    #[must_use]
    pub fn config(&self) -> PathBuf {
        self.root.join("config.json")
    }

    /// Returns the protected device identity file.
    #[must_use]
    pub fn device(&self) -> PathBuf {
        self.root.join("device.bin")
    }

    /// Returns the protected token file.
    #[must_use]
    pub fn tokens(&self) -> PathBuf {
        self.root.join("tokens.bin")
    }

    /// Returns the per-ledger directory.
    #[must_use]
    pub fn ledger_dir(&self, ledger_id: &str) -> PathBuf {
        self.root.join("ledgers").join(ledger_id)
    }

    /// Returns the per-ledger state file.
    #[must_use]
    pub fn ledger_state(&self, ledger_id: &str) -> PathBuf {
        self.ledger_dir(ledger_id).join("state.json")
    }

    /// Returns the protected ledger key file for a version.
    #[must_use]
    pub fn ledger_key(&self, ledger_id: &str, version: u32) -> PathBuf {
        self.ledger_dir(ledger_id).join(format!("v{version}.key"))
    }

    /// Lists the key versions stored for a ledger.
    #[must_use]
    pub fn ledger_key_versions(&self, ledger_id: &str) -> Vec<u32> {
        let Ok(entries) = fs::read_dir(self.ledger_dir(ledger_id)) else {
            return Vec::new();
        };
        let mut versions: Vec<u32> = entries
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.strip_prefix('v')
                    .and_then(|rest| rest.strip_suffix(".key"))
                    .and_then(|version| version.parse().ok())
            })
            .collect();
        versions.sort_unstable();
        versions
    }

    /// Lists the ledger identifiers with local sync state.
    #[must_use]
    pub fn ledger_ids(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.root.join("ledgers")) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().to_str().map(ToString::to_string))
            .collect();
        ids.sort();
        ids
    }
}

/// The device's sync account and server address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountConfig {
    /// The sync server base URL without a trailing slash.
    pub server_url: String,
    /// The signed-in account email.
    pub email: String,
    /// This device's identity.
    pub device_id: String,
    /// The user-visible device name.
    pub device_name: String,
}

impl AccountConfig {
    /// Loads the account, when one has been configured.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file exists but cannot be read
    /// or parsed.
    pub fn load(path: &Path) -> Result<Option<Self>, SyncError> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| SyncError::Internal),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(SyncError::Internal),
        }
    }

    /// Saves the account atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), SyncError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|_| SyncError::Internal)?;
        write_atomic(path, &bytes)
    }
}

/// The device-level sync server configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
    /// The sync server base URL without a trailing slash.
    pub server_url: String,
}

impl ServerConfig {
    /// Loads the configuration, when a server has been configured.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file exists but cannot be read
    /// or parsed.
    pub fn load(path: &Path) -> Result<Option<Self>, SyncError> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|_| SyncError::Internal),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(SyncError::Internal),
        }
    }

    /// Saves the configuration atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), SyncError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|_| SyncError::Internal)?;
        write_atomic(path, &bytes)
    }
}

/// The stored session tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    /// The short-lived access token.
    pub access: String,
    /// The single-use rotating refresh token.
    pub refresh: String,
    /// The access-token expiry as Unix milliseconds.
    pub expires_at: i64,
}

impl Tokens {
    /// Returns whether the access token is expired at `now_ms`, leaving a
    /// minute of slack.
    #[must_use]
    pub fn is_expired(&self, now_ms: i64) -> bool {
        self.expires_at - 60_000 <= now_ms
    }
}

/// The per-ledger sync state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LedgerSyncState {
    /// Whether the ledger is registered on the server from this device.
    pub registered: bool,
    /// Whether the existing local data has been queued.
    pub bootstrapped: bool,
    /// The key version used for new operations.
    pub current_key_version: u32,
    /// The last successful sync as Unix milliseconds.
    pub last_sync_at: Option<i64>,
    /// The account devices this device has already wrapped its key for.
    pub enrolled_devices: Vec<Uuid>,
    /// The message key of the last failure, when one is pending.
    pub last_error: Option<String>,
}

impl Default for LedgerSyncState {
    fn default() -> Self {
        Self {
            registered: false,
            bootstrapped: false,
            current_key_version: 1,
            last_sync_at: None,
            enrolled_devices: Vec::new(),
            last_error: None,
        }
    }
}

impl LedgerSyncState {
    /// Loads the state, falling back to defaults for an unknown ledger.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file exists but cannot be read
    /// or parsed.
    pub fn load(path: &Path) -> Result<Self, SyncError> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| SyncError::Internal),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err(SyncError::Internal),
        }
    }

    /// Saves the state atomically.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the file cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), SyncError> {
        let bytes = serde_json::to_vec_pretty(self).map_err(|_| SyncError::Internal)?;
        write_atomic(path, &bytes)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), SyncError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| SyncError::Internal)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes).map_err(|_| SyncError::Internal)?;
    fs::rename(&temporary, path).map_err(|_| SyncError::Internal)
}

fn token_context(device_id: &str) -> String {
    format!("sync-tokens:{device_id}")
}

/// Stores the session tokens, protected for this user and device.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when the platform refuses protection
/// and [`SyncError::Internal`] when the file cannot be written.
pub fn save_tokens(
    paths: &SyncPaths,
    protector: &dyn clients_platform::KeyProtector,
    device_id: &str,
    tokens: &Tokens,
) -> Result<(), SyncError> {
    let bytes = serde_json::to_vec(tokens).map_err(|_| SyncError::Internal)?;
    let protected = protector
        .protect_bytes(&token_context(device_id), &bytes)
        .map_err(|_| SyncError::KeyProtection)?;
    let path = paths.tokens();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| SyncError::Internal)?;
    }
    fs::write(&path, protected).map_err(|_| SyncError::Internal)
}

/// Loads the session tokens, when a session is stored.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when the stored bytes cannot be
/// unprotected and [`SyncError::Internal`] for an unreadable file.
pub fn load_tokens(
    paths: &SyncPaths,
    protector: &dyn clients_platform::KeyProtector,
    device_id: &str,
) -> Result<Option<Tokens>, SyncError> {
    let path = paths.tokens();
    let protected = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SyncError::Internal),
    };
    let bytes = protector
        .unprotect_bytes(&token_context(device_id), &protected)
        .map_err(|_| SyncError::KeyProtection)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| SyncError::KeyProtection)
}

/// Removes the stored session tokens.
///
/// # Errors
///
/// Returns [`SyncError::Internal`] when the file exists but cannot be removed.
pub fn delete_tokens(paths: &SyncPaths) -> Result<(), SyncError> {
    match fs::remove_file(paths.tokens()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(SyncError::Internal),
    }
}

/// Normalizes and validates a server address.
///
/// `https` is required except for loopback addresses, which support local
/// development and verification.
///
/// # Errors
///
/// Returns [`SyncError::InvalidServerUrl`] for a malformed or insecure URL.
pub fn normalize_server_url(input: &str) -> Result<String, SyncError> {
    let value = input.trim().trim_end_matches('/');
    if value.is_empty() {
        return Err(SyncError::InvalidServerUrl);
    }
    let (scheme, rest) = match value.split_once("://") {
        Some(parts) => parts,
        None => return Err(SyncError::InvalidServerUrl),
    };
    let host_port = rest.split('/').next().unwrap_or_default();
    if host_port.is_empty() || host_port.contains(' ') {
        return Err(SyncError::InvalidServerUrl);
    }
    let host = host_port
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or(host_port)
        .split(':')
        .next()
        .unwrap_or(host_port);
    let loopback = host == "127.0.0.1" || host == "localhost" || host == "::1";
    match scheme {
        "https" => Ok(value.to_string()),
        "http" if loopback => Ok(value.to_string()),
        _ => Err(SyncError::InvalidServerUrl),
    }
}

/// Validates an email address loosely; the server normalizes it.
///
/// # Errors
///
/// Returns [`SyncError::InvalidEmail`] when the address is obviously malformed.
pub fn validate_email(input: &str) -> Result<String, SyncError> {
    let value = input.trim();
    let valid = value.len() <= 254
        && !value.contains(char::is_whitespace)
        && value
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'));
    if valid {
        Ok(value.to_string())
    } else {
        Err(SyncError::InvalidEmail)
    }
}

/// Extracts the token from a pasted sign-in link or token.
///
/// The emailed link uses the `bluewhale://` scheme and carries the token in its
/// query string; a bare token is accepted as well.
///
/// # Errors
///
/// Returns [`SyncError::InvalidSignInLink`] when no token is present.
pub fn parse_sign_in_input(input: &str) -> Result<String, SyncError> {
    let value = input.trim();
    if value.is_empty() {
        return Err(SyncError::InvalidSignInLink);
    }
    let token = match value.split_once('?') {
        Some((_, query)) => query
            .split('&')
            .find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == "token"))
            .map(|(_, token)| token)
            .unwrap_or_default(),
        None if value.contains("://") => "",
        None => value,
    };
    if token.is_empty() || token.contains(char::is_whitespace) {
        return Err(SyncError::InvalidSignInLink);
    }
    Ok(token.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_urls_require_https_except_for_loopback() {
        assert_eq!(
            normalize_server_url("https://sync.example.invalid/").unwrap(),
            "https://sync.example.invalid"
        );
        assert_eq!(
            normalize_server_url("http://127.0.0.1:8080").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            normalize_server_url("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        for value in [
            "",
            "sync.example.invalid",
            "http://sync.example.invalid",
            "ftp://x",
        ] {
            assert_eq!(
                normalize_server_url(value),
                Err(SyncError::InvalidServerUrl),
                "{value}"
            );
        }
    }

    #[test]
    fn emails_are_checked_loosely() {
        assert_eq!(
            validate_email("owner@example.invalid").unwrap(),
            "owner@example.invalid"
        );
        for value in ["", "owner", "owner@localhost", "own er@example.invalid"] {
            assert_eq!(
                validate_email(value),
                Err(SyncError::InvalidEmail),
                "{value}"
            );
        }
    }

    #[test]
    fn sign_in_input_accepts_links_and_tokens() {
        assert_eq!(
            parse_sign_in_input("bluewhale://auth/verify?token=abc123").unwrap(),
            "abc123"
        );
        assert_eq!(
            parse_sign_in_input("https://app.example.invalid/auth?next=x&token=abc123").unwrap(),
            "abc123"
        );
        assert_eq!(parse_sign_in_input("  abc123  ").unwrap(), "abc123");
        for value in [
            "",
            "bluewhale://auth/verify",
            "bluewhale://auth/verify?token=",
        ] {
            assert_eq!(
                parse_sign_in_input(value),
                Err(SyncError::InvalidSignInLink),
                "{value}"
            );
        }
    }

    #[test]
    fn account_and_state_round_trip_atomically() {
        let directory = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(directory.path());
        let account = AccountConfig {
            server_url: "https://sync.example.invalid".to_string(),
            email: "owner@example.invalid".to_string(),
            device_id: "01930000-0000-7000-8000-000000000001".to_string(),
            device_name: "Studio".to_string(),
        };
        account.save(&paths.account()).unwrap();
        assert_eq!(
            AccountConfig::load(&paths.account()).unwrap(),
            Some(account)
        );

        let state = LedgerSyncState {
            registered: true,
            current_key_version: 2,
            last_sync_at: Some(1_795_000_000_000),
            ..LedgerSyncState::default()
        };
        state.save(&paths.ledger_state("ledger-1")).unwrap();
        assert_eq!(
            LedgerSyncState::load(&paths.ledger_state("ledger-1")).unwrap(),
            state
        );
        assert_eq!(paths.ledger_key_versions("ledger-1"), Vec::<u32>::new());
    }

    #[test]
    fn a_missing_state_file_returns_defaults() {
        let directory = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(directory.path());
        let state = LedgerSyncState::load(&paths.ledger_state("unknown")).unwrap();
        assert_eq!(state, LedgerSyncState::default());
        assert!(AccountConfig::load(&paths.account()).unwrap().is_none());
    }
}
