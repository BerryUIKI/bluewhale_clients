//! Queueing local changes for a sync-enabled ledger.

use std::path::PathBuf;

use core_domain::{SyncEntity, SyncOperationType, SyncRepository};

use crate::sync::config::LedgerSyncState;
use crate::sync::identity::LedgerKeyMaterial;
use crate::sync::runner;

/// Records local changes for one sync-enabled ledger.
///
/// A recording failure never fails the local change: the entity is already
/// saved and the message key is recorded for the sync screen, where the repair
/// action queues entities that still have no revision.
pub struct ChangeQueue {
    material: LedgerKeyMaterial,
    state_path: PathBuf,
}

impl ChangeQueue {
    /// Creates a queue for a ledger.
    #[must_use]
    pub fn new(material: LedgerKeyMaterial, state_path: PathBuf) -> Self {
        Self {
            material,
            state_path,
        }
    }

    /// Returns the key material.
    #[must_use]
    pub fn material(&self) -> &LedgerKeyMaterial {
        &self.material
    }

    /// Records a change, recording the failure for the sync screen instead of
    /// failing the caller.
    pub fn record(
        &self,
        store: &dyn SyncRepository,
        entity: &SyncEntity,
        operation: SyncOperationType,
    ) {
        if let Err(error) = runner::record(store, &self.material, entity, operation) {
            self.mark_error(error.message_key());
        }
    }

    fn mark_error(&self, message_key: &str) {
        let Ok(mut state) = LedgerSyncState::load(&self.state_path) else {
            return;
        };
        state.last_error = Some(message_key.to_string());
        let _ = state.save(&self.state_path);
    }
}
