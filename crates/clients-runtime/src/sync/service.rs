//! Sync operations for the open ledger: status, sign-in, enabling, runs,
//! conflicts, and devices.

use std::path::Path;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use core_application::decode_entity;
use core_crypto::{DeviceAgreementPublicKey, KeyVersion, SymmetricKey, WrappedLedgerKey};
use core_domain::{SyncConflict, SyncConflictResolution, SyncEntityType};
use core_sync::{
    Device, DeviceStatus, KeyEnvelope, LedgerKeyUpdateRequest, LedgerRegistrationRequest,
};
use uuid::Uuid;

use super::error::SyncError;
use crate::ledger::LedgerService;
use crate::sync::auth;
use crate::sync::config::{self, AccountConfig, LedgerSyncState, ServerConfig, SyncPaths};
use crate::sync::identity::{LedgerKeyMaterial, load_material, save_ledger_key};
use crate::sync::queue::ChangeQueue;
use crate::sync::runner;
use crate::sync::transport::{EngineTransport, HttpTransport, SyncApi, TokenSession};

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Which side of a conflict to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    /// Keep the losing local aggregate and queue it as a new edit.
    Local,
    /// Keep the aggregate the server applied.
    Remote,
}

impl From<ConflictResolution> for SyncConflictResolution {
    fn from(value: ConflictResolution) -> Self {
        match value {
            ConflictResolution::Local => Self::Local,
            ConflictResolution::Remote => Self::Remote,
        }
    }
}

/// The sync state shown by the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncStatus {
    /// Whether a server address is configured.
    pub configured: bool,
    /// Whether an account session is stored.
    pub signed_in: bool,
    /// The signed-in email.
    pub email: Option<String>,
    /// The configured server address.
    pub server_url: Option<String>,
    /// The device name registered with the server.
    pub device_name: Option<String>,
    /// Whether sync is enabled for the open ledger.
    pub ledger_enabled: bool,
    /// Operations waiting to be pushed.
    pub pending: u32,
    /// Unresolved conflicts.
    pub conflicts: u32,
    /// The last successful sync as Unix milliseconds.
    pub last_sync_at: Option<i64>,
    /// The message key of the last failure, when one is pending.
    pub last_error: Option<String>,
}

/// A sync run's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncOutcomeSummary {
    /// Operations accepted by the server.
    pub pushed: u32,
    /// Remote operations applied locally.
    pub pulled: u32,
    /// Remote operations already reflected locally.
    pub skipped: u32,
    /// Unresolved conflicts after the run.
    pub conflicts: u32,
    /// The ledger cursor after the run.
    pub cursor: u64,
}

/// One conflict, with a readable label when the entity has a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictSummary {
    /// The conflict identity.
    pub id: String,
    /// The entity kind.
    pub entity_type: SyncEntityType,
    /// A readable label decoded from the losing local aggregate.
    pub entity_label: Option<String>,
    /// The local revision at detection.
    pub local_revision: u64,
    /// The remote operation's base revision.
    pub remote_base_revision: u64,
    /// When the conflict was detected, as Unix milliseconds.
    pub detected_at: i64,
    /// Whether and how the conflict was resolved.
    pub resolution: Option<ConflictResolution>,
    /// When the conflict was resolved, as Unix milliseconds.
    pub resolved_at: Option<i64>,
}

/// One registered device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSummary {
    /// The device identity.
    pub id: String,
    /// The user-visible name.
    pub name: String,
    /// The platform, `windows` or `android`.
    pub platform: String,
    /// Whether the device is revoked.
    pub revoked: bool,
    /// When the device was registered.
    pub registered_at: String,
    /// When the device was revoked.
    pub revoked_at: Option<String>,
    /// Whether this is the device in use.
    pub is_current: bool,
}

fn active_ledger(ledgers: &LedgerService) -> Result<(Uuid, String), SyncError> {
    let profile = ledgers.active_profile().ok_or(SyncError::NoActiveLedger)?;
    let ledger_id = Uuid::parse_str(&profile.id).map_err(|_| SyncError::Internal)?;
    Ok((ledger_id, profile.id))
}

pub(super) fn require_server(paths: &SyncPaths) -> Result<ServerConfig, SyncError> {
    ServerConfig::load(&paths.config())?.ok_or(SyncError::NotConfigured)
}

pub(super) fn require_account(paths: &SyncPaths) -> Result<AccountConfig, SyncError> {
    AccountConfig::load(&paths.account())?.ok_or(SyncError::NotSignedIn)
}

fn mark_error(paths: &SyncPaths, ledger_id: &str, error: &SyncError) {
    if let Ok(mut state) = LedgerSyncState::load(&paths.ledger_state(ledger_id)) {
        state.last_error = Some(error.message_key().to_string());
        let _ = state.save(&paths.ledger_state(ledger_id));
    }
}

/// Returns the sync state of this device and the open ledger. No network is
/// used.
#[must_use]
pub fn status(ledgers: &LedgerService) -> SyncStatus {
    let paths = SyncPaths::new(ledgers.data_dir());
    let server = ServerConfig::load(&paths.config()).ok().flatten();
    let account = AccountConfig::load(&paths.account()).ok().flatten();
    let signed_in = account.as_ref().is_some_and(|account| {
        config::load_tokens(&paths, ledgers.protector(), &account.device_id)
            .ok()
            .flatten()
            .is_some()
    });
    let mut status = SyncStatus {
        configured: server.is_some(),
        signed_in,
        email: account.as_ref().map(|account| account.email.clone()),
        server_url: server
            .as_ref()
            .map(|server| server.server_url.clone())
            .or_else(|| account.as_ref().map(|account| account.server_url.clone())),
        device_name: account.as_ref().map(|account| account.device_name.clone()),
        ledger_enabled: false,
        pending: 0,
        conflicts: 0,
        last_sync_at: None,
        last_error: None,
    };
    if let Some(profile) = ledgers.active_profile() {
        if let Ok(state) = LedgerSyncState::load(&paths.ledger_state(&profile.id)) {
            status.ledger_enabled = state.registered;
            status.last_sync_at = state.last_sync_at;
            status.last_error = state.last_error;
        }
        let _ = ledgers.with_active_database(SyncError::NoActiveLedger, |database| {
            status.pending = runner::pending_count(database)?;
            status.conflicts = u32::try_from(
                runner::conflicts(database)?
                    .iter()
                    .filter(|conflict| conflict.resolution.is_none())
                    .count(),
            )
            .unwrap_or(u32::MAX);
            Ok::<(), SyncError>(())
        });
    }
    status
}

/// Stores the server address for this device.
///
/// # Errors
///
/// Returns [`SyncError::InvalidServerUrl`] for an insecure address and
/// [`SyncError::Internal`] when the file cannot be written.
pub fn configure(ledgers: &LedgerService, server_url: &str) -> Result<(), SyncError> {
    let server_url = auth::normalize_url(server_url)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    ServerConfig { server_url }.save(&paths.config())
}

/// Requests a magic link for the configured server.
///
/// # Errors
///
/// Returns [`SyncError::NotConfigured`] without a server, a validation error for
/// the email, and a network error when the request fails.
pub fn request_magic_link(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
    email: &str,
) -> Result<(), SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    auth::request_magic_link(transport, &paths, email)
}

/// Completes sign-in with a pasted link or token.
///
/// # Errors
///
/// Returns a [`SyncError`] for an unusable link, a network failure, or a
/// rejected registration.
pub fn verify(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
    input: &str,
) -> Result<SyncStatus, SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    auth::complete_sign_in(transport, &paths, ledgers.protector(), input)?;
    Ok(status(ledgers))
}

/// Signs out and removes the stored session tokens.
///
/// # Errors
///
/// Returns a [`SyncError`] when the token file cannot be removed.
pub fn sign_out(ledgers: &LedgerService, transport: &dyn HttpTransport) -> Result<(), SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    auth::sign_out(transport, &paths, ledgers.protector())
}

fn envelopes_for(
    key: &SymmetricKey,
    version: u32,
    ledger_id: Uuid,
    devices: &[Device],
) -> Result<Vec<KeyEnvelope>, SyncError> {
    let key_version = KeyVersion::new(version).map_err(|_| SyncError::Internal)?;
    let mut envelopes = Vec::new();
    for device in devices
        .iter()
        .filter(|device| device.status == DeviceStatus::Active)
    {
        let bytes = URL_SAFE_NO_PAD
            .decode(device.agreement_public_key.as_bytes())
            .map_err(|_| SyncError::ServerRejected)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| SyncError::ServerRejected)?;
        let public = DeviceAgreementPublicKey::from_bytes(bytes);
        let wrapped =
            WrappedLedgerKey::wrap(key, &public, ledger_id, device.device_id, key_version)
                .map_err(|_| SyncError::Internal)?;
        envelopes.push(KeyEnvelope {
            device_id: device.device_id,
            key_version: version,
            body: URL_SAFE_NO_PAD.encode(wrapped.to_bytes()),
        });
    }
    Ok(envelopes)
}

/// The account devices that may hold a ledger key.
fn active_device_ids(devices: &[Device]) -> Vec<Uuid> {
    devices
        .iter()
        .filter(|device| device.status == DeviceStatus::Active)
        .map(|device| device.device_id)
        .collect()
}

/// Wraps the ledger key for every active account device when a device has
/// joined the account since the last upload.
///
/// A device that registered after the ledger has no envelope until this runs;
/// it reads its envelope and restores the ledger from the operation log.
fn ensure_enrollment(
    api: &SyncApi<'_>,
    access: &str,
    material: &LedgerKeyMaterial,
    devices: &[Device],
    state: &mut LedgerSyncState,
    state_path: &Path,
) -> Result<(), SyncError> {
    let active = active_device_ids(devices);
    if active
        .iter()
        .all(|device_id| state.enrolled_devices.contains(device_id))
    {
        return Ok(());
    }
    let key = material
        .current_key()
        .ok_or(SyncError::KeyMaterialMissing)?;
    let envelopes = envelopes_for(
        &key,
        material.current_key_version,
        material.ledger_id,
        devices,
    )?;
    api.update_ledger_keys(
        access,
        material.ledger_id,
        &LedgerKeyUpdateRequest {
            key_version: material.current_key_version,
            envelopes,
        },
    )?;
    state.enrolled_devices = active;
    state.save(state_path)?;
    Ok(())
}

/// Enables sync for the open ledger: registers it (or adds this device's
/// envelope), queues the existing data, and runs one sync.
///
/// # Errors
///
/// Returns [`SyncError::LedgerRegisteredElsewhere`] when the server holds the
/// ledger but this device has no key, and a network or store error otherwise.
pub fn enable_ledger(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
) -> Result<SyncStatus, SyncError> {
    let (ledger_id, ledger_key) = active_ledger(ledgers)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let result = enable_inner(ledgers, transport, ledger_id, &ledger_key, &paths);
    if let Err(error) = &result {
        mark_error(&paths, &ledger_key, error);
    }
    result.map(|()| status(ledgers))
}

fn enable_inner(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
    ledger_id: Uuid,
    ledger_key: &str,
    paths: &SyncPaths,
) -> Result<(), SyncError> {
    let server = require_server(paths)?;
    let account = require_account(paths)?;
    let session = TokenSession::load(paths, ledgers.protector(), &account.device_id)?;
    let api = SyncApi::new(transport, &server.server_url);
    let access = session.access(&api)?;
    let devices = api.devices(&access)?;
    let mut state = LedgerSyncState::load(&paths.ledger_state(ledger_key))?;

    let registered = api
        .ledgers(&access)?
        .iter()
        .any(|summary| summary.ledger_id == ledger_id);
    let material = load_material(paths, ledgers.protector(), ledger_id)?;
    if registered {
        let material = material.ok_or(SyncError::LedgerRegisteredElsewhere)?;
        let key = material
            .current_key()
            .ok_or(SyncError::KeyMaterialMissing)?;
        let version = material.current_key_version;
        let envelopes = envelopes_for(&key, version, ledger_id, &devices)?;
        api.update_ledger_keys(
            &access,
            ledger_id,
            &LedgerKeyUpdateRequest {
                key_version: version,
                envelopes,
            },
        )?;
    } else if let Some(material) = material {
        // A local key without a server registration can be registered.
        let key = material
            .current_key()
            .ok_or(SyncError::KeyMaterialMissing)?;
        let version = material.current_key_version;
        let envelopes = envelopes_for(&key, version, ledger_id, &devices)?;
        api.register_ledger(
            &access,
            &LedgerRegistrationRequest {
                ledger_id,
                key_envelopes: envelopes,
            },
        )?;
    } else {
        let key = SymmetricKey::generate().map_err(|_| SyncError::Internal)?;
        save_ledger_key(paths, ledgers.protector(), ledger_key, 1, &key)?;
        let envelopes = envelopes_for(&key, 1, ledger_id, &devices)?;
        api.register_ledger(
            &access,
            &LedgerRegistrationRequest {
                ledger_id,
                key_envelopes: envelopes,
            },
        )?;
        state.current_key_version = 1;
    }
    state.enrolled_devices = active_device_ids(&devices);
    state.registered = true;
    state.save(&paths.ledger_state(ledger_key))?;

    let material = load_material(paths, ledgers.protector(), ledger_id)?
        .ok_or(SyncError::KeyMaterialMissing)?;
    ledgers.with_active_database(SyncError::NoActiveLedger, |database| {
        runner::bootstrap(database, &material).map(|_| ())
    })?;
    let mut state = LedgerSyncState::load(&paths.ledger_state(ledger_key))?;
    state.current_key_version = material.current_key_version;
    state.bootstrapped = true;
    state.save(&paths.ledger_state(ledger_key))?;

    sync_ledger(ledgers, transport, ledger_id, paths, ledger_key).map(|_| ())
}

/// Pushes local changes, pulls remote ones, and acknowledges the cursor.
///
/// # Errors
///
/// Returns [`SyncError::LedgerNotEnabled`] before sync is enabled, a network
/// error when the server is unreachable, and a store or key error otherwise.
pub fn sync_now(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
) -> Result<SyncOutcomeSummary, SyncError> {
    let (ledger_id, ledger_key) = active_ledger(ledgers)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let result = sync_ledger(ledgers, transport, ledger_id, &paths, &ledger_key);
    if let Err(error) = &result {
        mark_error(&paths, &ledger_key, error);
    }
    result.map(|outcome| SyncOutcomeSummary {
        pushed: u32::try_from(outcome.push.pushed).unwrap_or(u32::MAX),
        pulled: u32::try_from(outcome.pull.applied).unwrap_or(u32::MAX),
        skipped: u32::try_from(outcome.pull.skipped).unwrap_or(u32::MAX),
        conflicts: u32::try_from(outcome.pull.conflicts).unwrap_or(u32::MAX),
        cursor: outcome.cursor,
    })
}

/// The result of one background sync pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BackgroundSyncSummary {
    /// Ledgers with sync enabled that were visited.
    pub attempted: u32,
    /// Ledgers that synchronized successfully.
    pub succeeded: u32,
    /// Ledgers that failed; the error is stored on each ledger.
    pub failed: u32,
    /// The message key of the first failure.
    pub first_error: Option<&'static str>,
}

/// Synchronizes every ledger this device has enabled for sync.
///
/// This is the entry point of the WorkManager worker: it runs without an open
/// ledger in the interface, reaching each ledger database through
/// [`LedgerService::with_ledger_database`]. When no server or account is
/// configured, or no ledger is enabled, it returns an empty summary rather
/// than an error, so a periodic run is a cheap no-op.
///
/// # Errors
///
/// Returns a [`SyncError`] when the stored configuration cannot be read. A
/// failure of one ledger is recorded on that ledger and reported in the
/// summary; the remaining ledgers are still attempted.
pub fn sync_enabled_ledgers(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
) -> Result<BackgroundSyncSummary, SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    if ServerConfig::load(&paths.config())?.is_none()
        || AccountConfig::load(&paths.account())?.is_none()
    {
        return Ok(BackgroundSyncSummary::default());
    }
    let list = ledgers.list().map_err(|_| SyncError::Internal)?;
    let mut summary = BackgroundSyncSummary::default();
    for ledger in list.ledgers {
        let state = LedgerSyncState::load(&paths.ledger_state(&ledger.id))?;
        if !state.registered {
            continue;
        }
        summary.attempted = summary.attempted.saturating_add(1);
        let ledger_id = match Uuid::parse_str(&ledger.id) {
            Ok(id) => id,
            Err(_) => {
                summary.failed = summary.failed.saturating_add(1);
                summary.first_error.get_or_insert("errors.sync_internal");
                continue;
            }
        };
        match sync_ledger(ledgers, transport, ledger_id, &paths, &ledger.id) {
            Ok(_) => summary.succeeded = summary.succeeded.saturating_add(1),
            Err(error) => {
                summary.failed = summary.failed.saturating_add(1);
                summary.first_error.get_or_insert(error.message_key());
                mark_error(&paths, &ledger.id, &error);
            }
        }
    }
    Ok(summary)
}

fn sync_ledger(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
    ledger_id: Uuid,
    paths: &SyncPaths,
    ledger_key: &str,
) -> Result<core_sync::SyncOutcome, SyncError> {
    let server = require_server(paths)?;
    let account = require_account(paths)?;
    let mut state = LedgerSyncState::load(&paths.ledger_state(ledger_key))?;
    if !state.registered {
        return Err(SyncError::LedgerNotEnabled);
    }
    let material =
        load_material(paths, ledgers.protector(), ledger_id)?.ok_or(SyncError::LedgerNotEnabled)?;
    let session = TokenSession::load(paths, ledgers.protector(), &account.device_id)?;
    let api = SyncApi::new(transport, &server.server_url);
    let access = session.access(&api)?;
    let devices = api.devices(&access)?;
    ensure_enrollment(
        &api,
        &access,
        &material,
        &devices,
        &mut state,
        &paths.ledger_state(ledger_key),
    )?;
    let verifying = runner::verifying_keys(&devices)?;
    let engine_transport =
        EngineTransport::new(SyncApi::new(transport, &server.server_url), &session);
    let outcome =
        ledgers.with_ledger_database(ledger_key, SyncError::NoActiveLedger, |database| {
            runner::run(database, &material, verifying, &engine_transport)
        })?;

    state.last_sync_at = Some(now_ms());
    state.last_error = None;
    state.save(&paths.ledger_state(ledger_key))?;
    Ok(outcome)
}

/// Lists the conflicts of the open ledger.
///
/// # Errors
///
/// Returns a [`SyncError`] when no ledger is open or the store fails.
pub fn conflicts(ledgers: &LedgerService) -> Result<Vec<ConflictSummary>, SyncError> {
    let conflicts = ledgers.with_active_database(SyncError::NoActiveLedger, |database| {
        runner::conflicts(database)
    })?;
    Ok(conflicts.into_iter().map(conflict_summary).collect())
}

fn conflict_summary(conflict: SyncConflict) -> ConflictSummary {
    let entity_label = decode_entity(conflict.entity_type, &conflict.local_payload)
        .ok()
        .and_then(|entity| runner::entity_label(&entity));
    ConflictSummary {
        id: conflict.id.to_string(),
        entity_type: conflict.entity_type,
        entity_label,
        local_revision: conflict.local_revision,
        remote_base_revision: conflict.remote_base_revision,
        detected_at: conflict.detected_at.as_millisecond(),
        resolution: match conflict.resolution {
            Some(SyncConflictResolution::Local) => Some(ConflictResolution::Local),
            Some(SyncConflictResolution::Remote) => Some(ConflictResolution::Remote),
            None => None,
        },
        resolved_at: conflict.resolved_at.map(|value| value.as_millisecond()),
    }
}

/// Resolves a conflict and queues the local side when it is kept.
///
/// # Errors
///
/// Returns [`SyncError::ConflictNotFound`], [`SyncError::ConflictResolved`], or
/// a store or key failure.
pub fn resolve_conflict(
    ledgers: &LedgerService,
    conflict_id: &str,
    resolution: ConflictResolution,
) -> Result<(), SyncError> {
    let (ledger_id, _) = active_ledger(ledgers)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let material = load_material(&paths, ledgers.protector(), ledger_id)?
        .ok_or(SyncError::LedgerNotEnabled)?;
    let id = Uuid::parse_str(conflict_id).map_err(|_| SyncError::ConflictNotFound)?;
    ledgers.with_active_database(SyncError::NoActiveLedger, |database| {
        runner::resolve(database, &material, id, resolution.into())
    })
}

/// Queues entities that were saved locally but never recorded.
///
/// # Errors
///
/// Returns [`SyncError::LedgerNotEnabled`] before sync is enabled and a store
/// error otherwise.
pub fn repair_queue(ledgers: &LedgerService) -> Result<u32, SyncError> {
    let (ledger_id, ledger_key) = active_ledger(ledgers)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let material = load_material(&paths, ledgers.protector(), ledger_id)?
        .ok_or(SyncError::LedgerNotEnabled)?;
    let recorded = ledgers.with_active_database(SyncError::NoActiveLedger, |database| {
        runner::bootstrap(database, &material)
    })?;
    let mut state = LedgerSyncState::load(&paths.ledger_state(&ledger_key))?;
    state.last_error = None;
    state.save(&paths.ledger_state(&ledger_key))?;
    Ok(u32::try_from(recorded).unwrap_or(u32::MAX))
}

/// Returns a change queue for a ledger, when sync is enabled for it.
///
/// # Errors
///
/// Returns a [`SyncError`] when the state cannot be read or a key cannot be
/// unprotected.
pub fn change_queue(
    ledgers: &LedgerService,
    ledger_key: &str,
) -> Result<Option<ChangeQueue>, SyncError> {
    let ledger_id = Uuid::parse_str(ledger_key).map_err(|_| SyncError::Internal)?;
    let paths = SyncPaths::new(ledgers.data_dir());
    let state = LedgerSyncState::load(&paths.ledger_state(ledger_key))?;
    if !state.registered {
        return Ok(None);
    }
    let Some(material) = load_material(&paths, ledgers.protector(), ledger_id)? else {
        return Ok(None);
    };
    Ok(Some(ChangeQueue::new(
        material,
        paths.ledger_state(ledger_key),
    )))
}

/// Returns a change queue for the open ledger.
///
/// A failure to load the queue is recorded for the sync screen and does not
/// fail the local change: the ledger keeps working offline.
#[must_use]
pub fn active_change_queue(ledgers: &LedgerService) -> Option<ChangeQueue> {
    let profile = ledgers.active_profile()?;
    match change_queue(ledgers, &profile.id) {
        Ok(queue) => queue,
        Err(error) => {
            mark_error(&SyncPaths::new(ledgers.data_dir()), &profile.id, &error);
            None
        }
    }
}

/// Lists the account's devices.
///
/// # Errors
///
/// Returns a [`SyncError`] when not signed in or the request fails.
pub fn devices(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
) -> Result<Vec<DeviceSummary>, SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    let server = require_server(&paths)?;
    let account = require_account(&paths)?;
    let session = TokenSession::load(&paths, ledgers.protector(), &account.device_id)?;
    let api = SyncApi::new(transport, &server.server_url);
    let access = session.access(&api)?;
    let devices = api.devices(&access)?;
    Ok(devices
        .into_iter()
        .map(|device| DeviceSummary {
            id: device.device_id.to_string(),
            name: device.name,
            platform: match device.platform {
                core_sync::Platform::Windows => "windows".to_string(),
                core_sync::Platform::Android => "android".to_string(),
            },
            revoked: device.status == DeviceStatus::Revoked,
            registered_at: device.registered_at,
            revoked_at: device.revoked_at,
            is_current: device.device_id.to_string() == account.device_id,
        })
        .collect())
}

/// Revokes a device.
///
/// Revoking this device signs it out. Revoking another device rotates the
/// ledger key for every ledger registered on this device and uploads the new
/// envelope set for the remaining active devices, so future operations are not
/// readable by the revoked device.
///
/// # Errors
///
/// Returns a [`SyncError`] when not signed in, the request fails, or a key
/// cannot be rotated.
pub fn revoke_device(
    ledgers: &LedgerService,
    transport: &dyn HttpTransport,
    device_id: &str,
) -> Result<(), SyncError> {
    let paths = SyncPaths::new(ledgers.data_dir());
    let server = require_server(&paths)?;
    let account = require_account(&paths)?;
    let session = TokenSession::load(&paths, ledgers.protector(), &account.device_id)?;
    let api = SyncApi::new(transport, &server.server_url);
    let access = session.access(&api)?;
    api.revoke_device(&access, device_id)?;

    if device_id == account.device_id {
        config::delete_tokens(&paths)?;
        return Ok(());
    }

    let devices = api.devices(&access)?;
    for ledger_key in paths.ledger_ids() {
        rotate_ledger(ledgers, &api, &access, &paths, &ledger_key, &devices)?;
    }
    Ok(())
}

fn rotate_ledger(
    ledgers: &LedgerService,
    api: &SyncApi<'_>,
    access: &str,
    paths: &SyncPaths,
    ledger_key: &str,
    devices: &[Device],
) -> Result<(), SyncError> {
    let mut state = LedgerSyncState::load(&paths.ledger_state(ledger_key))?;
    if !state.registered {
        return Ok(());
    }
    let ledger_id = Uuid::parse_str(ledger_key).map_err(|_| SyncError::Internal)?;
    let version = state
        .current_key_version
        .checked_add(1)
        .ok_or(SyncError::Internal)?;
    let key = SymmetricKey::generate().map_err(|_| SyncError::Internal)?;
    save_ledger_key(paths, ledgers.protector(), ledger_key, version, &key)?;
    let envelopes = envelopes_for(&key, version, ledger_id, devices)?;
    api.update_ledger_keys(
        access,
        ledger_id,
        &LedgerKeyUpdateRequest {
            key_version: version,
            envelopes,
        },
    )?;
    state.current_key_version = version;
    state.save(&paths.ledger_state(ledger_key))
}
