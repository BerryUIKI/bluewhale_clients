import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { commands } from "./bindings";
import type {
  AccountCreateRequestDto,
  AccountDto,
  AccountGroupCreateRequestDto,
  AccountGroupDto,
  AccountGroupUpdateRequestDto,
  AccountUpdateRequestDto,
  ActiveLedgerProfileDto,
  AppInfo,
  AppLockStatusDto,
  CategoryCreateRequestDto,
  CategoryDto,
  CategoryGroupCreateRequestDto,
  CategoryGroupDto,
  CategoryGroupUpdateRequestDto,
  CategoryUpdateRequestDto,
  CommandError,
  CommandErrorDetail,
  CounterpartyCreateRequestDto,
  CounterpartyDto,
  CounterpartyUpdateRequestDto,
  CreateLedgerRequestDto,
  DeviceSettingsDto,
  DashboardDto,
  DashboardRequestDto,
  CategoryRankingDto,
  CategoryRankingRequestDto,
  ErrorCode,
  ExchangeRateDto,
  ExchangeRateSetRequestDto,
  ExportResultDto,
  LedgerListDto,
  LedgerProfileDto,
  LedgerProfileUpdateRequestDto,
  LedgerSettingsDto,
  LedgerSettingsEntryDto,
  LedgerSettingsUpdateRequestDto,
  LedgerSummaryDto,
  MasterDataDto,
  NotificationStatusDto,
  PlatformCapabilitiesDto,
  RemovedLedgerDto,
  TagCreateRequestDto,
  TagDto,
  TagUpdateRequestDto,
  TransactionCreateRequestDto,
  TransactionDto,
  TransactionListDto,
  TransactionQueryRequestDto,
  TransactionUpdateRequestDto,
  SyncConfigureRequestDto,
  SyncConflictDto,
  RemoteLedgerDto,
  SyncDeviceDto,
  SyncMagicLinkRequestDto,
  SyncOutcomeDto,
  SyncResolveRequestDto,
  SyncRevokeRequestDto,
  SyncStatusDto,
  SyncVerifyRequestDto,
  UnlockResultDto,
} from "./bindings";

export type {
  AccountCreateRequestDto,
  AccountDto,
  AccountGroupCreateRequestDto,
  AccountGroupDto,
  AccountGroupUpdateRequestDto,
  AccountUpdateRequestDto,
  ActiveLedgerProfileDto,
  AppInfo,
  AppLockStatusDto,
  AssetTypeDto,
  CategoryCreateRequestDto,
  CategoryDto,
  CategoryGroupCreateRequestDto,
  CategoryGroupDto,
  CategoryGroupUpdateRequestDto,
  CategoryKindDto,
  CategoryUpdateRequestDto,
  CommandError,
  CommandErrorDetail,
  CounterpartyCreateRequestDto,
  CounterpartyDto,
  CounterpartyKindDto,
  CounterpartyUpdateRequestDto,
  CreateLedgerRequestDto,
  DeviceSettingsDto,
  DashboardDto,
  DashboardRequestDto,
  DayCashFlowDto,
  AccountBalanceDto,
  CategoryRankingDto,
  CategoryRankingRequestDto,
  CategoryRankingRowDto,
  MoneyDto,
  MissingRateDto,
  ErrorCode,
  ExchangeRateDto,
  ExchangeRateSetRequestDto,
  ExchangeRateSourceDto,
  ExportResultDto,
  LedgerListDto,
  LedgerProfileDto,
  LedgerProfileUpdateRequestDto,
  LedgerSettingsDto,
  LedgerSettingsEntryDto,
  LedgerSettingsUpdateRequestDto,
  LedgerStatusDto,
  LedgerSummaryDto,
  LedgerUnavailableDto,
  MasterDataDto,
  NotificationStatusDto,
  PlatformCapabilitiesDto,
  RemoteLedgerDto,
  RemovedLedgerDto,
  TagCreateRequestDto,
  TagDto,
  TagUpdateRequestDto,
  TransactionCreateRequestDto,
  TransactionDirectionDto,
  TransactionDto,
  TransactionKindDto,
  TransactionListDto,
  TransactionQueryRequestDto,
  TransactionScopeDto,
  TransactionUpdateRequestDto,
  SyncConfigureRequestDto,
  SyncConflictDto,
  SyncDeviceDto,
  SyncEntityTypeDto,
  SyncMagicLinkRequestDto,
  SyncOutcomeDto,
  SyncResolutionDto,
  SyncResolveRequestDto,
  SyncRevokeRequestDto,
  SyncStatusDto,
  SyncVerifyRequestDto,
  UnlockResultDto,
} from "./bindings";

/** The shape a command binding resolves to in result mode. */
export type CommandResult<T, E> = { status: "ok"; data: T } | { status: "error"; error: E };

/** A failed command with a stable code and a localization key. */
export class IpcError extends Error {
  readonly code: ErrorCode;
  readonly messageKey: string;
  readonly details: ReadonlyArray<CommandErrorDetail>;

  constructor(error: CommandError) {
    super(error.messageKey);
    this.name = "IpcError";
    this.code = error.code;
    this.messageKey = error.messageKey;
    this.details = error.details ?? [];
  }
}

/** Returns whether a value is an IPC command failure. */
export function isIpcError(value: unknown): value is IpcError {
  return value instanceof IpcError;
}

/** Unwraps a command result, throwing the typed error on failure. */
export function unwrapResult<T>(result: CommandResult<T, CommandError>): T {
  if (result.status === "ok") {
    return result.data;
  }
  throw new IpcError(result.error);
}

function normalizeError(error: unknown): IpcError {
  if (error instanceof IpcError) {
    return error;
  }
  // A framework failure means the command never ran. Outside the desktop
  // shell that is the expected state; inside it, it is an internal fault.
  if (!isTauri()) {
    return new IpcError({
      code: "unavailable",
      messageKey: "errors.unavailable",
      details: null,
    });
  }
  return new IpcError({ code: "internal", messageKey: "errors.internal", details: null });
}

async function call<T>(operation: () => Promise<CommandResult<T, CommandError>>): Promise<T> {
  try {
    return unwrapResult(await operation());
  } catch (error) {
    throw normalizeError(error);
  }
}

/** Returns build and platform information for this application. */
export function appInfo(): Promise<AppInfo> {
  return call(() => commands.appInfo());
}

/** Returns the ledger selector data. */
export function ledgerList(): Promise<LedgerListDto> {
  return call(() => commands.ledgerList());
}

/** Creates a ledger, initializes its database, and selects it. */
export function ledgerCreate(request: CreateLedgerRequestDto): Promise<LedgerSummaryDto> {
  return call(() => commands.ledgerCreate(request));
}

/** Opens and selects a ledger. */
export function ledgerSwitch(ledgerId: string): Promise<LedgerSummaryDto> {
  return call(() => commands.ledgerSwitch(ledgerId));
}

/** Removes a ledger from this device without deleting its files. */
export function ledgerRemove(ledgerId: string): Promise<RemovedLedgerDto> {
  return call(() => commands.ledgerRemove(ledgerId));
}

/** Returns the profile of the open ledger, if any. */
export function ledgerActiveProfile(): Promise<ActiveLedgerProfileDto | null> {
  return call(() => commands.ledgerActiveProfile());
}

/** Returns every master-data record of the open ledger. */
export function masterData(): Promise<MasterDataDto> {
  return call(() => commands.masterData());
}

/** Creates an account and its optional opening balance. */
export function accountCreate(request: AccountCreateRequestDto): Promise<AccountDto> {
  return call(() => commands.accountCreate(request));
}

/** Updates an account without changing its currency. */
export function accountUpdate(request: AccountUpdateRequestDto): Promise<AccountDto> {
  return call(() => commands.accountUpdate(request));
}

/** Creates an account group. */
export function accountGroupCreate(
  request: AccountGroupCreateRequestDto,
): Promise<AccountGroupDto> {
  return call(() => commands.accountGroupCreate(request));
}

/** Updates an account group. */
export function accountGroupUpdate(
  request: AccountGroupUpdateRequestDto,
): Promise<AccountGroupDto> {
  return call(() => commands.accountGroupUpdate(request));
}

/** Creates a category group. */
export function categoryGroupCreate(
  request: CategoryGroupCreateRequestDto,
): Promise<CategoryGroupDto> {
  return call(() => commands.categoryGroupCreate(request));
}

/** Updates a category group. */
export function categoryGroupUpdate(
  request: CategoryGroupUpdateRequestDto,
): Promise<CategoryGroupDto> {
  return call(() => commands.categoryGroupUpdate(request));
}

/** Creates a leaf category. */
export function categoryCreate(request: CategoryCreateRequestDto): Promise<CategoryDto> {
  return call(() => commands.categoryCreate(request));
}

/** Updates a leaf category. */
export function categoryUpdate(request: CategoryUpdateRequestDto): Promise<CategoryDto> {
  return call(() => commands.categoryUpdate(request));
}

/** Creates a tag. */
export function tagCreate(request: TagCreateRequestDto): Promise<TagDto> {
  return call(() => commands.tagCreate(request));
}

/** Updates a tag. */
export function tagUpdate(request: TagUpdateRequestDto): Promise<TagDto> {
  return call(() => commands.tagUpdate(request));
}

/** Creates a counterparty. */
export function counterpartyCreate(
  request: CounterpartyCreateRequestDto,
): Promise<CounterpartyDto> {
  return call(() => commands.counterpartyCreate(request));
}

/** Updates a counterparty. */
export function counterpartyUpdate(
  request: CounterpartyUpdateRequestDto,
): Promise<CounterpartyDto> {
  return call(() => commands.counterpartyUpdate(request));
}

/** Lists transactions matching the query. */
export function transactionList(request: TransactionQueryRequestDto): Promise<TransactionListDto> {
  return call(() => commands.transactionList(request));
}

/** Returns one transaction. */
export function transactionGet(transactionId: string): Promise<TransactionDto> {
  return call(() => commands.transactionGet(transactionId));
}

/** Creates a transaction. */
export function transactionCreate(request: TransactionCreateRequestDto): Promise<TransactionDto> {
  return call(() => commands.transactionCreate(request));
}

/** Updates a transaction. */
export function transactionUpdate(request: TransactionUpdateRequestDto): Promise<TransactionDto> {
  return call(() => commands.transactionUpdate(request));
}

/** Soft-deletes a transaction. */
export function transactionDelete(transactionId: string): Promise<TransactionDto> {
  return call(() => commands.transactionDelete(transactionId));
}

/** Restores a soft-deleted transaction. */
export function transactionRestore(transactionId: string): Promise<TransactionDto> {
  return call(() => commands.transactionRestore(transactionId));
}

/** Loads the dashboard for a ledger month. */
export function dashboardLoad(request: DashboardRequestDto): Promise<DashboardDto> {
  return call(() => commands.dashboardLoad(request));
}

/** Loads the category ranking for a ledger month and kind. */
export function reportCategoryRanking(
  request: CategoryRankingRequestDto,
): Promise<CategoryRankingDto> {
  return call(() => commands.reportCategoryRanking(request));
}

/** Returns the profile, settings, and exchange rates of the open ledger. */
export function settingsLoad(): Promise<LedgerSettingsDto> {
  return call(() => commands.settingsLoad());
}

/** Renames the open ledger. */
export function settingsProfileUpdate(
  request: LedgerProfileUpdateRequestDto,
): Promise<LedgerProfileDto> {
  return call(() => commands.settingsProfileUpdate(request));
}

/** Changes the reporting currency and, with confirmation, the time zone. */
export function settingsUpdate(
  request: LedgerSettingsUpdateRequestDto,
): Promise<LedgerSettingsEntryDto> {
  return call(() => commands.settingsUpdate(request));
}

/** Records a manual exchange rate to the reporting currency. */
export function exchangeRateSet(request: ExchangeRateSetRequestDto): Promise<ExchangeRateDto> {
  return call(() => commands.exchangeRateSet(request));
}

/** Returns the sync state of this device and the open ledger. */
export function syncStatus(): Promise<SyncStatusDto> {
  return call(() => commands.syncStatus());
}

/** Stores the sync server address for this device. */
export function syncConfigure(request: SyncConfigureRequestDto): Promise<SyncStatusDto> {
  return call(() => commands.syncConfigure(request));
}

/** Requests a magic link for the configured server. */
export function syncRequestMagicLink(request: SyncMagicLinkRequestDto): Promise<SyncStatusDto> {
  return call(() => commands.syncRequestMagicLink(request));
}

/** Completes sign-in with a pasted email link or token. */
export function syncVerify(request: SyncVerifyRequestDto): Promise<SyncStatusDto> {
  return call(() => commands.syncVerify(request));
}

/** Signs out and removes the stored session tokens. */
export function syncSignOut(): Promise<SyncStatusDto> {
  return call(() => commands.syncSignOut());
}

/** Enables sync for the open ledger and syncs once. */
export function syncEnableLedger(): Promise<SyncStatusDto> {
  return call(() => commands.syncEnableLedger());
}

/** Pushes local changes, pulls remote ones, and acknowledges the cursor. */
export function syncNow(): Promise<SyncOutcomeDto> {
  return call(() => commands.syncNow());
}

/** Lists the conflicts of the open ledger. */
export function syncConflicts(): Promise<SyncConflictDto[]> {
  return call(() => commands.syncConflicts());
}

/** Resolves a conflict and returns the refreshed queue. */
export function syncResolveConflict(request: SyncResolveRequestDto): Promise<SyncConflictDto[]> {
  return call(() => commands.syncResolveConflict(request));
}

/** Lists the devices of the signed-in account. */
export function syncDevices(): Promise<SyncDeviceDto[]> {
  return call(() => commands.syncDevices());
}

/** Revokes a device. */
export function syncRevokeDevice(request: SyncRevokeRequestDto): Promise<SyncStatusDto> {
  return call(() => commands.syncRevokeDevice(request));
}

/** Lists the account's ledgers on the sync server. */
export function syncRemoteLedgers(): Promise<RemoteLedgerDto[]> {
  return call(() => commands.syncRemoteLedgers());
}

/** Restores a ledger from the sync server on this device. */
export function syncRestoreLedger(ledgerId: string): Promise<LedgerSummaryDto> {
  return call(() => commands.syncRestoreLedger({ ledgerId }));
}

/** Queues entities that were saved locally but never recorded. */
export function syncRepairQueue(): Promise<SyncStatusDto> {
  return call(() => commands.syncRepairQueue());
}

/** Returns the platform features this build offers. */
export function platformCapabilities(): Promise<PlatformCapabilitiesDto> {
  // The command cannot fail, so the binding returns the value directly.
  return commands.platformCapabilities();
}

/** Returns the device preferences stored beside the ledger catalog. */
export function deviceSettings(): Promise<DeviceSettingsDto> {
  return call(() => commands.deviceSettings());
}

/** Stores the device preferences. */
export function deviceSettingsUpdate(settings: DeviceSettingsDto): Promise<DeviceSettingsDto> {
  return call(() => commands.deviceSettingsUpdate(settings));
}

/** Returns the application lock state. */
export function appLockStatus(): Promise<AppLockStatusDto> {
  return call(() => commands.appLockStatus());
}

/** Closes the open ledger and engages the application lock. */
export function appLockLock(): Promise<AppLockStatusDto> {
  return call(() => commands.appLockLock());
}

/** Prompts for authentication and reopens the ledger. */
export function appLockUnlock(title: string, subtitle: string): Promise<UnlockResultDto> {
  return call(() => commands.appLockUnlock(title, subtitle));
}

/** Returns the notification preference and permission state. */
export function notificationStatus(): Promise<NotificationStatusDto> {
  return call(() => commands.notificationStatus());
}

/** Enables or disables sync-failure notifications. */
export function notificationSetEnabled(enabled: boolean): Promise<NotificationStatusDto> {
  return call(() => commands.notificationSetEnabled(enabled));
}

/** Exports the open ledger through the platform save flow. */
export function ledgerExport(): Promise<ExportResultDto> {
  return call(() => commands.ledgerExport());
}

/**
 * Subscribes to an event the native side emits. Returns an unsubscribe
 * function; outside Tauri it does nothing.
 */
function onNativeEvent(name: string, handler: () => void): () => void {
  if (!isTauri()) {
    return () => {};
  }
  let unlisten: UnlistenFn | null = null;
  let cancelled = false;
  void listen(name, () => handler()).then((stop) => {
    if (cancelled) {
      stop();
    } else {
      unlisten = stop;
    }
  });
  return () => {
    cancelled = true;
    unlisten?.();
  };
}

/**
 * Subscribes to the event the native side emits when the application lock is
 * engaged. Returns an unsubscribe function; outside Tauri it does nothing.
 */
export function onAppLocked(handler: () => void): () => void {
  return onNativeEvent("app-locked", handler);
}

/**
 * Subscribes to the event the native side emits when the application returns
 * to the foreground. Returns an unsubscribe function; outside Tauri it does
 * nothing.
 */
export function onAppResumed(handler: () => void): () => void {
  return onNativeEvent("app-resumed", handler);
}
