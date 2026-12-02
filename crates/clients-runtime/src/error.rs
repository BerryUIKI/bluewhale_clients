//! Ledger catalog and store failures.

use std::fmt;

/// A failure from a ledger operation.
///
/// The variants are stable reasons; the IPC layer maps each to an error code
/// and a message key. Paths are included for support and recovery screens and
/// never contain financial data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// The ledger name is empty, too long, or otherwise invalid.
    InvalidName,
    /// The emoji is empty or invalid.
    InvalidEmoji,
    /// The reporting currency is unknown.
    InvalidCurrency,
    /// The time zone is not a known IANA identifier.
    InvalidTimeZone,
    /// The default content for a new ledger is invalid.
    InvalidDefaultContent,
    /// The ledger is not in the catalog.
    NotFound,
    /// The operation conflicts with the current state.
    Conflict,
    /// The catalog file cannot be read or parsed.
    CatalogUnreadable {
        /// The catalog path.
        path: String,
    },
    /// The catalog file cannot be written.
    CatalogWriteFailed,
    /// The ledger database file is missing.
    MissingDatabase {
        /// The database path.
        path: String,
    },
    /// The ledger key file is missing.
    MissingKey {
        /// The key path.
        path: String,
    },
    /// The key file cannot be unprotected on this device.
    KeyUnreadable,
    /// The database cannot be opened, for example after corruption.
    DatabaseUnreadable {
        /// The database path.
        path: String,
    },
    /// The ledger key could not be protected for storage.
    KeyProtectionFailed,
    /// The database opens but has no ledger settings.
    NotInitialized,
    /// The ledger could not be exported.
    ExportFailed,
    /// An unexpected local failure occurred.
    Internal,
}

impl LedgerError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::InvalidName => "errors.ledger_name",
            Self::InvalidEmoji => "errors.ledger_emoji",
            Self::InvalidCurrency => "errors.ledger_currency",
            Self::InvalidTimeZone => "errors.ledger_time_zone",
            Self::InvalidDefaultContent => "errors.ledger_defaults",
            Self::NotFound => "errors.ledger_not_found",
            Self::Conflict => "errors.ledger_conflict",
            Self::CatalogUnreadable { .. } | Self::CatalogWriteFailed => "errors.ledger_catalog",
            Self::MissingDatabase { .. } => "errors.ledger_missing_database",
            Self::MissingKey { .. } => "errors.ledger_missing_key",
            Self::KeyUnreadable => "errors.ledger_key_unreadable",
            Self::KeyProtectionFailed => "errors.ledger_key_store",
            Self::DatabaseUnreadable { .. } => "errors.ledger_database_unreadable",
            Self::NotInitialized => "errors.ledger_not_initialized",
            Self::ExportFailed => "errors.ledger_export",
            Self::Internal => "errors.ledger_internal",
        }
    }

    /// Returns the path attached to the failure, when there is one.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::CatalogUnreadable { path }
            | Self::MissingDatabase { path }
            | Self::MissingKey { path }
            | Self::DatabaseUnreadable { path } => Some(path),
            _ => None,
        }
    }
}

impl fmt::Display for LedgerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for LedgerError {}

impl From<core_domain::RepositoryError> for LedgerError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}

/// A failure from a master-data operation.
///
/// The variants are stable reasons; the IPC layer maps each to an error code
/// and a message key. None of them carry financial data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MasterDataError {
    /// No ledger is open, so there is no database to read or write.
    NoActiveLedger,
    /// A required display name is empty.
    InvalidName,
    /// A tag color is not a `#RRGGBB` value.
    InvalidColor,
    /// The account currency is unknown.
    InvalidCurrency,
    /// A supplied identifier or reference cannot be used.
    InvalidReference,
    /// The opening balance is not a valid amount for the currency.
    InvalidAmount,
    /// The record does not exist.
    NotFound,
    /// The target group is archived and cannot accept new members.
    ArchivedGroup,
    /// The category's kind does not match its group.
    KindMismatch,
    /// The ledger database has not been initialized.
    NotInitialized,
    /// An unexpected local failure occurred.
    Internal,
}

impl MasterDataError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::NoActiveLedger => "errors.master_data_no_ledger",
            Self::InvalidName => "errors.master_data_name",
            Self::InvalidColor => "errors.master_data_color",
            Self::InvalidCurrency => "errors.master_data_currency",
            Self::InvalidReference => "errors.master_data_reference",
            Self::InvalidAmount => "errors.master_data_amount",
            Self::NotFound => "errors.master_data_not_found",
            Self::ArchivedGroup => "errors.master_data_group_archived",
            Self::KindMismatch => "errors.master_data_kind_mismatch",
            Self::NotInitialized => "errors.master_data_not_initialized",
            Self::Internal => "errors.master_data_internal",
        }
    }
}

impl fmt::Display for MasterDataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for MasterDataError {}

impl From<core_domain::RepositoryError> for MasterDataError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}

/// A failure from a transaction operation.
///
/// The variants are stable reasons; the IPC layer maps each to an error code
/// and a message key. None of them carry financial data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionError {
    /// No ledger is open, so there is no database to read or write.
    NoActiveLedger,
    /// The ledger database has not been initialized.
    NotInitialized,
    /// A supplied identifier cannot be used.
    InvalidReference,
    /// The occurrence date and time cannot be interpreted in the ledger zone.
    InvalidDateTime,
    /// A day range is malformed or inverted.
    InvalidDateRange,
    /// The amount text is not a valid decimal for the currency.
    InvalidAmount,
    /// The amount is zero or negative.
    AmountNotPositive,
    /// The source account is missing or archived.
    AccountUnavailable,
    /// The destination account is missing or archived.
    DestinationUnavailable,
    /// The category is missing, archived, or of the wrong kind.
    CategoryUnavailable,
    /// An expense or income has no category.
    CategoryRequired,
    /// A tag is missing or archived.
    TagUnavailable,
    /// The counterparty is missing or archived.
    CounterpartyUnavailable,
    /// The transfer rules are violated.
    TransferRules,
    /// The kind does not allow one of the supplied fields.
    FieldNotAllowed,
    /// The transaction does not exist.
    NotFound,
    /// The transaction is soft-deleted and cannot be edited.
    Deleted,
    /// An opening balance cannot be edited through the transaction editor.
    OpeningBalanceReadOnly,
    /// A filter references a record that is no longer in the ledger.
    FilterReferenceUnavailable,
    /// An unexpected local failure occurred.
    Internal,
}

impl TransactionError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::NoActiveLedger => "errors.transaction_no_ledger",
            Self::NotInitialized => "errors.transaction_not_initialized",
            Self::InvalidReference => "errors.transaction_reference",
            Self::InvalidDateTime => "errors.transaction_date",
            Self::InvalidDateRange => "errors.transaction_date_range",
            Self::InvalidAmount => "errors.transaction_amount",
            Self::AmountNotPositive => "errors.transaction_amount_positive",
            Self::AccountUnavailable => "errors.transaction_account",
            Self::DestinationUnavailable => "errors.transaction_destination_account",
            Self::CategoryUnavailable => "errors.transaction_category",
            Self::CategoryRequired => "errors.transaction_category_required",
            Self::TagUnavailable => "errors.transaction_tag",
            Self::CounterpartyUnavailable => "errors.transaction_counterparty",
            Self::TransferRules => "errors.transaction_transfer",
            Self::FieldNotAllowed => "errors.transaction_field_not_allowed",
            Self::NotFound => "errors.transaction_not_found",
            Self::Deleted => "errors.transaction_deleted",
            Self::OpeningBalanceReadOnly => "errors.transaction_opening_balance",
            Self::FilterReferenceUnavailable => "errors.transaction_filter_reference",
            Self::Internal => "errors.transaction_internal",
        }
    }
}

impl fmt::Display for TransactionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for TransactionError {}

impl From<core_domain::RepositoryError> for TransactionError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}

/// A failure from a dashboard or report operation.
///
/// Missing exchange rates are not failures: the runtime returns an explicit
/// incomplete dashboard or report with the missing currency pair instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardError {
    /// No ledger is open, so there is no database to read.
    NoActiveLedger,
    /// The ledger database has not been initialized.
    NotInitialized,
    /// The month is not a valid `YYYY-MM` value.
    InvalidMonth,
    /// An unexpected local failure occurred.
    Internal,
}

impl DashboardError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::NoActiveLedger => "errors.dashboard_no_ledger",
            Self::NotInitialized => "errors.dashboard_not_initialized",
            Self::InvalidMonth => "errors.dashboard_month",
            Self::Internal => "errors.dashboard_internal",
        }
    }
}

impl fmt::Display for DashboardError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for DashboardError {}

impl From<core_domain::RepositoryError> for DashboardError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}

/// A failure from a ledger settings operation.
///
/// The variants are stable reasons; the IPC layer maps each to an error code
/// and a message key. None of them carry financial data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsError {
    /// No ledger is open, so there is no database to read or write.
    NoActiveLedger,
    /// The ledger database has not been initialized.
    NotInitialized,
    /// The ledger name is empty, too long, or otherwise invalid.
    InvalidName,
    /// The emoji is not exactly one emoji.
    InvalidEmoji,
    /// The currency is unknown, or the source of a rate equals the reporting
    /// currency.
    InvalidCurrency,
    /// The time zone is not a known IANA identifier.
    InvalidTimeZone,
    /// A time-zone change was not explicitly confirmed.
    TimeZoneChangeNotConfirmed,
    /// The exchange-rate quote is not a positive decimal.
    InvalidQuote,
    /// The effective date is not a valid `YYYY-MM-DD` value.
    InvalidEffectiveDate,
    /// An unexpected local failure occurred.
    Internal,
}

impl SettingsError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::NoActiveLedger => "errors.settings_no_ledger",
            Self::NotInitialized => "errors.settings_not_initialized",
            Self::InvalidName => "errors.settings_name",
            Self::InvalidEmoji => "errors.settings_emoji",
            Self::InvalidCurrency => "errors.settings_currency",
            Self::InvalidTimeZone => "errors.settings_time_zone",
            Self::TimeZoneChangeNotConfirmed => "errors.settings_time_zone_unconfirmed",
            Self::InvalidQuote => "errors.settings_quote",
            Self::InvalidEffectiveDate => "errors.settings_effective_date",
            Self::Internal => "errors.settings_internal",
        }
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message_key())
    }
}

impl std::error::Error for SettingsError {}

impl From<core_domain::RepositoryError> for SettingsError {
    fn from(_: core_domain::RepositoryError) -> Self {
        Self::Internal
    }
}
