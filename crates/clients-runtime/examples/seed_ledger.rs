//! Seeds a ledger with synthetic transactions for local performance checks.
//!
//! Usage:
//!     cargo run -p clients-runtime --example seed_ledger -- \
//!         --data-dir <empty data directory> [--transactions <count>]
//!
//! The ledger uses CNY and Asia/Shanghai, creates the default account and
//! categories, and writes synthetic entries only. It runs on Windows because
//! the ledger key is protected with DPAPI.

#[cfg(not(windows))]
fn main() {
    eprintln!("seed_ledger runs on Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(error) = windows::run() {
        eprintln!("seed_ledger: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod windows {
    use std::path::PathBuf;
    use std::time::Instant;

    use clients_platform::WindowsKeyProtector;
    use clients_runtime::LedgerError;
    use clients_runtime::ledger::{CreateLedgerRequest, DefaultContent, LedgerService};
    use clients_runtime::master_data;
    use clients_runtime::transactions::{self, CreateTransactionInput, TransactionDraftInput};
    use core_domain::TransactionKind;

    struct Options {
        data_dir: PathBuf,
        transactions: usize,
    }

    fn options() -> Result<Options, String> {
        let mut data_dir = None;
        let mut transactions = 10_000;
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--data-dir" => {
                    data_dir = Some(PathBuf::from(
                        arguments.next().ok_or("--data-dir needs a value")?,
                    ));
                }
                "--transactions" => {
                    transactions = arguments
                        .next()
                        .ok_or("--transactions needs a value")?
                        .parse()
                        .map_err(|_| "--transactions must be a number".to_string())?;
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        }
        Ok(Options {
            data_dir: data_dir.ok_or("--data-dir is required")?,
            transactions,
        })
    }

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

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let options = options()?;
        std::fs::create_dir_all(&options.data_dir)?;
        let mut service = LedgerService::new(&options.data_dir, Box::new(WindowsKeyProtector))?;
        service.create(CreateLedgerRequest {
            name: "Performance".to_string(),
            emoji: "🐳".to_string(),
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Asia/Shanghai".to_string(),
            default_content: DefaultContent {
                cash_account_name: "Cash".to_string(),
                expense_category_names: vec!["Food".to_string(), "Transport".to_string()],
                income_category_names: vec!["Salary".to_string()],
            },
        })?;

        let database = service
            .active_database()
            .ok_or(LedgerError::NotInitialized)?;
        let data = master_data::load(database).map_err(|_| LedgerError::Internal)?;
        let account_id = data
            .accounts
            .iter()
            .find(|account| account.name == "Cash")
            .ok_or(LedgerError::Internal)?
            .id
            .to_string();
        let food = data
            .categories
            .iter()
            .find(|category| category.name == "Food")
            .ok_or(LedgerError::Internal)?
            .id
            .to_string();
        let transport = data
            .categories
            .iter()
            .find(|category| category.name == "Transport")
            .ok_or(LedgerError::Internal)?
            .id
            .to_string();
        let salary = data
            .categories
            .iter()
            .find(|category| category.name == "Salary")
            .ok_or(LedgerError::Internal)?
            .id
            .to_string();

        let started = Instant::now();
        let mut year = 2026_i16;
        let mut month = 1_i8;
        let mut day = 1_i8;
        for index in 0..options.transactions {
            if index % 20 == 0 {
                next_day(&mut year, &mut month, &mut day);
            }
            let income = index % 10 == 9;
            let (kind, category_id, amount) = if income {
                (
                    TransactionKind::Income,
                    salary.clone(),
                    format!("{}.00", 1_000 + index % 500),
                )
            } else {
                (
                    TransactionKind::Expense,
                    if index % 2 == 0 {
                        food.clone()
                    } else {
                        transport.clone()
                    },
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
            )
            .map_err(|_| LedgerError::Internal)?;
            if index > 0 && index % 2_000 == 0 {
                println!("seeded {index} transactions");
            }
        }
        println!(
            "seeded {} transactions in {:.1} s",
            options.transactions,
            started.elapsed().as_secs_f64()
        );
        Ok(())
    }
}
