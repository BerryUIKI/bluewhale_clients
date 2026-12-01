import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { QueryClient } from "@tanstack/react-query";
import type {
  ExchangeRateDto,
  ExchangeRateSetRequestDto,
  LedgerProfileDto,
  LedgerProfileUpdateRequestDto,
  LedgerSettingsDto,
  LedgerSettingsEntryDto,
  LedgerSettingsUpdateRequestDto,
} from "@bluewhale/ipc";
import { useIpc } from "./ipc-context";
import { ledgerKeys, useActiveLedgerProfile } from "./ledger-queries";

export const settingsKeys = {
  all: ["settings"] as const,
  forLedger: (ledgerId: string) => ["settings", ledgerId] as const,
};

/**
 * Loads the profile, settings, and exchange rates of the open ledger.
 *
 * The key carries the active ledger so switching reloads the page. The query
 * stays enabled without an active ledger so the page can report the missing
 * selection instead of loading forever.
 */
export function useSettings() {
  const ipc = useIpc();
  const profile = useActiveLedgerProfile();
  return useQuery<LedgerSettingsDto>({
    queryKey: settingsKeys.forLedger(profile.data?.id ?? "none"),
    queryFn: () => ipc.settingsLoad(),
  });
}

/** Invalidates the ledger selector and profile after a ledger change. */
function invalidateLedger(client: QueryClient) {
  void client.invalidateQueries({ queryKey: settingsKeys.all });
  void client.invalidateQueries({ queryKey: ledgerKeys.all });
}

/** Invalidates the converted reports after a currency, zone, or rate change. */
function invalidateReports(client: QueryClient) {
  void client.invalidateQueries({ queryKey: ["dashboard"] });
  void client.invalidateQueries({ queryKey: ["reports"] });
}

/** Renames the open ledger. */
export function useProfileUpdate() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<LedgerProfileDto, Error, LedgerProfileUpdateRequestDto>({
    mutationFn: (request) => ipc.settingsProfileUpdate(request),
    onSuccess: () => invalidateLedger(client),
  });
}

/** Changes the reporting currency and ledger time zone. */
export function useSettingsUpdate() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<LedgerSettingsEntryDto, Error, LedgerSettingsUpdateRequestDto>({
    mutationFn: (request) => ipc.settingsUpdate(request),
    onSuccess: () => {
      invalidateLedger(client);
      invalidateReports(client);
    },
  });
}

/** Records a manual exchange rate and refreshes the converted reports. */
export function useExchangeRateSet() {
  const ipc = useIpc();
  const client = useQueryClient();
  return useMutation<ExchangeRateDto, Error, ExchangeRateSetRequestDto>({
    mutationFn: (request) => ipc.exchangeRateSet(request),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: settingsKeys.all });
      invalidateReports(client);
    },
  });
}
