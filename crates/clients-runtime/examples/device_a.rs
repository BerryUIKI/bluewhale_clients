//! A second client for the two-device sync checks.
//!
//! Usage:
//!     cargo run -p clients-runtime --example device_a -- \
//!         --data-dir <data directory> <command> [options]
//!
//! Commands:
//!     configure --server <url>
//!     request-link --email <email>
//!     verify --link <link>
//!     create [--name <name>]
//!     enable
//!     record --amount <decimal> [--note <text>]
//!     edit --transaction <id> [--amount <decimal>] [--note <text>]
//!     show --transaction <id>
//!     sync
//!     status
//!     remote
//!     restore --ledger <id>
//!     conflicts
//!     resolve --conflict <id> --side local|remote
//!     devices
//!     revoke --device <id>
//!
//! Every command prints `key=value` lines the end-to-end runner reads. The data
//! directory must be empty for the first command and reused afterwards. The
//! helper runs on Windows because the ledger key is protected with DPAPI, and
//! it writes synthetic data only.

#[cfg(not(windows))]
fn main() {
    eprintln!("device_a runs on Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(error) = windows::run() {
        eprintln!("device_a: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod windows {
    use std::path::PathBuf;

    use clients_platform::WindowsKeyProtector;
    use clients_runtime::ledger::{CreateLedgerRequest, DefaultContent, LedgerService};
    use clients_runtime::sync::{
        remote_ledgers, restore as restore_ledger, service as sync_service,
        transport::UreqTransport,
    };
    use clients_runtime::transactions::{
        self, CreateTransactionInput, TransactionDraftInput, UpdateTransactionInput,
    };
    use clients_runtime::{ConflictResolution, SyncStatus, master_data};
    use core_domain::{Money, TransactionKind};

    struct Options {
        data_dir: PathBuf,
        command: String,
        flags: Vec<(String, String)>,
    }

    fn required_value(arguments: &mut impl Iterator<Item = String>) -> Result<String, String> {
        arguments
            .next()
            .ok_or_else(|| "the option needs a value".to_string())
    }

    fn options() -> Result<Options, String> {
        let mut arguments = std::env::args().skip(1);
        let mut data_dir = None;
        let mut command = None;
        let mut flags = Vec::new();
        while let Some(argument) = arguments.next() {
            if argument == "--data-dir" {
                data_dir = Some(PathBuf::from(required_value(&mut arguments)?));
            } else if let Some(name) = argument.strip_prefix("--") {
                flags.push((name.to_string(), required_value(&mut arguments)?));
            } else if command.replace(argument.clone()).is_some() {
                return Err(format!("unexpected argument: {argument}"));
            }
        }
        Ok(Options {
            data_dir: data_dir.ok_or("--data-dir is required")?,
            command: command.ok_or("a command is required")?,
            flags,
        })
    }

    fn value(flags: &[(String, String)], name: &str) -> Result<String, String> {
        flags
            .iter()
            .rev()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.clone())
            .ok_or_else(|| format!("--{name} is required"))
    }

    fn optional(flags: &[(String, String)], name: &str) -> Option<String> {
        flags
            .iter()
            .rev()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.clone())
    }

    /// Formats an amount the way the ledger stores it.
    fn money_text(money: &Money) -> String {
        let scale = usize::from(money.currency().scale());
        let mut factor = 1_i64;
        for _ in 0..scale {
            factor *= 10;
        }
        let minor_units = money.minor_units();
        format!(
            "{}.{:0width$}",
            minor_units / factor,
            minor_units % factor,
            width = scale
        )
    }

    fn print_status(status: &SyncStatus) {
        println!("configured={}", status.configured);
        println!("signed_in={}", status.signed_in);
        println!("email={}", status.email.as_deref().unwrap_or(""));
        println!(
            "device_name={}",
            status.device_name.as_deref().unwrap_or("")
        );
        println!("ledger_enabled={}", status.ledger_enabled);
        println!("pending={}", status.pending);
        println!("conflicts={}", status.conflicts);
        println!(
            "last_sync_at={}",
            status
                .last_sync_at
                .map(|value| value.to_string())
                .unwrap_or_default()
        );
        println!("last_error={}", status.last_error.as_deref().unwrap_or(""));
    }

    fn print_ledger(ledgers: &LedgerService) {
        match ledgers.active_profile() {
            Some(profile) => {
                println!("ledger_id={}", profile.id);
                println!("ledger_name={}", profile.name);
            }
            None => println!("ledger_id="),
        }
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        let options = options()?;
        std::fs::create_dir_all(&options.data_dir)?;
        let mut ledgers = LedgerService::new(&options.data_dir, Box::new(WindowsKeyProtector))?;
        let transport = UreqTransport::new();

        match options.command.as_str() {
            "configure" => {
                sync_service::configure(&ledgers, &value(&options.flags, "server")?)?;
                println!("configured=true");
            }
            "request-link" => {
                sync_service::request_magic_link(
                    &ledgers,
                    &transport,
                    &value(&options.flags, "email")?,
                )?;
                println!("requested=true");
            }
            "verify" => {
                let status =
                    sync_service::verify(&ledgers, &transport, &value(&options.flags, "link")?)?;
                print_status(&status);
            }
            "create" => {
                let name = optional(&options.flags, "name").unwrap_or_else(|| "Household".into());
                ledgers.create(CreateLedgerRequest {
                    name,
                    emoji: "🐳".to_string(),
                    currency_code: "CNY".to_string(),
                    time_zone_identifier: "Asia/Shanghai".to_string(),
                    default_content: DefaultContent {
                        cash_account_name: "Cash".to_string(),
                        expense_category_names: vec!["Food".to_string()],
                        income_category_names: vec!["Salary".to_string()],
                    },
                })?;
                print_ledger(&ledgers);
            }
            "enable" => {
                let status = sync_service::enable_ledger(&ledgers, &transport)?;
                print_status(&status);
            }
            "record" => {
                let amount = value(&options.flags, "amount")?;
                let note = optional(&options.flags, "note");
                let queue = sync_service::active_change_queue(&ledgers);
                let database = ledgers.active_database().ok_or("the ledger is not open")?;
                let data = master_data::load(database).map_err(|error| error.to_string())?;
                let account = data
                    .accounts
                    .iter()
                    .find(|account| account.name == "Cash")
                    .ok_or("the ledger has no Cash account")?;
                let category = data
                    .categories
                    .iter()
                    .find(|category| category.name == "Food")
                    .ok_or("the ledger has no Food category")?;
                let entry = transactions::create(
                    database,
                    CreateTransactionInput {
                        draft: TransactionDraftInput {
                            kind: TransactionKind::Expense,
                            amount_text: amount,
                            destination_amount_text: None,
                            occurred_at: "2026-12-02T12:00".to_string(),
                            account_id: account.id.to_string(),
                            destination_account_id: None,
                            category_id: Some(category.id.to_string()),
                            tag_ids: Vec::new(),
                            counterparty_id: None,
                            note,
                        },
                    },
                    queue.as_ref(),
                )
                .map_err(|error| error.to_string())?;
                println!("transaction_id={}", entry.id);
                println!("amount={}", money_text(&entry.amount));
                println!("note={}", entry.note.as_deref().unwrap_or(""));
            }
            "edit" => {
                let id = value(&options.flags, "transaction")?;
                let queue = sync_service::active_change_queue(&ledgers);
                let database = ledgers.active_database().ok_or("the ledger is not open")?;
                let current =
                    transactions::get(database, &id).map_err(|error| error.to_string())?;
                let amount_text = optional(&options.flags, "amount")
                    .unwrap_or_else(|| money_text(&current.amount));
                let note = optional(&options.flags, "note").or_else(|| current.note.clone());
                let entry = transactions::update(
                    database,
                    UpdateTransactionInput {
                        id,
                        draft: TransactionDraftInput {
                            kind: current.kind,
                            amount_text,
                            destination_amount_text: current
                                .destination_amount
                                .as_ref()
                                .map(money_text),
                            occurred_at: current.occurred_at_local.clone(),
                            account_id: current.account_id.to_string(),
                            destination_account_id: current
                                .destination_account_id
                                .map(|account| account.to_string()),
                            category_id: current.category_id.map(|category| category.to_string()),
                            tag_ids: current.tag_ids.iter().map(ToString::to_string).collect(),
                            counterparty_id: current
                                .counterparty_id
                                .map(|counterparty| counterparty.to_string()),
                            note,
                        },
                    },
                    queue.as_ref(),
                )
                .map_err(|error| error.to_string())?;
                println!("transaction_id={}", entry.id);
                println!("amount={}", money_text(&entry.amount));
                println!("note={}", entry.note.as_deref().unwrap_or(""));
            }
            "show" => {
                let id = value(&options.flags, "transaction")?;
                let database = ledgers.active_database().ok_or("the ledger is not open")?;
                let entry = transactions::get(database, &id).map_err(|error| error.to_string())?;
                println!("transaction_id={}", entry.id);
                println!("amount={}", money_text(&entry.amount));
                println!("note={}", entry.note.as_deref().unwrap_or(""));
                println!("deleted={}", entry.is_deleted);
            }
            "sync" => {
                let outcome = sync_service::sync_now(&ledgers, &transport)?;
                println!("pushed={}", outcome.pushed);
                println!("pulled={}", outcome.pulled);
                println!("skipped={}", outcome.skipped);
                println!("conflicts={}", outcome.conflicts);
                println!("cursor={}", outcome.cursor);
            }
            "status" => print_status(&sync_service::status(&ledgers)),
            "devices" => {
                for device in sync_service::devices(&ledgers, &transport)? {
                    println!(
                        "device id={} name={} platform={} revoked={} current={}",
                        device.id, device.name, device.platform, device.revoked, device.is_current
                    );
                }
            }
            "remote" => {
                for ledger in remote_ledgers(&ledgers, &transport)? {
                    println!(
                        "ledger id={} seq={} key_version={} local={}",
                        ledger.ledger_id,
                        ledger.latest_seq,
                        ledger.latest_key_version,
                        ledger.local
                    );
                }
            }
            "conflicts" => {
                for conflict in sync_service::conflicts(&ledgers)? {
                    println!(
                        "conflict id={} entity={:?} label={} resolved={}",
                        conflict.id,
                        conflict.entity_type,
                        conflict.entity_label.as_deref().unwrap_or(""),
                        conflict.resolution.is_some()
                    );
                }
            }
            "resolve" => {
                let conflict = value(&options.flags, "conflict")?;
                let side = match value(&options.flags, "side")?.as_str() {
                    "local" => ConflictResolution::Local,
                    "remote" => ConflictResolution::Remote,
                    other => return Err(format!("unknown side: {other}").into()),
                };
                sync_service::resolve_conflict(&ledgers, &conflict, side)?;
                println!("resolved={conflict}");
            }
            "restore" => {
                let id = value(&options.flags, "ledger")?;
                let summary = restore_ledger(&mut ledgers, &transport, &id)?;
                println!("ledger_id={}", summary.id);
                println!("ledger_name={}", summary.name);
            }
            "revoke" => {
                let device = value(&options.flags, "device")?;
                sync_service::revoke_device(&ledgers, &transport, &device)?;
                println!("revoked={device}");
            }
            other => return Err(format!("unknown command: {other}").into()),
        }
        Ok(())
    }
}
