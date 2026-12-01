//! Engine operations for the open ledger: record changes, seed the outbox,
//! sync, and resolve conflicts.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use core_crypto::DeviceVerifyingKey;
use core_domain::{
    LedgerExportRepository, SyncConflict, SyncConflictResolution, SyncEntity, SyncOperation,
    SyncOperationType, SyncRepository,
};
use core_sync::{Device, SyncEngine, SyncError as CoreSyncError, SyncOutcome, SyncTransport};
use uuid::Uuid;

use super::error::SyncError;
use crate::clock::{SystemClock, Uuidv7Source};
use crate::sync::identity::LedgerKeyMaterial;

/// Maps an entity to the operation type that describes its state.
#[must_use]
pub fn operation_for(entity: &SyncEntity) -> SyncOperationType {
    match entity {
        SyncEntity::LedgerSettings(_) => SyncOperationType::SettingsReplace,
        SyncEntity::LedgerProfile(_) => SyncOperationType::ProfileReplace,
        SyncEntity::ExchangeRate(_) => SyncOperationType::RateUpsert,
        SyncEntity::Transaction(transaction) if transaction.is_deleted() => {
            SyncOperationType::Delete
        }
        _ => SyncOperationType::Upsert,
    }
}

/// Returns a readable label for a conflict entry, when the entity has one.
#[must_use]
pub fn entity_label(entity: &SyncEntity) -> Option<String> {
    match entity {
        SyncEntity::Account(value) => Some(value.name().to_string()),
        SyncEntity::AccountGroup(value) => Some(value.name().to_string()),
        SyncEntity::Category(value) => Some(value.name().to_string()),
        SyncEntity::CategoryGroup(value) => Some(value.name().to_string()),
        SyncEntity::Counterparty(value) => Some(value.name().to_string()),
        SyncEntity::Tag(value) => Some(value.name().to_string()),
        SyncEntity::ReconciliationFlag(value) => Some(value.name().to_string()),
        SyncEntity::NotePreset(value) => Some(value.text().to_string()),
        SyncEntity::LedgerProfile(value) => Some(value.name().to_string()),
        SyncEntity::LedgerSettings(_)
        | SyncEntity::ExchangeRate(_)
        | SyncEntity::Transaction(_) => None,
    }
}

fn map(error: CoreSyncError) -> SyncError {
    match error {
        CoreSyncError::ConflictNotFound(_) => SyncError::ConflictNotFound,
        CoreSyncError::ConflictAlreadyResolved(_) => SyncError::ConflictResolved,
        CoreSyncError::UnknownKeyVersion(_) | CoreSyncError::UnknownDevice(_) => {
            SyncError::KeyMaterialMissing
        }
        _ => SyncError::Internal,
    }
}

fn engine<'a>(
    store: &'a dyn SyncRepository,
    material: &LedgerKeyMaterial,
    verifying_keys: BTreeMap<Uuid, DeviceVerifyingKey>,
) -> Result<SyncEngine<'a>, SyncError> {
    SyncEngine::new(
        store,
        material.sync_keys(verifying_keys),
        &SystemClock,
        &Uuidv7Source,
    )
    .map_err(map)
}

/// Records one local change in the outbox.
///
/// # Errors
///
/// Returns a [`SyncError`] when the operation is invalid for the entity or the
/// store fails.
pub fn record(
    store: &dyn SyncRepository,
    material: &LedgerKeyMaterial,
    entity: &SyncEntity,
    operation: SyncOperationType,
) -> Result<SyncOperation, SyncError> {
    engine(store, material, BTreeMap::new())?
        .record_local_change(entity, operation)
        .map_err(map)
}

/// Queues every entity that has no revision yet, in a stable order.
///
/// Re-running is safe: entities that were already recorded are skipped.
///
/// # Errors
///
/// Returns a [`SyncError`] when the snapshot cannot be read or an operation
/// cannot be recorded.
pub fn bootstrap(
    store: &(impl SyncRepository + LedgerExportRepository),
    material: &LedgerKeyMaterial,
) -> Result<usize, SyncError> {
    let snapshot = store.export_snapshot()?;
    let engine = engine(store, material, BTreeMap::new())?;
    let mut entities: Vec<SyncEntity> = Vec::new();
    entities.push(SyncEntity::LedgerSettings(snapshot.settings));
    entities.push(SyncEntity::LedgerProfile(snapshot.profile));
    entities.extend(
        snapshot
            .account_groups
            .into_iter()
            .map(SyncEntity::AccountGroup),
    );
    entities.extend(snapshot.accounts.into_iter().map(SyncEntity::Account));
    entities.extend(
        snapshot
            .category_groups
            .into_iter()
            .map(SyncEntity::CategoryGroup),
    );
    entities.extend(snapshot.categories.into_iter().map(SyncEntity::Category));
    entities.extend(snapshot.tags.into_iter().map(SyncEntity::Tag));
    entities.extend(
        snapshot
            .counterparties
            .into_iter()
            .map(SyncEntity::Counterparty),
    );
    entities.extend(
        snapshot
            .reconciliation_flags
            .into_iter()
            .map(SyncEntity::ReconciliationFlag),
    );
    entities.extend(
        snapshot
            .note_presets
            .into_iter()
            .map(SyncEntity::NotePreset),
    );
    entities.extend(
        snapshot
            .transactions
            .into_iter()
            .map(SyncEntity::Transaction),
    );
    entities.extend(
        snapshot
            .exchange_rates
            .into_iter()
            .map(SyncEntity::ExchangeRate),
    );

    let mut recorded = 0;
    for entity in &entities {
        if store.entity_revision(entity.entity_type(), entity.entity_id())? > 0 {
            continue;
        }
        engine
            .record_local_change(entity, operation_for(entity))
            .map_err(map)?;
        recorded += 1;
    }
    Ok(recorded)
}

/// Runs a full sync against the transport.
///
/// # Errors
///
/// Returns a [`SyncError`] for store, key, or transport failures.
pub fn run(
    store: &dyn SyncRepository,
    material: &LedgerKeyMaterial,
    verifying_keys: BTreeMap<Uuid, DeviceVerifyingKey>,
    transport: &dyn SyncTransport,
) -> Result<SyncOutcome, SyncError> {
    engine(store, material, verifying_keys)?
        .sync(transport)
        .map_err(map)
}

/// Lists the conflicts of the ledger.
///
/// # Errors
///
/// Returns a [`SyncError`] when the store fails.
pub fn conflicts(store: &dyn SyncRepository) -> Result<Vec<SyncConflict>, SyncError> {
    store.conflicts().map_err(Into::into)
}

/// Resolves one conflict.
///
/// # Errors
///
/// Returns [`SyncError::ConflictNotFound`],
/// [`SyncError::ConflictResolved`], or a store or key failure.
pub fn resolve(
    store: &dyn SyncRepository,
    material: &LedgerKeyMaterial,
    conflict_id: Uuid,
    resolution: SyncConflictResolution,
) -> Result<(), SyncError> {
    engine(store, material, BTreeMap::new())?
        .resolve_conflict(conflict_id, resolution)
        .map(|_| ())
        .map_err(map)
}

/// Returns the number of operations waiting to be pushed.
///
/// # Errors
///
/// Returns a [`SyncError`] when the store fails.
pub fn pending_count(store: &dyn SyncRepository) -> Result<u32, SyncError> {
    let pending = store
        .pending_operations(1_000)
        .map_err(|_| SyncError::Internal)?;
    Ok(u32::try_from(pending.len()).unwrap_or(u32::MAX))
}

/// Builds the verifying keys of every device, including revoked devices, so
/// historical operations can be verified.
///
/// # Errors
///
/// Returns [`SyncError::ServerRejected`] for a malformed public key.
pub fn verifying_keys(devices: &[Device]) -> Result<BTreeMap<Uuid, DeviceVerifyingKey>, SyncError> {
    let mut keys = BTreeMap::new();
    for device in devices {
        let bytes = URL_SAFE_NO_PAD
            .decode(device.signing_public_key.as_bytes())
            .map_err(|_| SyncError::ServerRejected)?;
        let bytes: [u8; 32] = bytes.try_into().map_err(|_| SyncError::ServerRejected)?;
        let key = DeviceVerifyingKey::from_bytes(&bytes).map_err(|_| SyncError::ServerRejected)?;
        keys.insert(device.device_id, key);
    }
    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_application::{
        DefaultLedgerContent, InitializeLedgerRequest, InitializeLedgerUseCase,
    };
    use core_crypto::KeyVersion;
    use core_domain::{CurrencyScalePolicy, LedgerProfileRepository, LedgerSettingsRepository};
    use core_persistence::SqliteLedger;
    use zeroize::Zeroizing;

    fn material(ledger_id: Uuid) -> LedgerKeyMaterial {
        let identity = crate::sync::identity::DeviceIdentity::generate().unwrap();
        LedgerKeyMaterial {
            ledger_id,
            device_id: Uuid::now_v7(),
            signing_seed: Zeroizing::new(*identity.signing().to_seed()),
            verifying_key: identity.verifying_key(),
            ledger_keys: BTreeMap::from([(1, Zeroizing::new([0x42; 32]))]),
            current_key_version: KeyVersion::INITIAL.get(),
        }
    }

    fn store() -> SqliteLedger {
        let ledger = SqliteLedger::open_in_memory(&"99".repeat(32)).unwrap();
        InitializeLedgerUseCase::new(
            &ledger,
            CurrencyScalePolicy::v1(),
            &SystemClock,
            &Uuidv7Source,
        )
        .execute(&InitializeLedgerRequest {
            ledger_name: "Household".to_string(),
            ledger_emoji: "🐳".to_string(),
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Asia/Shanghai".to_string(),
            opening_balance_text: String::new(),
            default_content: DefaultLedgerContent {
                cash_account_name: "Cash".to_string(),
                expense_category_names: vec!["Food".to_string()],
                income_category_names: vec!["Salary".to_string()],
            },
        })
        .unwrap()
        .did_initialize
        .then_some(())
        .expect("initialized");
        ledger
    }

    #[test]
    fn bootstrap_queues_each_entity_once() {
        let store = store();
        let settings_id = store.settings().unwrap().unwrap().id().as_uuid();
        let material = material(settings_id);

        let first = bootstrap(&store, &material).unwrap();
        assert!(
            first >= 5,
            "expected settings, profile, account and categories"
        );

        let second = bootstrap(&store, &material).unwrap();
        assert_eq!(second, 0);

        let pending = pending_count(&store).unwrap();
        assert_eq!(u32::try_from(first).unwrap(), pending);
    }

    #[test]
    fn recording_a_change_after_its_revision_is_queued_still_adds_an_operation() {
        let store = store();
        let settings_id = store.settings().unwrap().unwrap().id().as_uuid();
        let material = material(settings_id);
        bootstrap(&store, &material).unwrap();
        let before = pending_count(&store).unwrap();

        let profile = store.profile().unwrap().unwrap();
        let entity = SyncEntity::LedgerProfile(profile);
        record(
            &store,
            &material,
            &entity,
            SyncOperationType::ProfileReplace,
        )
        .unwrap();

        assert_eq!(pending_count(&store).unwrap(), before + 1);
    }

    #[test]
    fn operation_types_follow_the_entity_state() {
        let settings = store().settings().unwrap().unwrap();
        assert_eq!(
            operation_for(&SyncEntity::LedgerSettings(settings)),
            SyncOperationType::SettingsReplace
        );
    }
}
