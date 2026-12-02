import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type {
  AppLockStatusDto,
  DeviceSettingsDto,
  ExportResultDto,
  NotificationStatusDto,
  PlatformCapabilitiesDto,
  UnlockResultDto,
} from "@bluewhale/ipc";
import { useIpc } from "./ipc-context";

export const platformKeys = {
  capabilities: ["platform", "capabilities"] as const,
  deviceSettings: ["platform", "device-settings"] as const,
  appLock: ["platform", "app-lock"] as const,
  notifications: ["platform", "notifications"] as const,
};

/** Returns the platform features this build offers. */
export function usePlatformCapabilities() {
  const ipc = useIpc();
  return useQuery<PlatformCapabilitiesDto>({
    queryKey: platformKeys.capabilities,
    queryFn: () => ipc.platformCapabilities(),
    staleTime: Number.POSITIVE_INFINITY,
  });
}

/** Returns the device preferences stored beside the ledger catalog. */
export function useDeviceSettings() {
  const ipc = useIpc();
  return useQuery<DeviceSettingsDto>({
    queryKey: platformKeys.deviceSettings,
    queryFn: () => ipc.deviceSettings(),
  });
}

/** Stores the device preferences. */
export function useDeviceSettingsUpdate() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<DeviceSettingsDto, Error, DeviceSettingsDto>({
    mutationFn: (settings) => ipc.deviceSettingsUpdate(settings),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: platformKeys.deviceSettings });
      void client.invalidateQueries({ queryKey: platformKeys.appLock });
      void client.invalidateQueries({ queryKey: platformKeys.notifications });
    },
  });
}

/** Returns the application lock state. */
export function useAppLockStatus() {
  const ipc = useIpc();
  return useQuery<AppLockStatusDto>({
    queryKey: platformKeys.appLock,
    queryFn: () => ipc.appLockStatus(),
    refetchOnWindowFocus: true,
    staleTime: 0,
  });
}

/** Closes the open ledger and engages the application lock. */
export function useAppLock() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<AppLockStatusDto, Error, void>({
    mutationFn: () => ipc.appLockLock(),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: platformKeys.appLock });
    },
  });
}

/** Prompts for authentication and reopens the ledger. */
export function useAppLockUnlock() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<UnlockResultDto, Error, { title: string; subtitle: string }>({
    mutationFn: (request) => ipc.appLockUnlock(request.title, request.subtitle),
    onSuccess: (result) => {
      if (result.authenticated) {
        // The ledger was closed and reopened: every query is stale.
        void client.invalidateQueries();
      }
      void client.invalidateQueries({ queryKey: platformKeys.appLock });
    },
  });
}

/** Returns the notification preference and permission state. */
export function useNotificationStatus() {
  const ipc = useIpc();
  return useQuery<NotificationStatusDto>({
    queryKey: platformKeys.notifications,
    queryFn: () => ipc.notificationStatus(),
    enabled: true,
  });
}

/** Enables or disables sync-failure notifications. */
export function useNotificationToggle() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<NotificationStatusDto, Error, boolean>({
    mutationFn: (enabled) => ipc.notificationSetEnabled(enabled),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: platformKeys.notifications });
    },
  });
}

/** Exports the open ledger through the platform save flow. */
export function useLedgerExport() {
  const ipc = useIpc();
  return useMutation<ExportResultDto, Error, void>({
    mutationFn: () => ipc.ledgerExport(),
  });
}
