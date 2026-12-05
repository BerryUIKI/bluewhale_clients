//! Debug-only diagnostics.
//!
//! The seeding command is registered in every build so the generated bindings
//! stay stable, but only a debug build runs the seeding path. Release builds
//! answer with an unavailable error and compile no seeding code.

#[cfg(debug_assertions)]
use clients_runtime::TransactionError;
#[cfg(debug_assertions)]
use clients_runtime::master_data;
#[cfg(debug_assertions)]
use clients_runtime::transactions::{self, CreateTransactionInput, TransactionDraftInput};
#[cfg(debug_assertions)]
use core_domain::{CategoryKind, TransactionKind};
use tauri::State;

use crate::CommandError;
use crate::ledger::AppState;

/// The result of seeding synthetic transactions.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DebugSeedResultDto {
    /// The number of entries written.
    pub created: u32,
}

/// Writes synthetic transactions into the active ledger.
///
/// This command exists for the Android performance check. It is a development
/// diagnostic: release builds register the command but always return an
/// unavailable error, and no seeding code is compiled into them.
///
/// # Errors
///
/// Returns an unavailable error in release builds, a forbidden error while the
/// application lock is engaged, or a ledger error when the active ledger cannot
/// be written.
#[tauri::command]
#[specta::specta]
pub fn debug_seed_transactions(
    state: State<'_, AppState>,
    count: u32,
) -> Result<DebugSeedResultDto, CommandError> {
    seed(state.inner(), count)
}

#[cfg(debug_assertions)]
fn seed(state: &AppState, count: u32) -> Result<DebugSeedResultDto, CommandError> {
    let service = state.require_unlocked()?;
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            let data = master_data::load(database).map_err(|_| TransactionError::Internal)?;
            let account = data
                .accounts
                .iter()
                .find(|account| !account.is_archived)
                .ok_or(TransactionError::Internal)?;
            let expense_ids: Vec<String> = data
                .categories
                .iter()
                .filter(|category| category.kind == CategoryKind::Expense && !category.is_archived)
                .map(|category| category.id.to_string())
                .collect();
            let income_id = data
                .categories
                .iter()
                .find(|category| category.kind == CategoryKind::Income && !category.is_archived)
                .map(|category| category.id.to_string())
                .ok_or(TransactionError::Internal)?;
            if expense_ids.is_empty() {
                return Err(TransactionError::Internal);
            }
            let account_id = account.id.to_string();

            let mut year = 2026_i16;
            let mut month = 1_i8;
            let mut day = 1_i8;
            for index in 0..count {
                if index % 20 == 0 {
                    next_day(&mut year, &mut month, &mut day);
                }
                let (kind, category_id, amount) = if index % 10 == 9 {
                    (
                        TransactionKind::Income,
                        income_id.clone(),
                        format!("{}.00", 1_000 + index % 500),
                    )
                } else {
                    (
                        TransactionKind::Expense,
                        expense_ids[(index as usize) % expense_ids.len()].clone(),
                        format!("{}.{:02}", 10 + index % 50, index % 100),
                    )
                };
                let occurred_at = format!(
                    "{year:04}-{month:02}-{day:02}T{:02}:{:02}",
                    8 + (index / 60) % 12,
                    index % 60
                );
                transactions::create(
                    database,
                    CreateTransactionInput {
                        draft: TransactionDraftInput {
                            kind,
                            amount_text: amount,
                            destination_amount_text: None,
                            occurred_at,
                            account_id: account_id.clone(),
                            destination_account_id: None,
                            category_id: Some(category_id),
                            tag_ids: Vec::new(),
                            counterparty_id: None,
                            note: Some(format!("Synthetic entry {index}")),
                        },
                    },
                    None,
                )?;
            }
            Ok(DebugSeedResultDto { created: count })
        })
        .map_err(crate::transactions::map_transaction_error)
}

#[cfg(not(debug_assertions))]
fn seed(_state: &AppState, _count: u32) -> Result<DebugSeedResultDto, CommandError> {
    Err(CommandError::new(
        crate::ErrorCode::Unavailable,
        "errors.debug_only",
    ))
}

#[cfg(debug_assertions)]
fn next_day(year: &mut i16, month: &mut i8, day: &mut i8) {
    let days_in_month = match *month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => 28,
    };
    *day += 1;
    if *day > days_in_month {
        *day = 1;
        *month += 1;
        if *month > 12 {
            *month = 1;
            *year += 1;
        }
    }
}
