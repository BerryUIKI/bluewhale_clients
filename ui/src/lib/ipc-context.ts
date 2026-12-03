import { createContext, useContext } from "react";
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
  CategoryRankingDto,
  CategoryRankingRequestDto,
  CategoryUpdateRequestDto,
  CounterpartyCreateRequestDto,
  CounterpartyDto,
  CounterpartyUpdateRequestDto,
  CreateLedgerRequestDto,
  DeviceSettingsDto,
  DashboardDto,
  DashboardRequestDto,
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
  RemoteLedgerDto,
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
  SyncDeviceDto,
  SyncMagicLinkRequestDto,
  SyncOutcomeDto,
  SyncResolveRequestDto,
  SyncRevokeRequestDto,
  SyncStatusDto,
  SyncVerifyRequestDto,
  UnlockResultDto,
} from "@bluewhale/ipc";

/** The subset of the IPC surface the interface depends on. */
export interface IpcClient {
  /** Returns build and platform information for this application. */
  appInfo(): Promise<AppInfo>;
  /** Returns the ledger selector data. */
  ledgerList(): Promise<LedgerListDto>;
  /** Creates a ledger and selects it. */
  ledgerCreate(request: CreateLedgerRequestDto): Promise<LedgerSummaryDto>;
  /** Opens and selects a ledger. */
  ledgerSwitch(ledgerId: string): Promise<LedgerSummaryDto>;
  /** Removes a ledger from this device without deleting its files. */
  ledgerRemove(ledgerId: string): Promise<RemovedLedgerDto>;
  /** Returns the profile of the open ledger, if any. */
  ledgerActiveProfile(): Promise<ActiveLedgerProfileDto | null>;
  /** Returns every master-data record of the open ledger. */
  masterData(): Promise<MasterDataDto>;
  /** Creates an account and its optional opening balance. */
  accountCreate(request: AccountCreateRequestDto): Promise<AccountDto>;
  /** Updates an account without changing its currency. */
  accountUpdate(request: AccountUpdateRequestDto): Promise<AccountDto>;
  /** Creates an account group. */
  accountGroupCreate(request: AccountGroupCreateRequestDto): Promise<AccountGroupDto>;
  /** Updates an account group. */
  accountGroupUpdate(request: AccountGroupUpdateRequestDto): Promise<AccountGroupDto>;
  /** Creates a category group. */
  categoryGroupCreate(request: CategoryGroupCreateRequestDto): Promise<CategoryGroupDto>;
  /** Updates a category group. */
  categoryGroupUpdate(request: CategoryGroupUpdateRequestDto): Promise<CategoryGroupDto>;
  /** Creates a leaf category. */
  categoryCreate(request: CategoryCreateRequestDto): Promise<CategoryDto>;
  /** Updates a leaf category. */
  categoryUpdate(request: CategoryUpdateRequestDto): Promise<CategoryDto>;
  /** Creates a tag. */
  tagCreate(request: TagCreateRequestDto): Promise<TagDto>;
  /** Updates a tag. */
  tagUpdate(request: TagUpdateRequestDto): Promise<TagDto>;
  /** Creates a counterparty. */
  counterpartyCreate(request: CounterpartyCreateRequestDto): Promise<CounterpartyDto>;
  /** Updates a counterparty. */
  counterpartyUpdate(request: CounterpartyUpdateRequestDto): Promise<CounterpartyDto>;
  /** Lists transactions matching the query. */
  transactionList(request: TransactionQueryRequestDto): Promise<TransactionListDto>;
  /** Returns one transaction. */
  transactionGet(transactionId: string): Promise<TransactionDto>;
  /** Creates a transaction. */
  transactionCreate(request: TransactionCreateRequestDto): Promise<TransactionDto>;
  /** Updates a transaction. */
  transactionUpdate(request: TransactionUpdateRequestDto): Promise<TransactionDto>;
  /** Soft-deletes a transaction. */
  transactionDelete(transactionId: string): Promise<TransactionDto>;
  /** Restores a soft-deleted transaction. */
  transactionRestore(transactionId: string): Promise<TransactionDto>;
  /** Loads the dashboard for a ledger month. */
  dashboardLoad(request: DashboardRequestDto): Promise<DashboardDto>;
  /** Loads the category ranking for a ledger month and kind. */
  reportCategoryRanking(request: CategoryRankingRequestDto): Promise<CategoryRankingDto>;
  /** Returns the profile, settings, and exchange rates of the open ledger. */
  settingsLoad(): Promise<LedgerSettingsDto>;
  /** Renames the open ledger. */
  settingsProfileUpdate(request: LedgerProfileUpdateRequestDto): Promise<LedgerProfileDto>;
  /** Changes the reporting currency and, with confirmation, the time zone. */
  settingsUpdate(request: LedgerSettingsUpdateRequestDto): Promise<LedgerSettingsEntryDto>;
  /** Records a manual exchange rate to the reporting currency. */
  exchangeRateSet(request: ExchangeRateSetRequestDto): Promise<ExchangeRateDto>;
  /** Returns the sync state of this device and the open ledger. */
  syncStatus(): Promise<SyncStatusDto>;
  /** Stores the sync server address for this device. */
  syncConfigure(request: SyncConfigureRequestDto): Promise<SyncStatusDto>;
  /** Requests a magic link for the configured server. */
  syncRequestMagicLink(request: SyncMagicLinkRequestDto): Promise<SyncStatusDto>;
  /** Completes sign-in with a pasted email link or token. */
  syncVerify(request: SyncVerifyRequestDto): Promise<SyncStatusDto>;
  /** Signs out and removes the stored session tokens. */
  syncSignOut(): Promise<SyncStatusDto>;
  /** Enables sync for the open ledger and syncs once. */
  syncEnableLedger(): Promise<SyncStatusDto>;
  /** Pushes local changes, pulls remote ones, and acknowledges the cursor. */
  syncNow(): Promise<SyncOutcomeDto>;
  /** Lists the conflicts of the open ledger. */
  syncConflicts(): Promise<SyncConflictDto[]>;
  /** Resolves a conflict and returns the refreshed queue. */
  syncResolveConflict(request: SyncResolveRequestDto): Promise<SyncConflictDto[]>;
  /** Lists the devices of the signed-in account. */
  syncDevices(): Promise<SyncDeviceDto[]>;
  /** Revokes a device. */
  syncRevokeDevice(request: SyncRevokeRequestDto): Promise<SyncStatusDto>;
  /** Lists the account's ledgers on the sync server. */
  syncRemoteLedgers(): Promise<RemoteLedgerDto[]>;
  /** Restores a ledger from the sync server on this device. */
  syncRestoreLedger(ledgerId: string): Promise<LedgerSummaryDto>;
  /** Queues entities that were saved locally but never recorded. */
  syncRepairQueue(): Promise<SyncStatusDto>;
  /** Returns the platform features this build offers. */
  platformCapabilities(): Promise<PlatformCapabilitiesDto>;
  /** Returns the device preferences stored beside the ledger catalog. */
  deviceSettings(): Promise<DeviceSettingsDto>;
  /** Stores the device preferences. */
  deviceSettingsUpdate(settings: DeviceSettingsDto): Promise<DeviceSettingsDto>;
  /** Returns the application lock state. */
  appLockStatus(): Promise<AppLockStatusDto>;
  /** Closes the open ledger and engages the application lock. */
  appLockLock(): Promise<AppLockStatusDto>;
  /** Prompts for authentication and reopens the ledger. */
  appLockUnlock(title: string, subtitle: string): Promise<UnlockResultDto>;
  /** Returns the notification preference and permission state. */
  notificationStatus(): Promise<NotificationStatusDto>;
  /** Enables or disables sync-failure notifications. */
  notificationSetEnabled(enabled: boolean): Promise<NotificationStatusDto>;
  /** Exports the open ledger through the platform save flow. */
  ledgerExport(): Promise<ExportResultDto>;
  /**
   * Subscribes to the native application-lock event.
   *
   * @returns A function that removes the listener.
   */
  onAppLocked(handler: () => void): () => void;
  /** Subscribes to the event emitted when the application returns to the foreground. */
  onAppResumed(handler: () => void): () => void;
}

/** The injection point for the IPC client. */
export const IpcContext = createContext<IpcClient | null>(null);

/** Returns the IPC client. */
export function useIpc(): IpcClient {
  const client = useContext(IpcContext);
  if (client === null) {
    throw new Error("IpcProvider is missing");
  }
  return client;
}
