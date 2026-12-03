import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router-dom";
import { errorMessageKey } from "../../lib/errors";
import { useSyncRemoteLedgers, useSyncRestoreLedger, useSyncStatus } from "../../lib/sync-queries";
import { SyncAccountSection } from "./sync-account-section";

/**
 * Restores a ledger another device already syncs.
 *
 * The server stores no display names, so the list identifies ledgers by a
 * short suffix of the identity and the operation count. A device that has not
 * been authorized yet sees a retry hint until an existing device syncs.
 */
export function RestorePage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const status = useSyncStatus();
  const signedIn = Boolean(status.data?.signedIn);
  const remote = useSyncRemoteLedgers(signedIn);
  const restore = useSyncRestoreLedger();
  const pendingAuthorization =
    restore.error !== null && errorMessageKey(restore.error) === "errors.sync_enrollment_pending";

  return (
    <section className="mx-auto max-w-3xl space-y-6">
      <header className="space-y-1">
        <h1 className="text-2xl font-semibold tracking-tight">{t("sync.restoreTitle")}</h1>
        <p className="text-muted">{t("sync.restoreSubtitle")}</p>
      </header>

      {status.isError ? (
        <p role="alert" className="rounded-md border border-danger/40 bg-danger/10 p-3 text-sm">
          {t(errorMessageKey(status.error))}
        </p>
      ) : null}
      {status.data ? <SyncAccountSection status={status.data} /> : null}

      {signedIn ? (
        <section
          aria-labelledby="restore-list-heading"
          className="rounded-lg border border-line bg-surface p-6"
        >
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div>
              <h2 id="restore-list-heading" className="text-base font-semibold">
                {t("sync.restoreRemoteTitle")}
              </h2>
              <p className="mt-1 text-sm text-muted">{t("sync.restoreRemoteDescription")}</p>
            </div>
            <button
              type="button"
              className="button button-secondary"
              disabled={remote.isFetching}
              onClick={() => void remote.refetch()}
            >
              {remote.isFetching ? t("sync.restoreRefreshing") : t("sync.restoreRefresh")}
            </button>
          </div>

          {remote.isPending ? (
            <p role="status" className="mt-4 text-sm text-muted">
              {t("sync.restoreLoading")}
            </p>
          ) : null}
          {remote.isError ? (
            <p role="alert" className="mt-4 text-sm font-medium text-danger">
              {t(errorMessageKey(remote.error))}
            </p>
          ) : null}
          {remote.data && remote.data.length === 0 ? (
            <p role="status" className="mt-4 text-sm text-muted">
              {t("sync.restoreEmpty")}
            </p>
          ) : null}

          {remote.data && remote.data.length > 0 ? (
            <ul className="mt-4 space-y-3">
              {remote.data.map((ledger) => (
                <li
                  key={ledger.ledgerId}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-line p-4"
                >
                  <div>
                    <p className="font-medium">
                      {t("sync.restoreLedgerLabel", { id: ledger.ledgerId.slice(-8) })}
                    </p>
                    <p className="mt-1 text-xs text-muted">
                      {t("sync.restoreOperations", { count: Number(ledger.latestSeq) })}
                    </p>
                  </div>
                  {ledger.local ? (
                    <p className="text-sm text-muted">{t("sync.restoreAlreadyLocal")}</p>
                  ) : (
                    <button
                      type="button"
                      className="button"
                      disabled={restore.isPending}
                      onClick={() =>
                        restore.mutate(ledger.ledgerId, {
                          onSuccess: () => navigate("/", { replace: true }),
                        })
                      }
                    >
                      {restore.isPending && restore.variables === ledger.ledgerId
                        ? t("sync.restoring")
                        : t("sync.restoreAction")}
                    </button>
                  )}
                </li>
              ))}
            </ul>
          ) : null}

          {restore.isError ? (
            <div
              role="alert"
              className="mt-4 rounded-md border border-danger/40 bg-danger/10 p-3 text-sm"
            >
              <p className="font-medium text-danger">{t(errorMessageKey(restore.error))}</p>
              {pendingAuthorization ? (
                <>
                  <p className="mt-2 text-muted">{t("sync.restorePendingHint")}</p>
                  <button
                    type="button"
                    className="button button-secondary mt-3"
                    disabled={restore.isPending}
                    onClick={() => {
                      if (restore.variables) {
                        restore.mutate(restore.variables);
                      } else {
                        void remote.refetch();
                      }
                    }}
                  >
                    {t("sync.restoreRetry")}
                  </button>
                </>
              ) : null}
            </div>
          ) : null}
        </section>
      ) : null}
    </section>
  );
}
