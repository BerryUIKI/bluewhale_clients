import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { SyncDeviceDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import { useSyncDevices, useSyncRevokeDevice } from "../../lib/sync-queries";

function formatInstant(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return new Intl.DateTimeFormat(undefined, { dateStyle: "medium" }).format(date);
}

/** The account's devices with a revoke confirmation. */
export function SyncDeviceList({ enabled }: { enabled: boolean }) {
  const { t } = useTranslation();
  const devices = useSyncDevices(enabled);
  const revoke = useSyncRevokeDevice();
  const [confirming, setConfirming] = useState<SyncDeviceDto | null>(null);

  return (
    <section
      aria-labelledby="sync-devices-heading"
      className="rounded-lg border border-line bg-surface p-6"
    >
      <h2 id="sync-devices-heading" className="text-base font-semibold">
        {t("sync.devicesTitle")}
      </h2>
      <p className="mt-1 text-sm text-muted">{t("sync.devicesDescription")}</p>

      {devices.isPending ? <p className="mt-4 text-sm text-muted">{t("sync.loading")}</p> : null}
      {devices.isError ? (
        <p role="alert" className="mt-4 text-sm font-medium text-danger">
          {t(errorMessageKey(devices.error))}
        </p>
      ) : null}
      {revoke.isError ? (
        <p role="alert" className="mt-3 text-sm font-medium text-danger">
          {t(errorMessageKey(revoke.error))}
        </p>
      ) : null}

      {devices.data && devices.data.length === 0 ? (
        <p className="mt-4 text-sm text-muted">{t("sync.devicesEmpty")}</p>
      ) : null}

      {devices.data && devices.data.length > 0 ? (
        <ul className="mt-4 space-y-3">
          {devices.data.map((device) => (
            <li
              key={device.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-line p-4"
            >
              <div>
                <p className="font-medium">
                  {device.name}
                  {device.isCurrent ? (
                    <span className="ml-2 text-xs text-muted">({t("sync.deviceCurrent")})</span>
                  ) : null}
                  {device.revoked ? (
                    <span className="ml-2 text-xs text-muted">({t("sync.deviceRevoked")})</span>
                  ) : null}
                </p>
                <p className="mt-1 text-xs text-muted">
                  {device.platform} · {t("sync.deviceRegistered")}{" "}
                  {formatInstant(device.registeredAt)}
                </p>
              </div>
              {device.revoked ? null : (
                <button
                  type="button"
                  className="button button-secondary"
                  onClick={() => setConfirming(device)}
                >
                  {t("sync.deviceRevoke")}
                </button>
              )}
            </li>
          ))}
        </ul>
      ) : null}

      <p className="mt-4 text-xs text-muted">{t("sync.deviceNote")}</p>

      <AlertDialog.Root
        open={confirming !== null}
        onOpenChange={(open) => {
          if (!open) {
            setConfirming(null);
          }
        }}
      >
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/40" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 z-50 w-[min(92vw,34rem)] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-line bg-surface p-6 shadow-xl">
            <AlertDialog.Title className="text-lg font-semibold">
              {t("sync.deviceRevokeTitle")}
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-sm text-muted">
              {confirming?.isCurrent ? t("sync.deviceRevokeSelfBody") : t("sync.deviceRevokeBody")}
            </AlertDialog.Description>
            <div className="mt-6 flex justify-end gap-3">
              <AlertDialog.Cancel asChild>
                <button type="button" className="button button-secondary">
                  {t("sync.deviceRevokeCancel")}
                </button>
              </AlertDialog.Cancel>
              <AlertDialog.Action asChild>
                <button
                  type="button"
                  className="button"
                  disabled={revoke.isPending}
                  onClick={() => {
                    if (confirming) {
                      revoke.mutate({ deviceId: confirming.id });
                    }
                    setConfirming(null);
                  }}
                >
                  {t("sync.deviceRevokeConfirm")}
                </button>
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </section>
  );
}
