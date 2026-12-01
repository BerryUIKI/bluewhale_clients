import { useTranslation } from "react-i18next";
import type { SyncStatusDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import {
  useSyncConflicts,
  useSyncEnableLedger,
  useSyncNow,
  useSyncRepairQueue,
  useSyncStatus,
} from "../../lib/sync-queries";
import { SyncAccountSection } from "./sync-account-section";
import { SyncConflictList } from "./sync-conflict-list";
import { SyncDeviceList } from "./sync-device-list";

function formatInstant(value: string | null | undefined, locale: string): string | null {
  if (!value) {
    return null;
  }
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(date);
}

function stateLabel(
  status: SyncStatusDto,
  syncing: boolean,
  t: ReturnType<typeof useTranslation>["t"],
): string {
  if (!status.configured) {
    return t("sync.statusNotConfigured");
  }
  if (!status.signedIn) {
    return t("sync.statusSignedOut");
  }
  if (!status.ledgerEnabled) {
    return t("sync.statusLedgerOff");
  }
  if (syncing) {
    return t("sync.statusSyncing");
  }
  if (status.lastError) {
    return t("sync.statusError");
  }
  return status.lastSyncAt ? t("sync.statusSynced") : t("sync.statusNeverSynced");
}

export function SyncPage() {
  const { t, i18n } = useTranslation();
  const status = useSyncStatus();
  const conflicts = useSyncConflicts(status.data?.ledgerEnabled ?? false);
  const enable = useSyncEnableLedger();
  const syncNow = useSyncNow();
  const repair = useSyncRepairQueue();

  return (
    <section className="mx-auto max-w-3xl space-y-6">
      <header className="space-y-1">
        <h1 className="text-2xl font-semibold tracking-tight">{t("sync.title")}</h1>
        <p className="text-muted">{t("sync.subtitle")}</p>
      </header>

      {status.isPending ? (
        <p role="status" className="text-sm text-muted">
          {t("sync.loading")}
        </p>
      ) : null}
      {status.isError ? (
        <div role="alert" className="rounded-md border border-danger/40 bg-danger/10 p-3 text-sm">
          <p className="font-medium text-danger">{t(errorMessageKey(status.error))}</p>
          <button
            type="button"
            className="button button-secondary mt-3"
            onClick={() => void status.refetch()}
          >
            {t("sync.retry")}
          </button>
        </div>
      ) : null}

      {status.data ? (
        <>
          <section
            aria-labelledby="sync-status-heading"
            className="rounded-lg border border-line bg-surface p-6"
          >
            <h2 id="sync-status-heading" className="text-base font-semibold">
              {t("sync.status")}
            </h2>
            <dl className="mt-4 grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
              <dt className="text-muted">{t("sync.state")}</dt>
              <dd aria-live="polite">{stateLabel(status.data, syncNow.isPending, t)}</dd>
              <dt className="text-muted">{t("sync.lastSync")}</dt>
              <dd>{formatInstant(status.data.lastSyncAt, i18n.language) ?? t("sync.never")}</dd>
              <dt className="text-muted">{t("sync.pending")}</dt>
              <dd>{status.data.pending}</dd>
              <dt className="text-muted">{t("sync.conflicts")}</dt>
              <dd>{status.data.conflicts}</dd>
            </dl>

            {status.data.lastError ? (
              <p role="alert" className="mt-3 text-sm font-medium text-danger">
                {t(status.data.lastError)}
              </p>
            ) : null}
            {syncNow.isError ? (
              <p role="alert" className="mt-3 text-sm font-medium text-danger">
                {t(errorMessageKey(syncNow.error))}
              </p>
            ) : null}
            {syncNow.isSuccess && !syncNow.isPending ? (
              <p role="status" className="mt-3 text-sm text-muted">
                {t("sync.syncedNow", {
                  pushed: syncNow.data.pushed,
                  pulled: syncNow.data.pulled,
                })}
              </p>
            ) : null}
            {repair.isSuccess && !repair.isPending ? (
              <p role="status" className="mt-3 text-sm text-muted">
                {t("sync.repaired")}
              </p>
            ) : null}

            <div className="mt-4 flex flex-wrap justify-end gap-2">
              {status.data.ledgerEnabled && status.data.lastError ? (
                <button
                  type="button"
                  className="button button-secondary"
                  disabled={repair.isPending}
                  onClick={() => repair.mutate()}
                >
                  {t("sync.repair")}
                </button>
              ) : null}
              <button
                type="button"
                className="button"
                disabled={syncNow.isPending || !status.data.signedIn || !status.data.ledgerEnabled}
                onClick={() => syncNow.mutate()}
              >
                {syncNow.isPending ? t("sync.syncing") : t("sync.syncNow")}
              </button>
            </div>
          </section>

          <SyncAccountSection status={status.data} />

          <section
            aria-labelledby="sync-ledger-heading"
            className="rounded-lg border border-line bg-surface p-6"
          >
            <h2 id="sync-ledger-heading" className="text-base font-semibold">
              {t("sync.ledgerTitle")}
            </h2>
            <p className="mt-1 text-sm text-muted">{t("sync.ledgerDescription")}</p>
            {status.data.ledgerEnabled ? (
              <p className="mt-3 text-sm">{t("sync.ledgerEnabled")}</p>
            ) : (
              <>
                <p className="mt-3 text-sm">{t("sync.ledgerDisabled")}</p>
                <div className="mt-4 flex justify-end">
                  <button
                    type="button"
                    className="button"
                    disabled={enable.isPending || !status.data.signedIn}
                    onClick={() => enable.mutate()}
                  >
                    {enable.isPending ? t("sync.enabling") : t("sync.ledgerEnable")}
                  </button>
                </div>
              </>
            )}
            {enable.isError ? (
              <p role="alert" className="mt-3 text-sm font-medium text-danger">
                {t(errorMessageKey(enable.error))}
              </p>
            ) : null}
          </section>

          {status.data.ledgerEnabled ? <SyncConflictList conflicts={conflicts.data ?? []} /> : null}

          {status.data.signedIn ? <SyncDeviceList enabled /> : null}
        </>
      ) : null}
    </section>
  );
}
