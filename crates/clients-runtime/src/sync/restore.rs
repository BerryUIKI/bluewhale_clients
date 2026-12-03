//! Restoring a ledger that was created on another device.
//!
//! The server stores the operation log for a ledger but not its data. A device
//! that registered after the ledger reads the key envelopes wrapped for it,
//! unwraps the ledger data keys, creates an empty local ledger, and replays the
//! retained operations from the first sequence. Snapshots are a future
//! optimization; replay needs no object storage and is exact for the operation
//! log the server keeps.

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use core_crypto::{KeyVersion, WrappedLedgerKey};
use uuid::Uuid;
use zeroize::Zeroizing;

use super::config::{AccountConfig, LedgerSyncState, ServerConfig, SyncPaths};
use super::error::SyncError;
use super::identity::{LedgerKeyMaterial, load_device, save_ledger_key};
use super::runner;
use super::service::{require_account, require_server};
use super::transport::{EngineTransport, HttpTransport, SyncApi, TokenSession};
use crate::LedgerSummary;
use crate::ledger::LedgerService;

/// One ledger the account holds on the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteLedger {
    /// The ledger identity.
    pub ledger_id: String,
    /// The latest key version the server knows.
    pub latest_key_version: u32,
    /// The last operation sequence.
    pub latest_seq: u64,
    /// Whether this device already has the ledger in its catalog.
    pub local: bool,
}

/// Lists the account's server ledgers, marking the ones already on this device.
///
/// # Errors
///
/// Returns [`SyncError::NotConfigured`] or [`SyncError::NotSignedIn`] before
/// setup, and a network or server error otherwise.
pub fn remote_ledgers(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
) -> Result<Vec<RemoteLedger>, SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    let server = require_server(&paths)?;
    let account = require_account(&paths)?;
    let api = SyncApi::new(transport, &server.server_url);
    let session = TokenSession::load(&paths, ledgers.protector(), &account.device_id)?;
    let access = session.access(&api)?;
    let local: BTreeSet<String> = ledgers
        .list()
        .map_err(|_| SyncError::Internal)?
        .ledgers
        .into_iter()
        .map(|summary| summary.id)
        .collect();
    Ok(api
        .ledgers(&access)?
        .into_iter()
        .map(|summary| {
            let id = summary.ledger_id.to_string();
            RemoteLedger {
                local: local.contains(&id),
                ledger_id: id,
                latest_key_version: summary.latest_key_version,
                latest_seq: summary.latest_seq,
            }
        })
        .collect())
}

/// Restores a server ledger on this device and selects it.
///
/// # Errors
///
/// Returns [`SyncError::EnrollmentPending`] until another device authorizes
/// this one, [`SyncError::RestoreFailed`] when the local ledger cannot be
/// created or replayed, and a network or server error otherwise.
pub fn restore(
    ledgers: &mut LedgerService,
    transport: &dyn HttpTransport,
    ledger_id: &str,
) -> Result<LedgerSummary, SyncError> {
    let ledger_id = Uuid::parse_str(ledger_id).map_err(|_| SyncError::RestoreFailed)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let server: ServerConfig = require_server(&paths)?;
    let account: AccountConfig = require_account(&paths)?;
    let device_id = Uuid::parse_str(&account.device_id).map_err(|_| SyncError::Internal)?;
    let identity = load_device(&paths, ledgers.protector(), &account.device_id)?
        .ok_or(SyncError::NotSignedIn)?;
    let api = SyncApi::new(transport, &server.server_url);
    let session = TokenSession::load(&paths, ledgers.protector(), &account.device_id)?;
    let access = session.access(&api)?;

    let keys = api.ledger_keys(&access, ledger_id)?;
    let mut unwrapped: BTreeMap<u32, Zeroizing<[u8; 32]>> = BTreeMap::new();
    let mut current_key_version = 0;
    for envelope in &keys.envelopes {
        if envelope.device_id != device_id {
            continue;
        }
        let version =
            KeyVersion::new(envelope.key_version).map_err(|_| SyncError::RestoreFailed)?;
        let body = URL_SAFE_NO_PAD
            .decode(envelope.body.as_bytes())
            .map_err(|_| SyncError::RestoreFailed)?;
        let wrapped = WrappedLedgerKey::from_bytes(&body).map_err(|_| SyncError::RestoreFailed)?;
        let key = wrapped
            .unwrap(identity.agreement(), ledger_id, device_id, version)
            .map_err(|_| SyncError::RestoreFailed)?;
        current_key_version = current_key_version.max(version.get());
        unwrapped.insert(version.get(), Zeroizing::new(*key.expose_secret()));
    }
    if unwrapped.is_empty() {
        return Err(SyncError::EnrollmentPending);
    }

    let ledger_key = ledger_id.to_string();
    let database = ledgers
        .prepare_restore(&ledger_key)
        .map_err(|_| SyncError::RestoreFailed)?;
    for (version, key) in &unwrapped {
        let key = core_crypto::SymmetricKey::from_bytes(**key);
        if let Err(error) =
            save_ledger_key(&paths, ledgers.protector(), &ledger_key, *version, &key)
        {
            ledgers.discard_restore(&ledger_key);
            return Err(error);
        }
    }

    let material = LedgerKeyMaterial {
        ledger_id,
        device_id,
        signing_seed: Zeroizing::new(*identity.signing().to_seed()),
        verifying_key: identity.verifying_key(),
        ledger_keys: unwrapped,
        current_key_version,
    };
    let devices = api.devices(&access)?;
    let verifying = runner::verifying_keys(&devices)?;
    let enrolled = devices
        .iter()
        .filter(|device| device.status == core_sync::DeviceStatus::Active)
        .map(|device| device.device_id)
        .collect();
    // The ledger is registered on the server already and this device has its
    // envelope; nothing needs bootstrapping, and the pull rebuilds the data.
    let state = LedgerSyncState {
        registered: true,
        bootstrapped: true,
        current_key_version,
        last_sync_at: None,
        enrolled_devices: enrolled,
        last_error: None,
    };
    if let Err(error) = state.save(&paths.ledger_state(&ledger_key)) {
        ledgers.discard_restore(&ledger_key);
        return Err(error);
    }

    let engine_transport =
        EngineTransport::new(SyncApi::new(transport, &server.server_url), &session);
    let outcome = runner::run(&database, &material, verifying, &engine_transport);
    drop(database);
    if outcome.is_err() {
        ledgers.discard_restore(&ledger_key);
        return Err(SyncError::RestoreFailed);
    }

    let summary = match ledgers.finish_restore(&ledger_key) {
        Ok(summary) => summary,
        Err(_) => {
            ledgers.discard_restore(&ledger_key);
            return Err(SyncError::RestoreFailed);
        }
    };
    let mut state = LedgerSyncState::load(&paths.ledger_state(&ledger_key))?;
    state.last_sync_at = Some(jiff::Timestamp::now().as_millisecond());
    state.last_error = None;
    state.save(&paths.ledger_state(&ledger_key))?;
    Ok(summary)
}
