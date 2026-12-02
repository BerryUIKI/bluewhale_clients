//! Versioned JSON export of the open ledger.
//!
//! The document itself is produced by the core export use case; this module
//! supplies the client version and a file name the platform save dialog can
//! offer. The JSON is built in memory: the core use case does not expose a
//! streaming writer, and a v1 ledger fits comfortably in memory.

use core_application::ExportLedgerUseCase;
use jiff::Timestamp;

use crate::clock::SystemClock;
use crate::error::LedgerError;
use crate::ledger::LedgerService;

/// A generated export, ready to be written by the platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFile {
    /// The suggested file name, including the `.json` extension.
    pub file_name: String,
    /// The pretty-printed export document.
    pub json: String,
}

/// Exports the open ledger as the versioned JSON document.
///
/// # Errors
///
/// Returns [`LedgerError::NotInitialized`] when no ledger is open and
/// [`LedgerError::ExportFailed`] when the document cannot be produced.
pub fn export_active(
    ledgers: &LedgerService,
    app_version: &str,
) -> Result<ExportFile, LedgerError> {
    let profile = ledgers
        .active_profile()
        .ok_or(LedgerError::NotInitialized)?;
    let json = ledgers.with_active_database(LedgerError::NotInitialized, |database| {
        ExportLedgerUseCase::new(database, &SystemClock)
            .export_json(app_version)
            .map_err(|_| LedgerError::ExportFailed)
    })?;
    Ok(ExportFile {
        file_name: export_file_name(&profile.name),
        json,
    })
}

fn export_file_name(ledger_name: &str) -> String {
    format!("bluewhale-{}-{}.json", slug(ledger_name), today())
}

/// Keeps letters, digits, and a single separator between words. The ledger
/// name may be in any script, so this does not restrict itself to ASCII.
fn slug(name: &str) -> String {
    const MAXIMUM_CHARACTERS: usize = 40;
    let mut slug = String::new();
    let mut separator = false;
    for character in name.trim().chars() {
        if character.is_alphanumeric() {
            if slug.chars().count() == MAXIMUM_CHARACTERS {
                break;
            }
            slug.push(character);
            separator = false;
        } else if !slug.is_empty() && !separator {
            slug.push('-');
            separator = true;
        }
    }
    let trimmed = slug.trim_end_matches('-');
    if trimmed.is_empty() {
        "ledger".to_string()
    } else {
        trimmed.to_string()
    }
}

fn today() -> String {
    let date = Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date();
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_name_combines_the_slug_and_the_date() {
        let name = export_file_name("Household");
        assert!(name.starts_with("bluewhale-Household-"));
        assert!(name.ends_with(".json"));
        assert_eq!(
            name.len(),
            "bluewhale-Household-".len() + 10 + ".json".len()
        );
    }

    #[test]
    fn the_slug_keeps_scripts_and_collapses_separators() {
        assert_eq!(slug("  Household budget  "), "Household-budget");
        assert_eq!(slug("家庭账本"), "家庭账本");
        assert_eq!(slug("a//b  c"), "a-b-c");
        assert_eq!(slug("!!!"), "ledger");
        assert_eq!(slug(""), "ledger");
    }

    #[test]
    fn the_slug_is_bounded() {
        let name = "x".repeat(120);
        assert_eq!(slug(&name).chars().count(), 40);
    }
}
