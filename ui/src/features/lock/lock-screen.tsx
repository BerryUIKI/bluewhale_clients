import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { AppLockStatusDto } from "@bluewhale/ipc";
import { BrandMark } from "../../components/brand-mark";
import { errorMessageKey } from "../../lib/errors";
import {
  useAppLockUnlock,
  useDeviceSettings,
  useDeviceSettingsUpdate,
} from "../../lib/platform-queries";

/** The full-screen lock shown while the ledger is closed by the app lock. */
export function LockScreen({ status }: { status: AppLockStatusDto }) {
  const { t } = useTranslation();
  const unlock = useAppLockUnlock();
  const settings = useDeviceSettings();
  const updateSettings = useDeviceSettingsUpdate();
  const unlockButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    unlockButton.current?.focus();
  }, []);

  const reason = unlock.data?.authenticated === false ? unlock.data.reason : null;
  const reasonKey =
    reason === "lockout"
      ? "lock.reasonLockout"
      : reason === "unavailable"
        ? "lock.reasonUnavailable"
        : reason === "error"
          ? "lock.reasonError"
          : reason === "canceled"
            ? "lock.reasonCanceled"
            : null;

  return (
    <section
      role="dialog"
      aria-modal="true"
      aria-labelledby="lock-title"
      className="flex min-h-screen items-center justify-center bg-canvas px-6"
    >
      <div className="w-full max-w-sm rounded-lg border border-line bg-surface p-8 text-center">
        <BrandMark className="mx-auto size-10 text-accent" />
        <h1 id="lock-title" className="mt-4 text-xl font-semibold">
          {t("lock.title")}
        </h1>
        <p className="mt-2 text-sm text-muted">{t("lock.description")}</p>

        {reasonKey ? (
          <p role="alert" className="mt-4 text-sm font-medium text-danger">
            {t(reasonKey)}
          </p>
        ) : null}
        {unlock.isError ? (
          <p role="alert" className="mt-4 text-sm font-medium text-danger">
            {t(errorMessageKey(unlock.error))}
          </p>
        ) : null}

        {status.available ? (
          <button
            ref={unlockButton}
            type="button"
            className="button mt-6 w-full"
            disabled={unlock.isPending}
            onClick={() =>
              unlock.mutate({ title: t("lock.promptTitle"), subtitle: t("lock.promptSubtitle") })
            }
          >
            {unlock.isPending ? t("lock.unlocking") : t("lock.unlock")}
          </button>
        ) : (
          <>
            <p role="alert" className="mt-4 text-sm text-muted">
              {t("lock.unavailable")}
            </p>
            <button
              ref={unlockButton}
              type="button"
              className="button button-secondary mt-6 w-full"
              disabled={!settings.data || updateSettings.isPending}
              onClick={() => {
                if (!settings.data) {
                  return;
                }
                updateSettings.mutate(
                  { ...settings.data, appLockEnabled: false },
                  { onSuccess: () => window.location.reload() },
                );
              }}
            >
              {t("lock.disableLock")}
            </button>
          </>
        )}
      </div>
    </section>
  );
}
