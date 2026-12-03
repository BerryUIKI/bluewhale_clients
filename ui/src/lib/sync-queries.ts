import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type {
  LedgerSummaryDto,
  RemoteLedgerDto,
  SyncConflictDto,
  SyncConfigureRequestDto,
  SyncDeviceDto,
  SyncMagicLinkRequestDto,
  SyncOutcomeDto,
  SyncResolveRequestDto,
  SyncRevokeRequestDto,
  SyncStatusDto,
  SyncVerifyRequestDto,
} from "@bluewhale/ipc";
import { useEffect, useRef } from "react";
import { useIpc } from "./ipc-context";
import { useActiveLedgerProfile } from "./ledger-queries";

export const syncKeys = {
  all: ["sync"] as const,
  status: (ledgerId: string) => ["sync", "status", ledgerId] as const,
  conflicts: (ledgerId: string) => ["sync", "conflicts", ledgerId] as const,
  devices: ["sync", "devices"] as const,
  remoteLedgers: ["sync", "remote-ledgers"] as const,
};

/** Loads the sync state for the active ledger. */
export function useSyncStatus() {
  const ipc = useIpc();
  const profile = useActiveLedgerProfile();
  return useQuery<SyncStatusDto>({
    queryKey: syncKeys.status(profile.data?.id ?? "none"),
    queryFn: () => ipc.syncStatus(),
  });
}

/** Loads the conflicts of the active ledger. */
export function useSyncConflicts(enabled: boolean) {
  const ipc = useIpc();
  const profile = useActiveLedgerProfile();
  return useQuery<SyncConflictDto[]>({
    queryKey: syncKeys.conflicts(profile.data?.id ?? "none"),
    queryFn: () => ipc.syncConflicts(),
    enabled,
  });
}

/** Loads the account's devices when signed in. */
export function useSyncDevices(enabled: boolean) {
  const ipc = useIpc();
  return useQuery<SyncDeviceDto[]>({
    queryKey: syncKeys.devices,
    queryFn: () => ipc.syncDevices(),
    enabled,
  });
}

/**
 * After a sync, remote changes may have touched any part of the ledger, so
 * every query is refreshed.
 */
function useInvalidateAfterSync() {
  const client = useQueryClient();
  return () => {
    void client.invalidateQueries({ queryKey: syncKeys.all });
    void client.invalidateQueries();
  };
}

/** Stores the server address. */
export function useSyncConfigure() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, SyncConfigureRequestDto>({
    mutationFn: (request) => ipc.syncConfigure(request),
    onSuccess: invalidate,
  });
}

/** Requests a magic link. */
export function useSyncRequestMagicLink() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, SyncMagicLinkRequestDto>({
    mutationFn: (request) => ipc.syncRequestMagicLink(request),
    onSuccess: invalidate,
  });
}

/** Completes sign-in. */
export function useSyncVerify() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, SyncVerifyRequestDto>({
    mutationFn: (request) => ipc.syncVerify(request),
    onSuccess: invalidate,
  });
}

/** Signs out. */
export function useSyncSignOut() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, void>({
    mutationFn: () => ipc.syncSignOut(),
    onSuccess: invalidate,
  });
}

/** Enables sync for the open ledger. */
export function useSyncEnableLedger() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, void>({
    mutationFn: () => ipc.syncEnableLedger(),
    onSuccess: invalidate,
  });
}

/** Runs one sync. */
export function useSyncNow() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncOutcomeDto, Error, void>({
    mutationFn: () => ipc.syncNow(),
    onSuccess: invalidate,
  });
}

/** Resolves a conflict. */
export function useSyncResolveConflict() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncConflictDto[], Error, SyncResolveRequestDto>({
    mutationFn: (request) => ipc.syncResolveConflict(request),
    onSuccess: invalidate,
  });
}

/** Lists the account's ledgers on the sync server. */
export function useSyncRemoteLedgers(enabled: boolean) {
  const ipc = useIpc();
  return useQuery<RemoteLedgerDto[]>({
    queryKey: syncKeys.remoteLedgers,
    queryFn: () => ipc.syncRemoteLedgers(),
    enabled,
  });
}

/** Restores a ledger from the sync server and selects it. */
export function useSyncRestoreLedger() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<LedgerSummaryDto, Error, string>({
    mutationFn: (ledgerId) => ipc.syncRestoreLedger(ledgerId),
    // Wait for the refreshed catalog before the page navigates, so the shell
    // sees the restored ledger instead of the first-run setup.
    onSuccess: async () => {
      await Promise.all([
        client.invalidateQueries({ queryKey: syncKeys.all }),
        client.invalidateQueries(),
      ]);
    },
  });
}

/** Revokes a device. */
export function useSyncRevokeDevice() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, SyncRevokeRequestDto>({
    mutationFn: (request) => ipc.syncRevokeDevice(request),
    onSuccess: invalidate,
  });
}

/** Queues entities that were saved but never recorded. */
export function useSyncRepairQueue() {
  const ipc = useIpc();
  const invalidate = useInvalidateAfterSync();
  return useMutation<SyncStatusDto, Error, void>({
    mutationFn: () => ipc.syncRepairQueue(),
    onSuccess: invalidate,
  });
}

/**
 * Runs one background sync when the open ledger is enabled.
 *
 * Windows syncs on launch and on a manual action in version 1; the run is
 * silent and failures stay visible in the status card.
 */
export function useSyncOnOpen(): void {
  const ipc = useIpc();
  const client = useQueryClient();
  const status = useSyncStatus();
  const attempted = useRef<string | null>(null);
  const data = status.data;

  useEffect(() => {
    if (!data?.configured || !data.signedIn || !data.ledgerEnabled) {
      return;
    }
    const key = `${data.serverUrl ?? ""}|${data.email ?? ""}`;
    if (attempted.current === key) {
      return;
    }
    attempted.current = key;
    void ipc
      .syncNow()
      .then(() => {
        void client.invalidateQueries();
      })
      .catch(() => {
        // The failure is recorded in the sync state and shown on the page.
      });
  }, [client, data, ipc]);
}
