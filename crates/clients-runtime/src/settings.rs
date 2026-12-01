//! Ledger settings for the open ledger: the profile, the reporting currency,
//! the ledger time zone, and manual exchange rates.
//!
//! Language and appearance stay device preferences in the interface; everything
//! here belongs to the ledger and is stored in its database. Every mutation
//! composes the approved core use case, and a time-zone change carries the
//! user's explicit confirmation because it changes how instants are grouped
//! into ledger days and months.

use core_application::{
    ApplicationError, ListExchangeRatesUseCase, SetManualExchangeRateRequest,
    SetManualExchangeRateUseCase, UpdateLedgerProfileRequest, UpdateLedgerProfileUseCase,
    UpdateLedgerSettingsRequest, UpdateLedgerSettingsUseCase,
};
use core_domain::{
    AccountRepository, CurrencyScalePolicy, ExactRatio, ExchangeRate, ExchangeRateRepository,
    ExchangeRateSource, LedgerProfileRepository, LedgerProfileValidationError, LedgerSettings,
    LedgerSettingsRepository, SyncEntity, SyncOperationType,
};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::clock::{SystemClock, Uuidv7Source};
use crate::error::SettingsError;
use crate::sync::queue::ChangeQueue;

/// The repositories a settings operation needs.
pub trait SettingsStore:
    LedgerSettingsRepository
    + LedgerProfileRepository
    + ExchangeRateRepository
    + AccountRepository
    + core_domain::SyncRepository
{
}

impl<T> SettingsStore for T where
    T: LedgerSettingsRepository
        + LedgerProfileRepository
        + ExchangeRateRepository
        + AccountRepository
        + core_domain::SyncRepository
{
}

/// Where an exchange-rate revision came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeRateOrigin {
    /// Entered by the user.
    Manual,
    /// Imported from the European Central Bank reference table.
    EuropeanCentralBank,
}

/// One exchange-rate revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeRateEntry {
    /// The source currency code.
    pub source_currency: String,
    /// The reporting currency code.
    pub reporting_currency: String,
    /// The quote as an exact decimal string: one source unit in the reporting
    /// currency.
    pub quote_text: String,
    /// The ledger-local effective date, `YYYY-MM-DD`.
    pub effective_on: String,
    /// The revision source.
    pub origin: ExchangeRateOrigin,
    /// Whether a newer revision for the same day replaced this one.
    pub is_superseded: bool,
}

/// The settings of the open ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsData {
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
    pub exchange_rates: Vec<ExchangeRateEntry>,
}

/// The ledger profile after an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileEntry {
    /// The ledger name.
    pub name: String,
    /// The ledger emoji.
    pub emoji: String,
}

/// The request to rename the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateProfileInput {
    /// The new name.
    pub name: String,
    /// The new emoji.
    pub emoji: String,
}

/// The ledger currency and time zone after an update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsEntry {
    /// The reporting currency code.
    pub reporting_currency: String,
    /// The IANA ledger time-zone identifier.
    pub time_zone_identifier: String,
}

/// The request to change the reporting currency or the ledger time zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSettingsInput {
    /// The reporting currency code.
    pub currency_code: String,
    /// The IANA ledger time-zone identifier.
    pub time_zone_identifier: String,
    /// Confirms a changed time zone. Required when the identifier changes.
    pub confirm_time_zone_change: bool,
}

/// The request to record a manual rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetManualRateInput {
    /// The source currency code.
    pub source_currency: String,
    /// The quote as a positive decimal string.
    pub quote_text: String,
    /// The ledger-local effective date, `YYYY-MM-DD`.
    pub effective_on: String,
}

/// Loads the profile, settings, and exchange rates of the open ledger.
///
/// # Errors
///
/// Returns [`SettingsError::NotInitialized`] for a database without settings,
/// and [`SettingsError::Internal`] when a read fails.
pub fn load(store: &impl SettingsStore) -> Result<SettingsData, SettingsError> {
    let settings = store.settings()?.ok_or(SettingsError::NotInitialized)?;
    let profile = store.profile()?.ok_or(SettingsError::NotInitialized)?;
    let zone = zone_of(&settings)?;
    let rates = ListExchangeRatesUseCase::new(store)
        .execute(true)
        .map_err(|error| map_application_error(&error))?;
    // Archived accounts keep their history in the ledger, so their currencies
    // stay eligible for a rate.
    let mut account_currencies: Vec<String> = store
        .accounts(true)?
        .iter()
        .map(|account| account.currency().code().to_string())
        .collect();
    account_currencies.sort();
    account_currencies.dedup();
    Ok(SettingsData {
        ledger_name: profile.name().to_string(),
        ledger_emoji: profile.emoji().to_string(),
        reporting_currency: settings.currency().code().to_string(),
        time_zone_identifier: settings.calendar().identifier().to_string(),
        account_currencies,
        exchange_rates: rates.iter().map(|rate| rate_entry(rate, &zone)).collect(),
    })
}

/// Renames the ledger.
///
/// # Errors
///
/// Returns a validation error for an invalid name or emoji, and a store error
/// when the profile cannot be saved.
pub fn update_profile(
    store: &impl SettingsStore,
    input: UpdateProfileInput,
    queue: Option<&ChangeQueue>,
) -> Result<ProfileEntry, SettingsError> {
    let profile = UpdateLedgerProfileUseCase::new(store, &SystemClock)
        .execute(&UpdateLedgerProfileRequest {
            name: input.name,
            emoji: input.emoji,
        })
        .map_err(|error| map_application_error(&error))?;
    let entry = ProfileEntry {
        name: profile.name().to_string(),
        emoji: profile.emoji().to_string(),
    };
    if let Some(queue) = queue {
        queue.record(
            store,
            &SyncEntity::LedgerProfile(profile),
            SyncOperationType::ProfileReplace,
        );
    }
    Ok(entry)
}

/// Changes the reporting currency and, with explicit confirmation, the ledger
/// time zone.
///
/// # Errors
///
/// Returns [`SettingsError::TimeZoneChangeNotConfirmed`] for an unconfirmed
/// time-zone change, a validation error for an unsupported currency or zone,
/// and a store error when the settings cannot be saved.
pub fn update_settings(
    store: &impl SettingsStore,
    input: UpdateSettingsInput,
    queue: Option<&ChangeQueue>,
) -> Result<SettingsEntry, SettingsError> {
    let settings = UpdateLedgerSettingsUseCase::new(store, CurrencyScalePolicy::v1(), &SystemClock)
        .execute(&UpdateLedgerSettingsRequest {
            currency_code: input.currency_code,
            time_zone_identifier: input.time_zone_identifier,
            confirm_time_zone_change: input.confirm_time_zone_change,
        })
        .map_err(|error| map_application_error(&error))?;
    let entry = SettingsEntry {
        reporting_currency: settings.currency().code().to_string(),
        time_zone_identifier: settings.calendar().identifier().to_string(),
    };
    if let Some(queue) = queue {
        queue.record(
            store,
            &SyncEntity::LedgerSettings(settings),
            SyncOperationType::SettingsReplace,
        );
    }
    Ok(entry)
}

/// Records a manual rate from the source currency to the reporting currency.
///
/// A second manual rate for the same pair and ledger day supersedes the first
/// revision. The effective date is interpreted in the ledger time zone.
///
/// # Errors
///
/// Returns a validation error for an unknown or identical currency, a malformed
/// date or quote, and a store error when the rate cannot be saved.
pub fn set_manual_rate(
    store: &impl SettingsStore,
    input: SetManualRateInput,
    queue: Option<&ChangeQueue>,
) -> Result<ExchangeRateEntry, SettingsError> {
    let settings = store.settings()?.ok_or(SettingsError::NotInitialized)?;
    let zone = zone_of(&settings)?;
    let reporting_currency = settings.currency().clone();
    let source_currency = CurrencyScalePolicy::v1()
        .currency(&input.source_currency)
        .map_err(|_| SettingsError::InvalidCurrency)?;
    if source_currency == reporting_currency {
        return Err(SettingsError::InvalidCurrency);
    }
    let effective_at = parse_day(&input.effective_on, &zone)?;
    let rate = SetManualExchangeRateUseCase::new(store, store, &SystemClock, &Uuidv7Source)
        .execute(&SetManualExchangeRateRequest {
            source_currency,
            reporting_currency,
            quote_text: input.quote_text,
            effective_at,
        })
        .map_err(|error| map_application_error(&error))?;
    let entry = rate_entry(&rate, &zone);
    if let Some(queue) = queue {
        // The use case supersedes earlier manual revisions of the same pair and
        // day; each superseded revision is synced as its own upsert.
        let superseded_at = Some(rate.created_at());
        let superseded: Vec<ExchangeRate> = store
            .exchange_rates(true)?
            .into_iter()
            .filter(|other| other.is_superseded() && other.superseded_at() == superseded_at)
            .collect();
        for other in superseded {
            queue.record(
                store,
                &SyncEntity::ExchangeRate(other),
                SyncOperationType::RateUpsert,
            );
        }
        queue.record(
            store,
            &SyncEntity::ExchangeRate(rate),
            SyncOperationType::RateUpsert,
        );
    }
    Ok(entry)
}

fn zone_of(settings: &LedgerSettings) -> Result<TimeZone, SettingsError> {
    TimeZone::get(settings.calendar().identifier()).map_err(|_| SettingsError::Internal)
}

fn parse_day(value: &str, zone: &TimeZone) -> Result<Timestamp, SettingsError> {
    let date: Date = value
        .trim()
        .parse()
        .map_err(|_| SettingsError::InvalidEffectiveDate)?;
    date.at(12, 0, 0, 0)
        .to_zoned_datetime(zone.clone())
        .map(|zoned| zoned.timestamp())
        .map_err(|_| SettingsError::InvalidEffectiveDate)
}

fn rate_entry(rate: &ExchangeRate, zone: &TimeZone) -> ExchangeRateEntry {
    ExchangeRateEntry {
        source_currency: rate.source_currency().code().to_string(),
        reporting_currency: rate.reporting_currency().code().to_string(),
        quote_text: quote_text(rate.quote()),
        effective_on: local_date(rate.effective_at(), zone),
        origin: match rate.source() {
            ExchangeRateSource::Manual => ExchangeRateOrigin::Manual,
            ExchangeRateSource::EuropeanCentralBank => ExchangeRateOrigin::EuropeanCentralBank,
        },
        is_superseded: rate.is_superseded(),
    }
}

fn local_date(instant: Timestamp, zone: &TimeZone) -> String {
    let date = instant.to_zoned_datetime(zone.clone()).date();
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

/// Formats an exact ratio as a decimal string.
///
/// Quotes originate from decimal input, so the reduced denominator only has
/// factors of two and five and the expansion terminates within nine fractional
/// digits. The guard below keeps a defensive truncation for any other ratio.
fn quote_text(ratio: ExactRatio) -> String {
    let mut remaining = ratio.denominator();
    let mut twos = 0_u32;
    while remaining % 2 == 0 {
        remaining /= 2;
        twos += 1;
    }
    let mut fives = 0_u32;
    while remaining % 5 == 0 {
        remaining /= 5;
        fives += 1;
    }
    if remaining != 1 {
        let scaled =
            i128::from(ratio.numerator()) * 1_000_000_000 / i128::from(ratio.denominator());
        return render_decimal(scaled, 9);
    }
    let digits = twos.max(fives);
    let scaled =
        i128::from(ratio.numerator()) * 10_i128.pow(digits) / i128::from(ratio.denominator());
    render_decimal(scaled, digits)
}

fn render_decimal(scaled: i128, digits: u32) -> String {
    if digits == 0 {
        return scaled.to_string();
    }
    let mut text = scaled.to_string();
    let digits = digits as usize;
    while text.len() <= digits {
        text.insert(0, '0');
    }
    let split = text.len() - digits;
    let (whole, fraction) = text.split_at(split);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{fraction}")
    }
}

fn map_application_error(error: &ApplicationError) -> SettingsError {
    match error {
        ApplicationError::LedgerNotInitialized | ApplicationError::ProfileNotInitialized => {
            SettingsError::NotInitialized
        }
        ApplicationError::Profile(
            LedgerProfileValidationError::EmptyName
            | LedgerProfileValidationError::NameTooLong { .. }
            | LedgerProfileValidationError::InvalidNameCharacters,
        ) => SettingsError::InvalidName,
        ApplicationError::Profile(LedgerProfileValidationError::InvalidEmoji) => {
            SettingsError::InvalidEmoji
        }
        ApplicationError::Profile(LedgerProfileValidationError::UpdatedBeforeCreation) => {
            SettingsError::Internal
        }
        ApplicationError::Currency(_) => SettingsError::InvalidCurrency,
        ApplicationError::Calendar(_) => SettingsError::InvalidTimeZone,
        ApplicationError::TimeZoneChangeNotConfirmed => SettingsError::TimeZoneChangeNotConfirmed,
        ApplicationError::Quote(_) | ApplicationError::ExchangeRate(_) => {
            SettingsError::InvalidQuote
        }
        _ => SettingsError::Internal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_application::{
        CreateAccountRequest, CreateAccountWithOpeningBalanceUseCase, DefaultLedgerContent,
        InitializeLedgerRequest, InitializeLedgerUseCase,
    };
    use core_domain::{AccountOptions, AssetAccountType};
    use core_persistence::SqliteLedger;
    use std::collections::BTreeSet;

    fn store() -> SqliteLedger {
        let ledger = SqliteLedger::open_in_memory(&"77".repeat(32)).unwrap();
        let outcome = InitializeLedgerUseCase::new(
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
        .unwrap();
        assert!(outcome.did_initialize);
        ledger
    }

    fn add_account(store: &SqliteLedger, name: &str, currency_code: &str) {
        let currency = CurrencyScalePolicy::v1().currency(currency_code).unwrap();
        CreateAccountWithOpeningBalanceUseCase::new(store, store, &SystemClock, &Uuidv7Source)
            .execute(&CreateAccountRequest {
                name: name.to_string(),
                asset_type: AssetAccountType::Cash,
                currency,
                options: AccountOptions {
                    sort_order: 10,
                    is_archived: false,
                    tag_ids: BTreeSet::new(),
                    owner_id: None,
                    custom_group_id: None,
                    note: String::new(),
                    is_hidden: false,
                    is_included_in_net_worth: true,
                },
                opening_balance_text: None,
            })
            .unwrap();
    }

    fn rate(source: &str, quote: &str, effective_on: &str) -> SetManualRateInput {
        SetManualRateInput {
            source_currency: source.to_string(),
            quote_text: quote.to_string(),
            effective_on: effective_on.to_string(),
        }
    }

    #[test]
    fn load_reports_profile_settings_currencies_and_rates() {
        let store = store();
        add_account(&store, "Dollar wallet", "USD");
        set_manual_rate(&store, rate("USD", "7.2450", "2026-11-27"), None).unwrap();

        let data = load(&store).unwrap();

        assert_eq!(data.ledger_name, "Household");
        assert_eq!(data.ledger_emoji, "🐳");
        assert_eq!(data.reporting_currency, "CNY");
        assert_eq!(data.time_zone_identifier, "Asia/Shanghai");
        assert_eq!(
            data.account_currencies,
            vec!["CNY".to_string(), "USD".to_string()]
        );
        assert_eq!(data.exchange_rates.len(), 1);
        let entry = &data.exchange_rates[0];
        assert_eq!(entry.source_currency, "USD");
        assert_eq!(entry.reporting_currency, "CNY");
        assert_eq!(entry.quote_text, "7.245");
        assert_eq!(entry.effective_on, "2026-11-27");
        assert_eq!(entry.origin, ExchangeRateOrigin::Manual);
        assert!(!entry.is_superseded);
    }

    #[test]
    fn a_second_rate_for_the_same_day_supersedes_the_first() {
        let store = store();
        add_account(&store, "Dollar wallet", "USD");
        set_manual_rate(&store, rate("USD", "7.10", "2026-11-27"), None).unwrap();
        set_manual_rate(&store, rate("USD", "7.20", "2026-11-27"), None).unwrap();

        let data = load(&store).unwrap();

        assert_eq!(data.exchange_rates.len(), 2);
        let active: Vec<&ExchangeRateEntry> = data
            .exchange_rates
            .iter()
            .filter(|entry| !entry.is_superseded)
            .collect();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].quote_text, "7.2");
    }

    #[test]
    fn the_effective_date_uses_the_ledger_time_zone() {
        let store = store();
        add_account(&store, "Dollar wallet", "USD");

        let entry = set_manual_rate(&store, rate("USD", "7.2450", "2026-11-27"), None).unwrap();

        assert_eq!(entry.effective_on, "2026-11-27");
        let stored = ListExchangeRatesUseCase::new(&store).execute(true).unwrap();
        let settings = store.settings().unwrap().unwrap();
        let zone = TimeZone::get(settings.calendar().identifier()).unwrap();
        let local = stored[0].effective_at().to_zoned_datetime(zone).date();
        assert_eq!(
            format!(
                "{:04}-{:02}-{:02}",
                local.year(),
                local.month(),
                local.day()
            ),
            "2026-11-27"
        );
    }

    #[test]
    fn invalid_quotes_dates_and_currencies_are_rejected() {
        let store = store();
        add_account(&store, "Dollar wallet", "USD");

        assert_eq!(
            set_manual_rate(&store, rate("USD", "0", "2026-11-27"), None).unwrap_err(),
            SettingsError::InvalidQuote
        );
        assert_eq!(
            set_manual_rate(&store, rate("USD", "7.2", "2026-13-01"), None).unwrap_err(),
            SettingsError::InvalidEffectiveDate
        );
        assert_eq!(
            set_manual_rate(&store, rate("CNY", "1.0", "2026-11-27"), None).unwrap_err(),
            SettingsError::InvalidCurrency
        );
        assert_eq!(
            set_manual_rate(&store, rate("XYZ", "1.0", "2026-11-27"), None).unwrap_err(),
            SettingsError::InvalidCurrency
        );
    }

    #[test]
    fn the_profile_update_persists_the_new_name_and_emoji() {
        let store = store();

        let entry = update_profile(
            &store,
            UpdateProfileInput {
                name: "Household 2026".to_string(),
                emoji: "🏠".to_string(),
            },
            None,
        )
        .unwrap();

        assert_eq!(entry.name, "Household 2026");
        assert_eq!(entry.emoji, "🏠");
        let data = load(&store).unwrap();
        assert_eq!(data.ledger_name, "Household 2026");
        assert_eq!(data.ledger_emoji, "🏠");
    }

    #[test]
    fn the_profile_update_validates_name_and_emoji() {
        let store = store();

        assert_eq!(
            update_profile(
                &store,
                UpdateProfileInput {
                    name: "  ".to_string(),
                    emoji: "🐳".to_string(),
                },
                None
            )
            .unwrap_err(),
            SettingsError::InvalidName
        );
        assert_eq!(
            update_profile(
                &store,
                UpdateProfileInput {
                    name: "Household".to_string(),
                    emoji: "ab".to_string(),
                },
                None
            )
            .unwrap_err(),
            SettingsError::InvalidEmoji
        );
    }

    #[test]
    fn a_time_zone_change_requires_confirmation() {
        let store = store();
        let unconfirmed = UpdateSettingsInput {
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Europe/Berlin".to_string(),
            confirm_time_zone_change: false,
        };
        assert_eq!(
            update_settings(&store, unconfirmed, None).unwrap_err(),
            SettingsError::TimeZoneChangeNotConfirmed
        );

        let confirmed = UpdateSettingsInput {
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Europe/Berlin".to_string(),
            confirm_time_zone_change: true,
        };
        let entry = update_settings(&store, confirmed, None).unwrap();
        assert_eq!(entry.time_zone_identifier, "Europe/Berlin");
        assert_eq!(load(&store).unwrap().time_zone_identifier, "Europe/Berlin");
    }

    #[test]
    fn the_reporting_currency_can_change_and_must_be_supported() {
        let store = store();
        let entry = update_settings(
            &store,
            UpdateSettingsInput {
                currency_code: "USD".to_string(),
                time_zone_identifier: "Asia/Shanghai".to_string(),
                confirm_time_zone_change: false,
            },
            None,
        )
        .unwrap();
        assert_eq!(entry.reporting_currency, "USD");

        assert_eq!(
            update_settings(
                &store,
                UpdateSettingsInput {
                    currency_code: "XYZ".to_string(),
                    time_zone_identifier: "Asia/Shanghai".to_string(),
                    confirm_time_zone_change: false,
                },
                None
            )
            .unwrap_err(),
            SettingsError::InvalidCurrency
        );
    }

    #[test]
    fn quote_text_renders_terminating_decimals() {
        let parser = core_domain::ExchangeRateQuoteParser::default();
        for (input, expected) in [
            ("7.2450", "7.245"),
            ("0.005", "0.005"),
            ("3150", "3150"),
            ("1.2500", "1.25"),
            ("0.1", "0.1"),
        ] {
            assert_eq!(
                quote_text(parser.parse(input).unwrap()),
                expected,
                "{input}"
            );
        }
    }

    #[test]
    fn an_uninitialized_store_is_reported() {
        let store = SqliteLedger::open_in_memory(&"88".repeat(32)).unwrap();
        assert_eq!(load(&store).unwrap_err(), SettingsError::NotInitialized);
        assert_eq!(
            update_profile(
                &store,
                UpdateProfileInput {
                    name: "Household".to_string(),
                    emoji: "🐳".to_string(),
                },
                None
            )
            .unwrap_err(),
            SettingsError::NotInitialized
        );
        assert_eq!(
            update_settings(
                &store,
                UpdateSettingsInput {
                    currency_code: "USD".to_string(),
                    time_zone_identifier: "UTC".to_string(),
                    confirm_time_zone_change: false,
                },
                None
            )
            .unwrap_err(),
            SettingsError::NotInitialized
        );
        assert_eq!(
            set_manual_rate(&store, rate("USD", "7.2", "2026-11-27"), None).unwrap_err(),
            SettingsError::NotInitialized
        );
    }
}
