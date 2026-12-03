//! Sync failures with stable message keys.

use std::fmt;

/// A failure from a sync operation.
///
/// The variants are stable reasons; the IPC layer maps each to an error code
/// and a message key. None of them carry tokens, keys, or ciphertext.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncError {
    /// No ledger is open, so there is no ledger to sync.
    NoActiveLedger,
    /// The sync server address has not been configured.
    NotConfigured,
    /// No account is signed in on this device.
    NotSignedIn,
    /// The session expired and the refresh token was rejected.
    AuthExpired,
    /// Sync is not enabled for the open ledger.
    LedgerNotEnabled,
    /// The server already holds this ledger, but this device has no key for it.
    LedgerRegisteredElsewhere,
    /// The server address is not https (loopback is allowed for development).
    InvalidServerUrl,
    /// The email address is not valid.
    InvalidEmail,
    /// The pasted link or token cannot be used.
    InvalidSignInLink,
    /// The server could not be reached or answered with a retryable failure.
    Network,
    /// The server rejected the request.
    ServerRejected,
    /// The device or ledger key material is missing.
    KeyMaterialMissing,
    /// Another device has not authorized this device for the ledger yet.
    EnrollmentPending,
    /// The ledger could not be restored on this device.
    RestoreFailed,
    /// A stored secret could not be protected or unprotected.
    KeyProtection,
    /// The conflict does not exist.
    ConflictNotFound,
    /// The conflict was already resolved.
    ConflictResolved,
    /// An unexpected local failure occurred.
    Internal,
}

impl SyncError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::NoActiveLedger => "errors.sync_no_ledger",
            Self::NotConfigured => "errors.sync_not_configured",
            Self::NotSignedIn => "errors.sync_not_signed_in",
            Self::AuthExpired => "errors.sync_auth_expired",
            Self::LedgerNotEnabled => "errors.sync_not_enabled",
            Self::LedgerRegisteredElsewhere => "errors.sync_registered_elsewhere",
            Self::InvalidServerUrl => "errors.sync_server_url",
            Self::InvalidEmail => "errors.sync_email",
            Self::InvalidSignInLink => "errors.sync_sign_in_link",
            Self::Network => "errors.sync_network",
            Self::ServerRejected => "errors.sync_server",
            Self::KeyMaterialMissing => "errors.sync_key_missing",
            Self::EnrollmentPending => "errors.sync_enrollment_pending",
            Self::RestoreFailed => "errors.sync_restore_failed",
            Self::KeyProtection => "errors.sync_key_protection",
            Self::ConflictNotFound => "errors.sync_conflict_not_found",
            Self::ConflictResolved => "errors.sync_conflict_resolved",
            Self::Internal => "errors.sync_internal",
        }
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for SyncError {}

impl From<core_domain::RepositoryError> for SyncError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}
