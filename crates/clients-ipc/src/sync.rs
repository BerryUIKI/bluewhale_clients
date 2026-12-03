//! Sync commands and presentation DTOs.
//!
//! Nothing here carries tokens, keys, or ciphertext: the interface receives the
//! visible state, conflict metadata, and device descriptors only.

use clients_runtime::SyncError;
use clients_runtime::sync::service::{
    ConflictResolution, ConflictSummary, DeviceSummary, SyncOutcomeSummary, SyncStatus,
};
use core_domain::SyncEntityType;
use serde::{Deserialize, Serialize};

use crate::{CommandError, ErrorCode};

/// The sync state of this device and the open ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusDto {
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
    /// The last successful sync as an RFC 3339 instant.
    pub last_sync_at: Option<String>,
    /// The message key of the last failure, when one is pending.
    pub last_error: Option<String>,
}

/// One ledger the account holds on the sync server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemoteLedgerDto {
    /// The ledger identity.
    pub ledger_id: String,
    /// The latest key version the server knows.
    pub latest_key_version: u32,
    /// The last operation sequence as a decimal string.
    pub latest_seq: String,
    /// Whether this device already has the ledger in its catalog.
    pub local: bool,
}

/// The request to restore a ledger from the server.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncRestoreRequestDto {
    /// The ledger identity to restore.
    pub ledger_id: String,
}

impl From<clients_runtime::RemoteLedger> for RemoteLedgerDto {
    fn from(ledger: clients_runtime::RemoteLedger) -> Self {
        Self {
            ledger_id: ledger.ledger_id,
            latest_key_version: ledger.latest_key_version,
            latest_seq: ledger.latest_seq.to_string(),
            local: ledger.local,
        }
    }
}

/// The request to store the server address.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncConfigureRequestDto {
    /// The sync server base URL.
    pub server_url: String,
}

/// The request to send a magic link.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncMagicLinkRequestDto {
    /// The account email address.
    pub email: String,
}

/// The request to complete sign-in.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncVerifyRequestDto {
    /// The pasted email link or token.
    pub link: String,
}

/// A sync run's result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncOutcomeDto {
    /// Operations accepted by the server.
    pub pushed: u32,
    /// Remote operations applied locally.
    pub pulled: u32,
    /// Remote operations already reflected locally.
    pub skipped: u32,
    /// Unresolved conflicts after the run.
    pub conflicts: u32,
    /// The ledger cursor after the run.
    pub cursor: String,
}

/// The synchronized entity kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SyncEntityTypeDto {
    /// An account.
    Account,
    /// An account group.
    AccountGroup,
    /// A leaf category.
    Category,
    /// A category group.
    CategoryGroup,
    /// A counterparty.
    Counterparty,
    /// An exchange-rate revision.
    ExchangeRate,
    /// The ledger profile.
    LedgerProfile,
    /// The ledger settings.
    LedgerSettings,
    /// A transaction note preset.
    NotePreset,
    /// A reconciliation flag.
    ReconciliationFlag,
    /// A tag.
    Tag,
    /// A transaction.
    Transaction,
}

/// Which side of a conflict to keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum SyncResolutionDto {
    /// Keep the local aggregate.
    Local,
    /// Keep the aggregate the server applied.
    Remote,
}

/// One conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncConflictDto {
    /// The conflict identity.
    pub id: String,
    /// The entity kind.
    pub entity_type: SyncEntityTypeDto,
    /// A readable label decoded from the losing local aggregate.
    pub entity_label: Option<String>,
    /// The local revision at detection.
    pub local_revision: String,
    /// The remote operation's base revision.
    pub remote_base_revision: String,
    /// When the conflict was detected, as an RFC 3339 instant.
    pub detected_at: Option<String>,
    /// Whether and how the conflict was resolved.
    pub resolution: Option<SyncResolutionDto>,
    /// When the conflict was resolved, as an RFC 3339 instant.
    pub resolved_at: Option<String>,
}

/// The request to resolve a conflict.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncResolveRequestDto {
    /// The conflict identity.
    pub conflict_id: String,
    /// The side to keep.
    pub resolution: SyncResolutionDto,
}

/// One registered device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncDeviceDto {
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

/// The request to revoke a device.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncRevokeRequestDto {
    /// The device identity.
    pub device_id: String,
}

fn timestamp_text(ms: i64) -> Option<String> {
    jiff::Timestamp::from_millisecond(ms)
        .ok()
        .map(|value| value.to_string())
}

impl From<SyncStatus> for SyncStatusDto {
    fn from(status: SyncStatus) -> Self {
        Self {
            configured: status.configured,
            signed_in: status.signed_in,
            email: status.email,
            server_url: status.server_url,
            device_name: status.device_name,
            ledger_enabled: status.ledger_enabled,
            pending: status.pending,
            conflicts: status.conflicts,
            last_sync_at: status.last_sync_at.and_then(timestamp_text),
            last_error: status.last_error,
        }
    }
}

impl From<SyncOutcomeSummary> for SyncOutcomeDto {
    fn from(outcome: SyncOutcomeSummary) -> Self {
        Self {
            pushed: outcome.pushed,
            pulled: outcome.pulled,
            skipped: outcome.skipped,
            conflicts: outcome.conflicts,
            cursor: outcome.cursor.to_string(),
        }
    }
}

impl From<SyncEntityType> for SyncEntityTypeDto {
    fn from(value: SyncEntityType) -> Self {
        match value {
            SyncEntityType::Account => Self::Account,
            SyncEntityType::AccountGroup => Self::AccountGroup,
            SyncEntityType::Category => Self::Category,
            SyncEntityType::CategoryGroup => Self::CategoryGroup,
            SyncEntityType::Counterparty => Self::Counterparty,
            SyncEntityType::ExchangeRate => Self::ExchangeRate,
            SyncEntityType::LedgerProfile => Self::LedgerProfile,
            SyncEntityType::LedgerSettings => Self::LedgerSettings,
            SyncEntityType::NotePreset => Self::NotePreset,
            SyncEntityType::ReconciliationFlag => Self::ReconciliationFlag,
            SyncEntityType::Tag => Self::Tag,
            SyncEntityType::Transaction => Self::Transaction,
        }
    }
}

impl From<ConflictResolution> for SyncResolutionDto {
    fn from(value: ConflictResolution) -> Self {
        match value {
            ConflictResolution::Local => Self::Local,
            ConflictResolution::Remote => Self::Remote,
        }
    }
}

impl From<SyncResolutionDto> for ConflictResolution {
    fn from(value: SyncResolutionDto) -> Self {
        match value {
            SyncResolutionDto::Local => Self::Local,
            SyncResolutionDto::Remote => Self::Remote,
        }
    }
}

impl From<ConflictSummary> for SyncConflictDto {
    fn from(conflict: ConflictSummary) -> Self {
        Self {
            id: conflict.id,
            entity_type: conflict.entity_type.into(),
            entity_label: conflict.entity_label,
            local_revision: conflict.local_revision.to_string(),
            remote_base_revision: conflict.remote_base_revision.to_string(),
            detected_at: timestamp_text(conflict.detected_at),
            resolution: conflict.resolution.map(Into::into),
            resolved_at: conflict.resolved_at.and_then(timestamp_text),
        }
    }
}

impl From<DeviceSummary> for SyncDeviceDto {
    fn from(device: DeviceSummary) -> Self {
        Self {
            id: device.id,
            name: device.name,
            platform: device.platform,
            revoked: device.revoked,
            registered_at: device.registered_at,
            revoked_at: device.revoked_at,
            is_current: device.is_current,
        }
    }
}

pub(crate) fn map_sync_error(error: SyncError) -> CommandError {
    let code = match error {
        SyncError::NoActiveLedger | SyncError::EnrollmentPending => ErrorCode::Unavailable,
        SyncError::NotConfigured
        | SyncError::NotSignedIn
        | SyncError::AuthExpired
        | SyncError::LedgerNotEnabled
        | SyncError::LedgerRegisteredElsewhere
        | SyncError::InvalidServerUrl
        | SyncError::InvalidEmail
        | SyncError::InvalidSignInLink
        | SyncError::KeyMaterialMissing
        | SyncError::KeyProtection => ErrorCode::InvalidRequest,
        SyncError::ConflictNotFound | SyncError::ConflictResolved => ErrorCode::Conflict,
        SyncError::Network
        | SyncError::ServerRejected
        | SyncError::RestoreFailed
        | SyncError::Internal => ErrorCode::Internal,
    };
    CommandError::new(code, error.message_key())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_stable_codes_and_keys() {
        assert_eq!(
            map_sync_error(SyncError::NoActiveLedger).code,
            ErrorCode::Unavailable
        );
        assert_eq!(
            map_sync_error(SyncError::NotSignedIn).message_key,
            "errors.sync_not_signed_in"
        );
        assert_eq!(map_sync_error(SyncError::Network).code, ErrorCode::Internal);
        assert_eq!(
            map_sync_error(SyncError::ConflictNotFound).code,
            ErrorCode::Conflict
        );
    }

    #[test]
    fn status_and_conflicts_map_to_the_wire_shape() {
        let status = SyncStatusDto::from(SyncStatus {
            configured: true,
            signed_in: true,
            email: Some("owner@example.invalid".to_string()),
            server_url: Some("https://sync.example.invalid".to_string()),
            device_name: Some("Studio".to_string()),
            ledger_enabled: true,
            pending: 2,
            conflicts: 1,
            last_sync_at: Some(1_795_000_000_000),
            last_error: None,
        });
        assert_eq!(status.pending, 2);
        assert!(status.last_sync_at.is_some());
        assert_eq!(status.email.as_deref(), Some("owner@example.invalid"));

        let conflict = SyncConflictDto::from(ConflictSummary {
            id: "c-1".to_string(),
            entity_type: SyncEntityType::Transaction,
            entity_label: None,
            local_revision: 3,
            remote_base_revision: 2,
            detected_at: 1_795_000_000_000,
            resolution: Some(ConflictResolution::Local),
            resolved_at: Some(1_795_000_000_100),
        });
        assert_eq!(conflict.entity_type, SyncEntityTypeDto::Transaction);
        assert_eq!(conflict.resolution, Some(SyncResolutionDto::Local));
    }
}
