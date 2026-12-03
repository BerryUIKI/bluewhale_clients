//! Tauri commands. Handlers validate transport input, call a runtime
//! operation, and map failures to [`CommandError`].

use tauri::{AppHandle, Manager, State};

use clients_runtime::transactions as transaction_service;
use clients_runtime::{
    DashboardError, DeviceSettings, DeviceSettingsError, MasterDataError, SettingsError,
    TransactionError, dashboard as dashboard_service, export_active, master_data,
    settings as settings_service, sync::UreqTransport, sync::restore as sync_restore,
    sync::service as sync_service,
};

use crate::dashboard::{
    CategoryRankingDto, CategoryRankingRequestDto, DashboardDto, DashboardRequestDto,
    map_dashboard_error,
};
use crate::ledger::{
    ActiveLedgerProfileDto, AppState, CreateLedgerRequestDto, LedgerListDto, LedgerSummaryDto,
    RemovedLedgerDto, map_ledger_error,
};
use crate::master_data::{
    AccountCreateRequestDto, AccountDto, AccountGroupCreateRequestDto, AccountGroupDto,
    AccountGroupUpdateRequestDto, AccountUpdateRequestDto, CategoryCreateRequestDto, CategoryDto,
    CategoryGroupCreateRequestDto, CategoryGroupDto, CategoryGroupUpdateRequestDto,
    CategoryUpdateRequestDto, CounterpartyCreateRequestDto, CounterpartyDto,
    CounterpartyUpdateRequestDto, MasterDataDto, TagCreateRequestDto, TagDto, TagUpdateRequestDto,
    map_master_data_error,
};
use crate::platform::{
    AppLockStatusDto, DeviceSettingsDto, ExportResultDto, NotificationStatusDto,
    PlatformCapabilitiesDto, PlatformState, UnlockResultDto,
};
use crate::settings::{
    ExchangeRateDto, ExchangeRateSetRequestDto, LedgerProfileDto, LedgerProfileUpdateRequestDto,
    LedgerSettingsDto, LedgerSettingsEntryDto, LedgerSettingsUpdateRequestDto, map_settings_error,
};
use crate::sync::{
    RemoteLedgerDto, SyncConfigureRequestDto, SyncConflictDto, SyncDeviceDto,
    SyncMagicLinkRequestDto, SyncOutcomeDto, SyncResolveRequestDto, SyncRestoreRequestDto,
    SyncRevokeRequestDto, SyncStatusDto, SyncVerifyRequestDto, map_sync_error,
};
use crate::transactions::{
    TransactionCreateRequestDto, TransactionDto, TransactionListDto, TransactionQueryRequestDto,
    TransactionUpdateRequestDto, map_transaction_error,
};
use crate::{AppInfo, CommandError, ErrorCode};

/// Returns the build and platform information shown by the shell.
///
/// # Errors
///
/// Returns [`CommandError`] when the package metadata is unavailable.
#[tauri::command]
#[specta::specta]
pub fn app_info(app: AppHandle) -> Result<AppInfo, CommandError> {
    let package = app.package_info();
    let details = clients_runtime::app_details(package.name.clone(), package.version.to_string());
    Ok(AppInfo::from(details))
}

/// Returns the ledger selector data.
///
/// # Errors
///
/// Returns [`CommandError`] when the catalog cannot be read.
#[tauri::command]
#[specta::specta]
pub fn ledger_list(state: State<'_, AppState>) -> Result<LedgerListDto, CommandError> {
    let service = state.lock()?;
    service
        .list()
        .map(LedgerListDto::from)
        .map_err(map_ledger_error)
}

/// Creates a ledger, initializes its database, and selects it.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn ledger_create(
    state: State<'_, AppState>,
    request: CreateLedgerRequestDto,
) -> Result<LedgerSummaryDto, CommandError> {
    let mut service = state.require_unlocked()?;
    service
        .create(request.into())
        .map(LedgerSummaryDto::from)
        .map_err(map_ledger_error)
}

/// Opens and selects a ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when the ledger is unknown or its store cannot be
/// opened.
#[tauri::command]
#[specta::specta]
pub fn ledger_switch(
    state: State<'_, AppState>,
    ledger_id: String,
) -> Result<LedgerSummaryDto, CommandError> {
    let mut service = state.require_unlocked()?;
    service
        .switch(&ledger_id)
        .map(LedgerSummaryDto::from)
        .map_err(map_ledger_error)
}

/// Removes a ledger from this device without deleting its files.
///
/// # Errors
///
/// Returns [`CommandError`] when the ledger is unknown or the catalog cannot be
/// written.
#[tauri::command]
#[specta::specta]
pub fn ledger_remove(
    state: State<'_, AppState>,
    ledger_id: String,
) -> Result<RemovedLedgerDto, CommandError> {
    let mut service = state.require_unlocked()?;
    service
        .remove(&ledger_id)
        .map(|removed| RemovedLedgerDto {
            id: removed.id,
            data_path: removed.data_path,
        })
        .map_err(map_ledger_error)
}

/// Returns the profile of the open ledger, if any.
///
/// # Errors
///
/// Returns [`CommandError`] when the application state is unavailable.
#[tauri::command]
#[specta::specta]
pub fn ledger_active_profile(
    state: State<'_, AppState>,
) -> Result<Option<ActiveLedgerProfileDto>, CommandError> {
    let service = state.lock()?;
    Ok(service.active_profile().map(Into::into))
}

/// Returns every master-data record of the open ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when no ledger is open or a record cannot be read.
#[tauri::command]
#[specta::specta]
pub fn master_data(state: State<'_, AppState>) -> Result<MasterDataDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(MasterDataError::NoActiveLedger, master_data::load)
        .map(MasterDataDto::from)
        .map_err(map_master_data_error)
}

/// Creates an account and its optional opening balance.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn account_create(
    state: State<'_, AppState>,
    request: AccountCreateRequestDto,
) -> Result<AccountDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_account(database, request.into(), queue.as_ref())
        })
        .map(AccountDto::from)
        .map_err(map_master_data_error)
}

/// Updates an account without changing its currency.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn account_update(
    state: State<'_, AppState>,
    request: AccountUpdateRequestDto,
) -> Result<AccountDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_account(database, request.into(), queue.as_ref())
        })
        .map(AccountDto::from)
        .map_err(map_master_data_error)
}

/// Creates an account group.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn account_group_create(
    state: State<'_, AppState>,
    request: AccountGroupCreateRequestDto,
) -> Result<AccountGroupDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_account_group(database, request.into(), queue.as_ref())
        })
        .map(AccountGroupDto::from)
        .map_err(map_master_data_error)
}

/// Updates an account group.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn account_group_update(
    state: State<'_, AppState>,
    request: AccountGroupUpdateRequestDto,
) -> Result<AccountGroupDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_account_group(database, request.into(), queue.as_ref())
        })
        .map(AccountGroupDto::from)
        .map_err(map_master_data_error)
}

/// Creates a category group.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn category_group_create(
    state: State<'_, AppState>,
    request: CategoryGroupCreateRequestDto,
) -> Result<CategoryGroupDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_category_group(database, request.into(), queue.as_ref())
        })
        .map(CategoryGroupDto::from)
        .map_err(map_master_data_error)
}

/// Updates a category group.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn category_group_update(
    state: State<'_, AppState>,
    request: CategoryGroupUpdateRequestDto,
) -> Result<CategoryGroupDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_category_group(database, request.into(), queue.as_ref())
        })
        .map(CategoryGroupDto::from)
        .map_err(map_master_data_error)
}

/// Creates a leaf category.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn category_create(
    state: State<'_, AppState>,
    request: CategoryCreateRequestDto,
) -> Result<CategoryDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_category(database, request.into(), queue.as_ref())
        })
        .map(CategoryDto::from)
        .map_err(map_master_data_error)
}

/// Updates a leaf category.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn category_update(
    state: State<'_, AppState>,
    request: CategoryUpdateRequestDto,
) -> Result<CategoryDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_category(database, request.into(), queue.as_ref())
        })
        .map(CategoryDto::from)
        .map_err(map_master_data_error)
}

/// Creates a tag.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn tag_create(
    state: State<'_, AppState>,
    request: TagCreateRequestDto,
) -> Result<TagDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_tag(database, request.into(), queue.as_ref())
        })
        .map(TagDto::from)
        .map_err(map_master_data_error)
}

/// Updates a tag.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn tag_update(
    state: State<'_, AppState>,
    request: TagUpdateRequestDto,
) -> Result<TagDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_tag(database, request.into(), queue.as_ref())
        })
        .map(TagDto::from)
        .map_err(map_master_data_error)
}

/// Creates a counterparty.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn counterparty_create(
    state: State<'_, AppState>,
    request: CounterpartyCreateRequestDto,
) -> Result<CounterpartyDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::create_counterparty(database, request.into(), queue.as_ref())
        })
        .map(CounterpartyDto::from)
        .map_err(map_master_data_error)
}

/// Updates a counterparty.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn counterparty_update(
    state: State<'_, AppState>,
    request: CounterpartyUpdateRequestDto,
) -> Result<CounterpartyDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(MasterDataError::NoActiveLedger, |database| {
            master_data::update_counterparty(database, request.into(), queue.as_ref())
        })
        .map(CounterpartyDto::from)
        .map_err(map_master_data_error)
}

/// Lists transactions matching the query.
///
/// # Errors
///
/// Returns [`CommandError`] for a malformed filter or a store failure.
#[tauri::command]
#[specta::specta]
pub fn transaction_list(
    state: State<'_, AppState>,
    request: TransactionQueryRequestDto,
) -> Result<TransactionListDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::list(database, &request.into())
        })
        .map(|entries| TransactionListDto {
            transactions: entries.into_iter().map(Into::into).collect(),
        })
        .map_err(map_transaction_error)
}

/// Returns one transaction.
///
/// # Errors
///
/// Returns [`CommandError`] when the transaction does not exist or the store
/// fails.
#[tauri::command]
#[specta::specta]
pub fn transaction_get(
    state: State<'_, AppState>,
    transaction_id: String,
) -> Result<TransactionDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::get(database, &transaction_id)
        })
        .map(TransactionDto::from)
        .map_err(map_transaction_error)
}

/// Creates a transaction.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input or a store failure.
#[tauri::command]
#[specta::specta]
pub fn transaction_create(
    state: State<'_, AppState>,
    request: TransactionCreateRequestDto,
) -> Result<TransactionDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::create(database, request.into(), queue.as_ref())
        })
        .map(TransactionDto::from)
        .map_err(map_transaction_error)
}

/// Updates a transaction.
///
/// # Errors
///
/// Returns [`CommandError`] for invalid input, an unusable transaction, or a
/// store failure.
#[tauri::command]
#[specta::specta]
pub fn transaction_update(
    state: State<'_, AppState>,
    request: TransactionUpdateRequestDto,
) -> Result<TransactionDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::update(database, request.into(), queue.as_ref())
        })
        .map(TransactionDto::from)
        .map_err(map_transaction_error)
}

/// Soft-deletes a transaction.
///
/// # Errors
///
/// Returns [`CommandError`] when the transaction does not exist or the store
/// fails.
#[tauri::command]
#[specta::specta]
pub fn transaction_delete(
    state: State<'_, AppState>,
    transaction_id: String,
) -> Result<TransactionDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::set_deleted(database, &transaction_id, true, queue.as_ref())
        })
        .map(TransactionDto::from)
        .map_err(map_transaction_error)
}

/// Restores a soft-deleted transaction.
///
/// # Errors
///
/// Returns [`CommandError`] when the transaction does not exist or the store
/// fails.
#[tauri::command]
#[specta::specta]
pub fn transaction_restore(
    state: State<'_, AppState>,
    transaction_id: String,
) -> Result<TransactionDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(TransactionError::NoActiveLedger, |database| {
            transaction_service::set_deleted(database, &transaction_id, false, queue.as_ref())
        })
        .map(TransactionDto::from)
        .map_err(map_transaction_error)
}

/// Loads the dashboard for a ledger month.
///
/// # Errors
///
/// Returns [`CommandError`] for a malformed month or a store failure. A missing
/// exchange rate is returned in the dashboard payload, not as an error.
#[tauri::command]
#[specta::specta]
pub fn dashboard_load(
    state: State<'_, AppState>,
    request: DashboardRequestDto,
) -> Result<DashboardDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(DashboardError::NoActiveLedger, |database| {
            dashboard_service::load(database, Some(request.month.as_str()))
        })
        .map(DashboardDto::from)
        .map_err(map_dashboard_error)
}

/// Loads the category ranking for a ledger month and kind.
///
/// # Errors
///
/// Returns [`CommandError`] for a malformed month or a store failure. A missing
/// exchange rate is returned in the report payload, not as an error.
#[tauri::command]
#[specta::specta]
pub fn report_category_ranking(
    state: State<'_, AppState>,
    request: CategoryRankingRequestDto,
) -> Result<CategoryRankingDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(DashboardError::NoActiveLedger, |database| {
            dashboard_service::category_ranking(
                database,
                Some(request.month.as_str()),
                request.kind.into(),
            )
        })
        .map(CategoryRankingDto::from)
        .map_err(map_dashboard_error)
}

/// Returns the profile, reporting currency, time zone, and exchange rates of
/// the open ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when no ledger is open or a read fails.
#[tauri::command]
#[specta::specta]
pub fn settings_load(state: State<'_, AppState>) -> Result<LedgerSettingsDto, CommandError> {
    let service = state.lock()?;
    service
        .with_active_database(SettingsError::NoActiveLedger, |database| {
            settings_service::load(database)
        })
        .map(LedgerSettingsDto::from)
        .map_err(map_settings_error)
}

/// Renames the open ledger.
///
/// # Errors
///
/// Returns [`CommandError`] for an invalid name or emoji, or when no ledger is
/// open.
#[tauri::command]
#[specta::specta]
pub fn settings_profile_update(
    state: State<'_, AppState>,
    request: LedgerProfileUpdateRequestDto,
) -> Result<LedgerProfileDto, CommandError> {
    let mut service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    let entry = service
        .with_active_database(SettingsError::NoActiveLedger, |database| {
            settings_service::update_profile(
                database,
                clients_runtime::UpdateProfileInput {
                    name: request.name,
                    emoji: request.emoji,
                },
                queue.as_ref(),
            )
        })
        .map_err(map_settings_error)?;
    service.refresh_active().map_err(map_ledger_error)?;
    Ok(LedgerProfileDto::from(entry))
}

/// Changes the reporting currency and, with explicit confirmation, the ledger
/// time zone.
///
/// # Errors
///
/// Returns [`CommandError`] for an unsupported currency or zone, an unconfirmed
/// time-zone change, or when no ledger is open.
#[tauri::command]
#[specta::specta]
pub fn settings_update(
    state: State<'_, AppState>,
    request: LedgerSettingsUpdateRequestDto,
) -> Result<LedgerSettingsEntryDto, CommandError> {
    let mut service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    let entry = service
        .with_active_database(SettingsError::NoActiveLedger, |database| {
            settings_service::update_settings(
                database,
                clients_runtime::UpdateSettingsInput {
                    currency_code: request.currency_code,
                    time_zone_identifier: request.time_zone_identifier,
                    confirm_time_zone_change: request.confirm_time_zone_change,
                },
                queue.as_ref(),
            )
        })
        .map_err(map_settings_error)?;
    service.refresh_active().map_err(map_ledger_error)?;
    Ok(LedgerSettingsEntryDto::from(entry))
}

/// Records a manual exchange rate to the reporting currency.
///
/// # Errors
///
/// Returns [`CommandError`] for an unknown or identical currency, a malformed
/// quote or date, or when no ledger is open.
#[tauri::command]
#[specta::specta]
pub fn exchange_rate_set(
    state: State<'_, AppState>,
    request: ExchangeRateSetRequestDto,
) -> Result<ExchangeRateDto, CommandError> {
    let service = state.lock()?;
    let queue = sync_service::active_change_queue(&service);
    service
        .with_active_database(SettingsError::NoActiveLedger, |database| {
            settings_service::set_manual_rate(
                database,
                clients_runtime::SetManualRateInput {
                    source_currency: request.source_currency,
                    quote_text: request.quote_text,
                    effective_on: request.effective_on,
                },
                queue.as_ref(),
            )
        })
        .map(ExchangeRateDto::from)
        .map_err(map_settings_error)
}

/// Runs a blocking runtime operation off the interface thread.
async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, CommandError> + Send + 'static,
) -> Result<T, CommandError> {
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(|_| CommandError::internal("errors.sync_internal"))?
}

/// Returns the sync state of this device and the open ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when the state cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn sync_status(app: AppHandle) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Stores the sync server address for this device.
///
/// # Errors
///
/// Returns [`CommandError`] for an insecure address or an unreadable state.
#[tauri::command]
#[specta::specta]
pub async fn sync_configure(
    app: AppHandle,
    request: SyncConfigureRequestDto,
) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        sync_service::configure(&service, &request.server_url).map_err(map_sync_error)?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Requests a magic link for the configured server.
///
/// # Errors
///
/// Returns [`CommandError`] when the server is not configured, the email is
/// invalid, or the request fails.
#[tauri::command]
#[specta::specta]
pub async fn sync_request_magic_link(
    app: AppHandle,
    request: SyncMagicLinkRequestDto,
) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::request_magic_link(&service, &transport, &request.email)
            .map_err(map_sync_error)?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Completes sign-in with a pasted email link or token.
///
/// # Errors
///
/// Returns [`CommandError`] for an unusable link, a network failure, or a
/// rejected device registration.
#[tauri::command]
#[specta::specta]
pub async fn sync_verify(
    app: AppHandle,
    request: SyncVerifyRequestDto,
) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::verify(&service, &transport, &request.link)
            .map(SyncStatusDto::from)
            .map_err(map_sync_error)
    })
    .await
}

/// Signs out and removes the stored session tokens.
///
/// # Errors
///
/// Returns [`CommandError`] when the stored session cannot be removed.
#[tauri::command]
#[specta::specta]
pub async fn sync_sign_out(app: AppHandle) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::sign_out(&service, &transport).map_err(map_sync_error)?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Enables sync for the open ledger, queues existing data, and syncs once.
///
/// # Errors
///
/// Returns [`CommandError`] when not signed in, the ledger is registered to
/// another device, or the requests fail.
#[tauri::command]
#[specta::specta]
pub async fn sync_enable_ledger(app: AppHandle) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::enable_ledger(&service, &transport)
            .map(SyncStatusDto::from)
            .map_err(map_sync_error)
    })
    .await
}

/// Pushes local changes, pulls remote ones, and acknowledges the cursor.
///
/// # Errors
///
/// Returns [`CommandError`] when sync is not enabled, the server is unreachable,
/// or a request is rejected.
#[tauri::command]
#[specta::specta]
pub async fn sync_now(app: AppHandle) -> Result<SyncOutcomeDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::sync_now(&service, &transport)
            .map(SyncOutcomeDto::from)
            .map_err(map_sync_error)
    })
    .await
}

/// Lists the conflicts of the open ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when no ledger is open or a read fails.
#[tauri::command]
#[specta::specta]
pub async fn sync_conflicts(app: AppHandle) -> Result<Vec<SyncConflictDto>, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        sync_service::conflicts(&service)
            .map(|conflicts| conflicts.into_iter().map(SyncConflictDto::from).collect())
            .map_err(map_sync_error)
    })
    .await
}

/// Resolves a conflict and returns the refreshed queue.
///
/// # Errors
///
/// Returns [`CommandError`] when the conflict is missing, already resolved, or
/// the store fails.
#[tauri::command]
#[specta::specta]
pub async fn sync_resolve_conflict(
    app: AppHandle,
    request: SyncResolveRequestDto,
) -> Result<Vec<SyncConflictDto>, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        sync_service::resolve_conflict(&service, &request.conflict_id, request.resolution.into())
            .map_err(map_sync_error)?;
        sync_service::conflicts(&service)
            .map(|conflicts| conflicts.into_iter().map(SyncConflictDto::from).collect())
            .map_err(map_sync_error)
    })
    .await
}

/// Lists the devices of the signed-in account.
///
/// # Errors
///
/// Returns [`CommandError`] when not signed in or the request fails.
#[tauri::command]
#[specta::specta]
pub async fn sync_devices(app: AppHandle) -> Result<Vec<SyncDeviceDto>, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::devices(&service, &transport)
            .map(|devices| devices.into_iter().map(SyncDeviceDto::from).collect())
            .map_err(map_sync_error)
    })
    .await
}

/// Revokes a device and rotates the ledger key when another device is revoked.
///
/// # Errors
///
/// Returns [`CommandError`] when not signed in, the request fails, or a key
/// cannot be rotated.
#[tauri::command]
#[specta::specta]
pub async fn sync_revoke_device(
    app: AppHandle,
    request: SyncRevokeRequestDto,
) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_service::revoke_device(&service, &transport, &request.device_id)
            .map_err(map_sync_error)?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Queues entities that were saved locally but never recorded.
///
/// # Errors
///
/// Returns [`CommandError`] when sync is not enabled or a store read fails.
#[tauri::command]
#[specta::specta]
pub async fn sync_repair_queue(app: AppHandle) -> Result<SyncStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        sync_service::repair_queue(&service).map_err(map_sync_error)?;
        Ok(SyncStatusDto::from(sync_service::status(&service)))
    })
    .await
}

/// Lists the account's server ledgers and whether this device has them.
///
/// # Errors
///
/// Returns [`CommandError`] before setup, when the request fails, or when the
/// catalog cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn sync_remote_ledgers(app: AppHandle) -> Result<Vec<RemoteLedgerDto>, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let transport = UreqTransport::new();
        sync_restore::remote_ledgers(&service, &transport)
            .map(|ledgers| ledgers.into_iter().map(RemoteLedgerDto::from).collect())
            .map_err(map_sync_error)
    })
    .await
}

/// Restores a ledger from the server on this device and selects it.
///
/// # Errors
///
/// Returns [`CommandError`] until another device authorizes this device, when
/// the ledger cannot be replayed, or for a network failure.
#[tauri::command]
#[specta::specta]
pub async fn sync_restore_ledger(
    app: AppHandle,
    request: SyncRestoreRequestDto,
) -> Result<LedgerSummaryDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mut service = state.lock()?;
        let transport = UreqTransport::new();
        sync_restore::restore(&mut service, &transport, &request.ledger_id)
            .map(LedgerSummaryDto::from)
            .map_err(map_sync_error)
    })
    .await
}

fn map_device_error(error: DeviceSettingsError) -> CommandError {
    let code = match error {
        DeviceSettingsError::Unreadable => ErrorCode::Unavailable,
        DeviceSettingsError::WriteFailed => ErrorCode::Internal,
    };
    CommandError::new(code, error.message_key())
}

fn lock_status(app: &AppHandle) -> Result<AppLockStatusDto, CommandError> {
    let state = app.state::<AppState>();
    let platform = app.state::<PlatformState>();
    let enabled = {
        let service = state.lock()?;
        DeviceSettings::load(service.data_dir())
            .map_err(map_device_error)?
            .app_lock_enabled
    };
    let available = platform
        .optional()
        .and_then(|bridge| bridge.biometric_available().ok())
        .unwrap_or(false);
    Ok(AppLockStatusDto {
        enabled,
        locked: state.is_locked(),
        available,
    })
}

/// Returns the platform features the interface may offer.
#[tauri::command]
#[specta::specta]
#[must_use]
pub fn platform_capabilities() -> PlatformCapabilitiesDto {
    PlatformCapabilitiesDto::current()
}

/// Returns the device preferences stored beside the ledger catalog.
///
/// # Errors
///
/// Returns [`CommandError`] when the settings file cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn device_settings(app: AppHandle) -> Result<DeviceSettingsDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        DeviceSettings::load(service.data_dir())
            .map(DeviceSettingsDto::from)
            .map_err(map_device_error)
    })
    .await
}

/// Stores the device preferences.
///
/// # Errors
///
/// Returns [`CommandError`] when the settings file cannot be written.
#[tauri::command]
#[specta::specta]
pub async fn device_settings_update(
    app: AppHandle,
    settings: DeviceSettingsDto,
) -> Result<DeviceSettingsDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let service = state.lock()?;
        let settings = DeviceSettings::from(settings);
        settings
            .save(service.data_dir())
            .map_err(map_device_error)?;
        Ok(DeviceSettingsDto::from(settings))
    })
    .await
}

/// Returns the application lock state.
///
/// # Errors
///
/// Returns [`CommandError`] when the state cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn app_lock_status(app: AppHandle) -> Result<AppLockStatusDto, CommandError> {
    blocking(move || lock_status(&app)).await
}

/// Engages the application lock, closing the open ledger and its key.
///
/// # Errors
///
/// Returns [`CommandError`] when the ledger service cannot be locked.
#[tauri::command]
#[specta::specta]
pub async fn app_lock_lock(app: AppHandle) -> Result<AppLockStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        state.lock_and_close()?;
        lock_status(&app)
    })
    .await
}

/// Prompts for biometrics or the device credential, then reopens the ledger.
///
/// # Errors
///
/// Returns [`CommandError`] when the prompt cannot be shown or the ledger
/// cannot be reopened.
#[tauri::command]
#[specta::specta]
pub async fn app_lock_unlock(
    app: AppHandle,
    title: String,
    subtitle: String,
) -> Result<UnlockResultDto, CommandError> {
    let prompt_app = app.clone();
    let outcome = blocking(move || {
        let platform = prompt_app.state::<PlatformState>();
        platform.bridge()?.authenticate(&title, &subtitle)
    })
    .await?;
    if outcome.authenticated {
        blocking(move || {
            let state = app.state::<AppState>();
            state.unlock_and_reopen()
        })
        .await?;
    }
    Ok(outcome)
}

/// Returns the notification preference and permission state.
///
/// # Errors
///
/// Returns [`CommandError`] when the state cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn notification_status(app: AppHandle) -> Result<NotificationStatusDto, CommandError> {
    blocking(move || {
        let state = app.state::<AppState>();
        let platform = app.state::<PlatformState>();
        let enabled = {
            let service = state.lock()?;
            DeviceSettings::load(service.data_dir())
                .map_err(map_device_error)?
                .notify_sync_failures
        };
        let bridge = platform.optional();
        let permission_granted = bridge
            .and_then(|bridge| bridge.notifications_granted().ok())
            .unwrap_or(false);
        Ok(NotificationStatusDto {
            enabled,
            permission_granted,
            available: bridge.is_some(),
        })
    })
    .await
}

/// Enables or disables sync-failure notifications.
///
/// # Errors
///
/// Returns [`CommandError`] when the platform has no notification bridge, the
/// permission is denied, or the settings cannot be written.
#[tauri::command]
#[specta::specta]
pub async fn notification_set_enabled(
    app: AppHandle,
    enabled: bool,
) -> Result<NotificationStatusDto, CommandError> {
    blocking(move || {
        let platform = app.state::<PlatformState>();
        if enabled && !platform.bridge()?.request_notification_permission()? {
            return Err(CommandError::new(
                ErrorCode::Forbidden,
                "errors.notifications_denied",
            ));
        }
        let state = app.state::<AppState>();
        let data_dir = {
            let service = state.lock()?;
            service.data_dir().to_path_buf()
        };
        let mut settings = DeviceSettings::load(&data_dir).map_err(map_device_error)?;
        settings.notify_sync_failures = enabled;
        settings.save(&data_dir).map_err(map_device_error)?;
        let permission_granted = platform
            .optional()
            .and_then(|bridge| bridge.notifications_granted().ok())
            .unwrap_or(false);
        Ok(NotificationStatusDto {
            enabled,
            permission_granted,
            available: platform.optional().is_some(),
        })
    })
    .await
}

/// Exports the open ledger and writes it through the platform save flow.
///
/// # Errors
///
/// Returns [`CommandError`] when the ledger is locked or closed, the export
/// cannot be produced, or the platform cannot save the file.
#[tauri::command]
#[specta::specta]
pub async fn ledger_export(app: AppHandle) -> Result<ExportResultDto, CommandError> {
    let export_app = app.clone();
    let (file_name, json) = blocking(move || {
        let state = export_app.state::<AppState>();
        let service = state.require_unlocked()?;
        let version = export_app.package_info().version.to_string();
        let file = export_active(&service, &version).map_err(map_ledger_error)?;
        Ok((file.file_name, file.json))
    })
    .await?;
    blocking(move || save_export(&app, &file_name, &json)).await
}

#[cfg(target_os = "android")]
fn save_export(
    app: &AppHandle,
    file_name: &str,
    content: &str,
) -> Result<ExportResultDto, CommandError> {
    let platform = app.state::<PlatformState>();
    platform.bridge()?.save_export(file_name, content)
}

#[cfg(not(target_os = "android"))]
fn save_export(
    app: &AppHandle,
    file_name: &str,
    content: &str,
) -> Result<ExportResultDto, CommandError> {
    use tauri_plugin_dialog::DialogExt;

    let Some(path) = app
        .dialog()
        .file()
        .set_file_name(file_name)
        .add_filter("JSON", &["json"])
        .blocking_save_file()
    else {
        return Ok(ExportResultDto {
            saved: false,
            file_name: file_name.to_string(),
            location: None,
        });
    };
    let path = path
        .into_path()
        .map_err(|_| CommandError::internal("errors.export_path"))?;
    std::fs::write(&path, content).map_err(|_| CommandError::internal("errors.export_write"))?;
    Ok(ExportResultDto {
        saved: true,
        file_name: file_name.to_string(),
        location: Some(path.display().to_string()),
    })
}
