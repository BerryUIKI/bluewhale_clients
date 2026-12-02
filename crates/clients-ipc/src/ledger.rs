//! Ledger catalog commands and presentation DTOs.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use clients_runtime::{
    CreateLedgerRequest, DefaultContent, LedgerError, LedgerList, LedgerService, LedgerStatus,
    LedgerSummary, LedgerUnavailable,
};
use serde::Deserialize;

use crate::{CommandError, CommandErrorDetail, ErrorCode};

/// How the application lock treats the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LockPhase {
    /// The ledger is open and commands may use it.
    Unlocked,
    /// The application left the foreground: the ledger is closed but may be
    /// reopened without authentication until the deadline.
    Grace { deadline: Instant },
    /// The ledger is closed and needs an authentication prompt to reopen.
    Locked,
}

/// What happened when the application returned to the foreground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForegroundOutcome {
    /// No lock was involved and the ledger stayed open.
    Unlocked,
    /// The ledger was reopened within the grace period.
    Reopened,
    /// The grace period elapsed, or reopening failed; the lock screen shows.
    Locked,
}

/// The application state shared by the Tauri commands.
pub struct AppState {
    ledgers: Mutex<LedgerService>,
    phase: Mutex<LockPhase>,
}

impl AppState {
    /// Creates the state around an open ledger service.
    #[must_use]
    pub fn new(ledgers: LedgerService) -> Self {
        Self::with_lock(ledgers, false)
    }

    /// Creates the state, optionally starting locked.
    ///
    /// A locked start closes the ledger the service was opened with, so the
    /// caller cannot accidentally keep key material in memory.
    #[must_use]
    pub fn with_lock(mut ledgers: LedgerService, locked: bool) -> Self {
        if locked {
            // The lock starts engaged: the ledger stays closed, without key
            // material in memory, until the interface unlocks it.
            ledgers.close_active();
        }
        Self {
            ledgers: Mutex::new(ledgers),
            phase: Mutex::new(if locked {
                LockPhase::Locked
            } else {
                LockPhase::Unlocked
            }),
        }
    }

    /// Returns whether the application lock currently closes the ledger.
    ///
    /// A grace period counts as unlocked: the ledger is briefly closed while
    /// the application is in the background, but it reopens without a prompt.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        matches!(self.phase(), Some(LockPhase::Locked))
    }

    fn phase(&self) -> Option<LockPhase> {
        self.phase.lock().ok().map(|phase| *phase)
    }

    /// Locks the ledger service.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a previous command panicked while
    /// holding the lock.
    pub fn lock(&self) -> Result<std::sync::MutexGuard<'_, LedgerService>, CommandError> {
        self.ledgers
            .lock()
            .map_err(|_| CommandError::internal("errors.ledger_internal"))
    }

    /// Locks the ledger service for an operation that needs the open ledger.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::Forbidden`] while the application lock is engaged,
    /// and an internal error when the service lock is poisoned.
    pub fn require_unlocked(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, LedgerService>, CommandError> {
        if self.is_locked() {
            return Err(CommandError::new(ErrorCode::Forbidden, "errors.app_locked"));
        }
        self.lock()
    }

    /// Closes the open ledger and engages the application lock.
    ///
    /// # Errors
    ///
    /// Returns an internal error when the service lock is poisoned.
    pub fn lock_and_close(&self) -> Result<(), CommandError> {
        let mut service = self.lock()?;
        service.close_active();
        self.set_phase(LockPhase::Locked)?;
        Ok(())
    }

    /// Handles the application leaving the foreground.
    ///
    /// The ledger is closed either way; `grace` only defers the authentication
    /// prompt. Returns whether the application is locked now, so the caller
    /// can show the lock screen event without racing the next foreground.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a lock is poisoned.
    pub fn background(&self, grace: Duration, now: Instant) -> Result<bool, CommandError> {
        let mut service = self.lock()?;
        service.close_active();
        drop(service);
        let next = if grace.is_zero() {
            LockPhase::Locked
        } else {
            LockPhase::Grace {
                deadline: now.checked_add(grace).unwrap_or(now),
            }
        };
        let mut phase = self
            .phase
            .lock()
            .map_err(|_| CommandError::internal("errors.ledger_internal"))?;
        if matches!(*phase, LockPhase::Locked) {
            return Ok(true);
        }
        *phase = next;
        Ok(matches!(next, LockPhase::Locked))
    }

    /// Handles the application returning to the foreground.
    ///
    /// Within the grace period the ledger reopens without authentication; after
    /// it, the application stays locked. A failed reopen keeps the lock
    /// engaged so the failure cannot expose a closed ledger.
    ///
    /// # Errors
    ///
    /// Returns an internal error when a lock is poisoned.
    pub fn foreground(&self, now: Instant) -> Result<ForegroundOutcome, CommandError> {
        let phase = self
            .phase()
            .ok_or_else(|| CommandError::internal("errors.ledger_internal"))?;
        match phase {
            LockPhase::Unlocked => Ok(ForegroundOutcome::Unlocked),
            LockPhase::Locked => Ok(ForegroundOutcome::Locked),
            LockPhase::Grace { deadline } if now < deadline => {
                let mut service = self.lock()?;
                if service.reopen_active().is_ok() {
                    self.set_phase(LockPhase::Unlocked)?;
                    Ok(ForegroundOutcome::Reopened)
                } else {
                    self.set_phase(LockPhase::Locked)?;
                    Ok(ForegroundOutcome::Locked)
                }
            }
            LockPhase::Grace { .. } => {
                self.set_phase(LockPhase::Locked)?;
                Ok(ForegroundOutcome::Locked)
            }
        }
    }

    /// Reopens the selected ledger and releases the application lock.
    ///
    /// # Errors
    ///
    /// Returns the store error when the ledger cannot be reopened; the lock
    /// stays engaged so the failure cannot expose an open ledger.
    pub fn unlock_and_reopen(&self) -> Result<(), CommandError> {
        if !self.is_locked() {
            return Ok(());
        }
        let mut service = self.lock()?;
        service.reopen_active().map_err(map_ledger_error)?;
        self.set_phase(LockPhase::Unlocked)?;
        Ok(())
    }

    fn set_phase(&self, next: LockPhase) -> Result<(), CommandError> {
        let mut phase = self
            .phase
            .lock()
            .map_err(|_| CommandError::internal("errors.ledger_internal"))?;
        *phase = next;
        Ok(())
    }
}

/// The selector data.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerListDto {
    /// The selected ledger, if any.
    pub active_ledger_id: Option<String>,
    /// The ledgers in creation order.
    pub ledgers: Vec<LedgerSummaryDto>,
}

/// One ledger in the selector.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSummaryDto {
    /// The ledger identity.
    pub id: String,
    /// The user-facing name.
    pub name: String,
    /// The user-facing emoji.
    pub emoji: String,
    /// The creation instant as an RFC 3339 UTC timestamp.
    pub created_at: String,
    /// Whether this ledger is selected.
    pub is_active: bool,
    /// Whether the store is usable.
    pub status: LedgerStatusDto,
    /// Why the store is unusable; present only when the status is unavailable.
    pub unavailable_reason: Option<LedgerUnavailableDto>,
    /// The ledger directory, for support and recovery.
    pub data_path: String,
}

/// Whether a ledger store is usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LedgerStatusDto {
    /// The store is present and can be opened.
    Available,
    /// The store is present but cannot be used.
    Unavailable,
}

/// Why a ledger store cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LedgerUnavailableDto {
    /// The database file is missing.
    MissingDatabase,
    /// The key file is missing.
    MissingKey,
    /// The key cannot be unprotected.
    KeyUnreadable,
    /// The database cannot be opened.
    DatabaseUnreadable,
    /// The database has no ledger settings.
    NotInitialized,
    /// Another local failure.
    Unknown,
}

/// A request to create a ledger.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct CreateLedgerRequestDto {
    /// The user-facing name.
    pub name: String,
    /// The user-facing emoji.
    pub emoji: String,
    /// The reporting currency code.
    pub currency_code: String,
    /// The IANA time zone identifier.
    pub time_zone_identifier: String,
    /// The default content, localized by the interface.
    pub default_content: DefaultContentDto,
}

/// Default content created with a ledger.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DefaultContentDto {
    /// The default cash account name.
    pub cash_account_name: String,
    /// The default expense category names.
    pub expense_category_names: Vec<String>,
    /// The default income category names.
    pub income_category_names: Vec<String>,
}

/// The profile of the open ledger.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ActiveLedgerProfileDto {
    /// The ledger identity.
    pub id: String,
    /// The user-facing name.
    pub name: String,
    /// The user-facing emoji.
    pub emoji: String,
    /// The reporting currency code.
    pub currency_code: String,
    /// The IANA time zone identifier.
    pub time_zone_identifier: String,
}

/// The result of removing a ledger from this device.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovedLedgerDto {
    /// The removed ledger identity.
    pub id: String,
    /// The directory that still holds the database and key files.
    pub data_path: String,
}

impl From<LedgerList> for LedgerListDto {
    fn from(list: LedgerList) -> Self {
        Self {
            active_ledger_id: list.active_ledger_id,
            ledgers: list.ledgers.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<LedgerSummary> for LedgerSummaryDto {
    fn from(summary: LedgerSummary) -> Self {
        let (status, unavailable_reason) = match summary.status {
            LedgerStatus::Available => (LedgerStatusDto::Available, None),
            LedgerStatus::Unavailable(reason) => {
                (LedgerStatusDto::Unavailable, Some(reason.into()))
            }
        };
        Self {
            id: summary.id,
            name: summary.name,
            emoji: summary.emoji,
            created_at: jiff::Timestamp::from_millisecond(summary.created_at)
                .map(|instant| instant.to_string())
                .unwrap_or_default(),
            is_active: summary.is_active,
            status,
            unavailable_reason,
            data_path: summary.data_path,
        }
    }
}

impl From<LedgerUnavailable> for LedgerUnavailableDto {
    fn from(reason: LedgerUnavailable) -> Self {
        match reason {
            LedgerUnavailable::MissingDatabase => Self::MissingDatabase,
            LedgerUnavailable::MissingKey => Self::MissingKey,
            LedgerUnavailable::KeyUnreadable => Self::KeyUnreadable,
            LedgerUnavailable::DatabaseUnreadable => Self::DatabaseUnreadable,
            LedgerUnavailable::NotInitialized => Self::NotInitialized,
            LedgerUnavailable::Unknown => Self::Unknown,
        }
    }
}

impl From<clients_runtime::ActiveLedgerProfile> for ActiveLedgerProfileDto {
    fn from(profile: clients_runtime::ActiveLedgerProfile) -> Self {
        Self {
            id: profile.id,
            name: profile.name,
            emoji: profile.emoji,
            currency_code: profile.currency_code,
            time_zone_identifier: profile.time_zone_identifier,
        }
    }
}

impl From<CreateLedgerRequestDto> for CreateLedgerRequest {
    fn from(request: CreateLedgerRequestDto) -> Self {
        Self {
            name: request.name,
            emoji: request.emoji,
            currency_code: request.currency_code,
            time_zone_identifier: request.time_zone_identifier,
            default_content: DefaultContent {
                cash_account_name: request.default_content.cash_account_name,
                expense_category_names: request.default_content.expense_category_names,
                income_category_names: request.default_content.income_category_names,
            },
        }
    }
}

pub(crate) fn map_ledger_error(error: LedgerError) -> CommandError {
    let code = match &error {
        LedgerError::InvalidName
        | LedgerError::InvalidEmoji
        | LedgerError::InvalidCurrency
        | LedgerError::InvalidTimeZone
        | LedgerError::InvalidDefaultContent => ErrorCode::InvalidRequest,
        LedgerError::NotFound => ErrorCode::NotFound,
        LedgerError::Conflict => ErrorCode::Conflict,
        LedgerError::MissingDatabase { .. }
        | LedgerError::MissingKey { .. }
        | LedgerError::KeyUnreadable
        | LedgerError::DatabaseUnreadable { .. }
        | LedgerError::NotInitialized => ErrorCode::Unavailable,
        LedgerError::CatalogUnreadable { .. }
        | LedgerError::CatalogWriteFailed
        | LedgerError::KeyProtectionFailed
        | LedgerError::ExportFailed
        | LedgerError::Internal => ErrorCode::Internal,
    };
    let mut mapped = CommandError::new(code, error.message_key());
    if let Some(path) = error.path() {
        mapped = mapped.with_details(vec![CommandErrorDetail {
            field: "path".to_string(),
            message_key: "errors.path".to_string(),
            value: Some(path.to_string()),
        }]);
    }
    mapped
}

#[cfg(test)]
mod tests {
    use super::*;
    use clients_platform::{KeyProtectionError, KeyProtector};

    struct FakeProtector;

    impl KeyProtector for FakeProtector {
        fn protect(&self, _context: &str, key: &[u8; 32]) -> Result<Vec<u8>, KeyProtectionError> {
            Ok(key.to_vec())
        }

        fn unprotect(
            &self,
            _context: &str,
            protected: &[u8],
        ) -> Result<[u8; 32], KeyProtectionError> {
            protected.try_into().map_err(|_| KeyProtectionError::Failed)
        }

        fn protect_bytes(
            &self,
            _context: &str,
            bytes: &[u8],
        ) -> Result<Vec<u8>, KeyProtectionError> {
            Ok(bytes.to_vec())
        }

        fn unprotect_bytes(
            &self,
            _context: &str,
            protected: &[u8],
        ) -> Result<Vec<u8>, KeyProtectionError> {
            Ok(protected.to_vec())
        }
    }

    fn service() -> (tempfile::TempDir, LedgerService) {
        let directory = tempfile::tempdir().unwrap();
        let mut service =
            LedgerService::new(directory.path().to_path_buf(), Box::new(FakeProtector)).unwrap();
        service
            .create(CreateLedgerRequest {
                name: "Household".to_string(),
                emoji: "🐳".to_string(),
                currency_code: "USD".to_string(),
                time_zone_identifier: "Asia/Shanghai".to_string(),
                default_content: DefaultContent {
                    cash_account_name: "Cash".to_string(),
                    expense_category_names: vec!["Food".to_string()],
                    income_category_names: vec!["Salary".to_string()],
                },
            })
            .unwrap();
        (directory, service)
    }

    fn ledger_is_open(state: &AppState) -> bool {
        state.lock().unwrap().active_database().is_some()
    }

    #[test]
    fn a_grace_period_reopens_without_authentication() {
        let (_directory, service) = service();
        let state = AppState::new(service);
        let left = Instant::now();

        assert!(!state.background(Duration::from_secs(30), left).unwrap());
        assert!(!ledger_is_open(&state));
        assert!(!state.is_locked());

        let outcome = state.foreground(left + Duration::from_secs(5)).unwrap();
        assert_eq!(outcome, ForegroundOutcome::Reopened);
        assert!(ledger_is_open(&state));
        assert!(!state.is_locked());
    }

    #[test]
    fn an_expired_grace_period_locks_the_application() {
        let (_directory, service) = service();
        let state = AppState::new(service);
        let left = Instant::now();

        state.background(Duration::from_secs(30), left).unwrap();
        let outcome = state.foreground(left + Duration::from_secs(31)).unwrap();
        assert_eq!(outcome, ForegroundOutcome::Locked);
        assert!(state.is_locked());
        assert!(!ledger_is_open(&state));

        state.unlock_and_reopen().unwrap();
        assert!(!state.is_locked());
        assert!(ledger_is_open(&state));
    }

    #[test]
    fn no_grace_locks_as_soon_as_the_application_leaves() {
        let (_directory, service) = service();
        let state = AppState::new(service);
        let left = Instant::now();

        assert!(state.background(Duration::ZERO, left).unwrap());
        assert!(state.is_locked());
        assert!(!ledger_is_open(&state));

        let outcome = state.foreground(left + Duration::from_secs(1)).unwrap();
        assert_eq!(outcome, ForegroundOutcome::Locked);
        assert!(state.is_locked());
    }

    #[test]
    fn a_locked_start_stays_locked_until_authentication() {
        let (_directory, service) = service();
        let state = AppState::with_lock(service, true);
        assert!(state.is_locked());
        assert!(!ledger_is_open(&state));

        let outcome = state.foreground(Instant::now()).unwrap();
        assert_eq!(outcome, ForegroundOutcome::Locked);

        state.unlock_and_reopen().unwrap();
        assert!(!state.is_locked());
        assert!(ledger_is_open(&state));
    }

    #[test]
    fn leaving_while_locked_keeps_the_lock() {
        let (_directory, service) = service();
        let state = AppState::with_lock(service, true);

        assert!(
            state
                .background(Duration::from_secs(30), Instant::now())
                .unwrap()
        );
        assert!(state.is_locked());
        let outcome = state.foreground(Instant::now()).unwrap();
        assert_eq!(outcome, ForegroundOutcome::Locked);
    }
}
