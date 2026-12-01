//! Settings commands and presentation DTOs.
//!
//! These cover the ledger profile, the reporting currency, the ledger time
//! zone, and manual exchange rates. Language and appearance stay device
//! preferences in the interface. Quotes cross the boundary as exact decimal
//! strings and effective dates as ledger-local `YYYY-MM-DD` values.

use clients_runtime::SettingsError;
use clients_runtime::settings::{
    ExchangeRateEntry, ExchangeRateOrigin, ProfileEntry, SettingsData, SettingsEntry,
};
use serde::{Deserialize, Serialize};

use crate::{CommandError, ErrorCode};

/// The ledger name and emoji.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerProfileDto {
    /// The ledger name.
    pub name: String,
    /// The ledger emoji.
    pub emoji: String,
}

/// The request to rename the ledger.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerProfileUpdateRequestDto {
    /// The new name.
    pub name: String,
    /// The new emoji.
    pub emoji: String,
}

/// Where an exchange-rate revision came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ExchangeRateSourceDto {
    /// Entered by the user.
    Manual,
    /// Imported from the European Central Bank reference table.
    EuropeanCentralBank,
}

/// One exchange-rate revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeRateDto {
    /// The source currency code.
    pub source_currency: String,
    /// The reporting currency code.
    pub reporting_currency: String,
    /// One source unit in the reporting currency, as an exact decimal string.
    pub quote_text: String,
    /// The ledger-local effective date, `YYYY-MM-DD`.
    pub effective_on: String,
    /// The revision source.
    pub source: ExchangeRateSourceDto,
    /// Whether a newer revision for the same day replaced this one.
    pub is_superseded: bool,
}

/// The profile, settings, and exchange rates of the open ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSettingsDto {
    /// The ledger name.
    pub ledger_name: String,
    /// The ledger emoji.
    pub ledger_emoji: String,
    /// The reporting currency code.
    pub reporting_currency: String,
    /// The IANA ledger time-zone identifier.
    pub time_zone_identifier: String,
    /// Currencies used by the ledger's accounts, sorted and deduplicated.
    pub account_currencies: Vec<String>,
    /// Every exchange-rate revision, newest effective date first.
    pub exchange_rates: Vec<ExchangeRateDto>,
}

/// The request to change the reporting currency or the ledger time zone.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSettingsUpdateRequestDto {
    /// The reporting currency code.
    pub currency_code: String,
    /// The IANA ledger time-zone identifier.
    pub time_zone_identifier: String,
    /// Confirms a changed time zone.
    #[serde(default)]
    pub confirm_time_zone_change: bool,
}

/// The reporting currency and ledger time zone after an update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSettingsEntryDto {
    /// The reporting currency code.
    pub reporting_currency: String,
    /// The IANA ledger time-zone identifier.
    pub time_zone_identifier: String,
}

/// The request to record a manual rate.
#[derive(Debug, Clone, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeRateSetRequestDto {
    /// The source currency code.
    pub source_currency: String,
    /// One source unit in the reporting currency, as a positive decimal string.
    pub quote_text: String,
    /// The ledger-local effective date, `YYYY-MM-DD`.
    pub effective_on: String,
}

impl From<ProfileEntry> for LedgerProfileDto {
    fn from(entry: ProfileEntry) -> Self {
        Self {
            name: entry.name,
            emoji: entry.emoji,
        }
    }
}

impl From<ExchangeRateEntry> for ExchangeRateDto {
    fn from(entry: ExchangeRateEntry) -> Self {
        Self {
            source_currency: entry.source_currency,
            reporting_currency: entry.reporting_currency,
            quote_text: entry.quote_text,
            effective_on: entry.effective_on,
            source: match entry.origin {
                ExchangeRateOrigin::Manual => ExchangeRateSourceDto::Manual,
                ExchangeRateOrigin::EuropeanCentralBank => {
                    ExchangeRateSourceDto::EuropeanCentralBank
                }
            },
            is_superseded: entry.is_superseded,
        }
    }
}

impl From<SettingsData> for LedgerSettingsDto {
    fn from(data: SettingsData) -> Self {
        Self {
            ledger_name: data.ledger_name,
            ledger_emoji: data.ledger_emoji,
            reporting_currency: data.reporting_currency,
            time_zone_identifier: data.time_zone_identifier,
            account_currencies: data.account_currencies,
            exchange_rates: data
                .exchange_rates
                .into_iter()
                .map(ExchangeRateDto::from)
                .collect(),
        }
    }
}

impl From<SettingsEntry> for LedgerSettingsEntryDto {
    fn from(entry: SettingsEntry) -> Self {
        Self {
            reporting_currency: entry.reporting_currency,
            time_zone_identifier: entry.time_zone_identifier,
        }
    }
}

pub(crate) fn map_settings_error(error: SettingsError) -> CommandError {
    let code = match error {
        SettingsError::NoActiveLedger | SettingsError::NotInitialized => ErrorCode::Unavailable,
        SettingsError::Internal => ErrorCode::Internal,
        SettingsError::InvalidName
        | SettingsError::InvalidEmoji
        | SettingsError::InvalidCurrency
        | SettingsError::InvalidTimeZone
        | SettingsError::TimeZoneChangeNotConfirmed
        | SettingsError::InvalidQuote
        | SettingsError::InvalidEffectiveDate => ErrorCode::InvalidRequest,
    };
    CommandError::new(code, error.message_key())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_map_to_stable_codes_and_keys() {
        let missing = map_settings_error(SettingsError::NoActiveLedger);
        assert_eq!(missing.code, ErrorCode::Unavailable);
        assert_eq!(missing.message_key, "errors.settings_no_ledger");

        let unconfirmed = map_settings_error(SettingsError::TimeZoneChangeNotConfirmed);
        assert_eq!(unconfirmed.code, ErrorCode::InvalidRequest);
        assert_eq!(
            unconfirmed.message_key,
            "errors.settings_time_zone_unconfirmed"
        );

        assert_eq!(
            map_settings_error(SettingsError::Internal).code,
            ErrorCode::Internal
        );
    }

    #[test]
    fn entries_map_to_the_wire_shape() {
        let rate = ExchangeRateDto::from(ExchangeRateEntry {
            source_currency: "USD".to_string(),
            reporting_currency: "CNY".to_string(),
            quote_text: "7.245".to_string(),
            effective_on: "2026-11-27".to_string(),
            origin: ExchangeRateOrigin::Manual,
            is_superseded: false,
        });
        assert_eq!(rate.source, ExchangeRateSourceDto::Manual);
        assert_eq!(rate.quote_text, "7.245");
        assert!(!rate.is_superseded);

        let imported = ExchangeRateDto::from(ExchangeRateEntry {
            source_currency: "EUR".to_string(),
            reporting_currency: "CNY".to_string(),
            quote_text: "7.8".to_string(),
            effective_on: "2026-11-26".to_string(),
            origin: ExchangeRateOrigin::EuropeanCentralBank,
            is_superseded: true,
        });
        assert_eq!(imported.source, ExchangeRateSourceDto::EuropeanCentralBank);
        assert!(imported.is_superseded);

        let settings = LedgerSettingsDto::from(SettingsData {
            ledger_name: "Household".to_string(),
            ledger_emoji: "🐳".to_string(),
            reporting_currency: "CNY".to_string(),
            time_zone_identifier: "Asia/Shanghai".to_string(),
            account_currencies: vec!["CNY".to_string(), "USD".to_string()],
            exchange_rates: Vec::new(),
        });
        assert_eq!(settings.ledger_name, "Household");
        assert_eq!(settings.account_currencies.len(), 2);
    }
}
