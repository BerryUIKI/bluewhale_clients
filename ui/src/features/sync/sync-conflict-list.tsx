import { useTranslation } from "react-i18next";
import type { SyncConflictDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import { useSyncResolveConflict } from "../../lib/sync-queries";

function formatInstant(value: string | null | undefined, locale: string): string {
  if (!value) {
    return "";
  }
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(date);
}

/** The conflict queue with the two resolution actions. */
export function SyncConflictList({ conflicts }: { conflicts: SyncConflictDto[] }) {
  const { t, i18n } = useTranslation();
  const resolve = useSyncResolveConflict();

  return (
    <section
      aria-labelledby="sync-conflicts-heading"
      className="rounded-lg border border-line bg-surface p-6"
    >
      <h2 id="sync-conflicts-heading" className="text-base font-semibold">
        {t("sync.conflictsTitle")}
      </h2>
      <p className="mt-1 text-sm text-muted">{t("sync.conflictsDescription")}</p>

      {resolve.isError ? (
        <p role="alert" className="mt-3 text-sm font-medium text-danger">
          {t(errorMessageKey(resolve.error))}
        </p>
      ) : null}

      {conflicts.length === 0 ? (
        <p className="mt-4 text-sm text-muted">{t("sync.conflictsEmpty")}</p>
      ) : (
        <ul className="mt-4 space-y-4">
          {conflicts.map((conflict) => {
            const resolved = conflict.resolution !== null;
            return (
              <li key={conflict.id} className="rounded-md border border-line p-4">
                <p className="font-medium">
                  {t(`sync.entities.${conflict.entityType}`)}
                  {conflict.entityLabel ? ` · ${conflict.entityLabel}` : null}
                </p>
                <p className="mt-1 text-xs text-muted">
                  {t("sync.conflictDetected")}: {formatInstant(conflict.detectedAt, i18n.language)}
                  {" · "}
                  {t("sync.conflictLocalRevision")}: {conflict.localRevision}
                  {" · "}
                  {t("sync.conflictRemoteBase")}: {conflict.remoteBaseRevision}
                </p>
                {resolved ? (
                  <p className="mt-2 text-sm">
                    {conflict.resolution === "local"
                      ? t("sync.resolutionLocal")
                      : t("sync.resolutionRemote")}
                    {conflict.resolvedAt
                      ? ` · ${formatInstant(conflict.resolvedAt, i18n.language)}`
                      : null}
                  </p>
                ) : (
                  <div className="mt-3 flex flex-wrap gap-2">
                    <button
                      type="button"
                      className="button button-secondary"
                      disabled={resolve.isPending}
                      onClick={() =>
                        resolve.mutate({ conflictId: conflict.id, resolution: "remote" })
                      }
                    >
                      {t("sync.keepRemote")}
                    </button>
                    <button
                      type="button"
                      className="button"
                      disabled={resolve.isPending}
                      onClick={() =>
                        resolve.mutate({ conflictId: conflict.id, resolution: "local" })
                      }
                    >
                      {t("sync.keepLocal")}
                    </button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}

      {conflicts.some((conflict) => conflict.resolution === "local") ? (
        <p role="status" className="mt-3 text-sm text-muted">
          {t("sync.localResolutionHint")}
        </p>
      ) : null}
    </section>
  );
}
