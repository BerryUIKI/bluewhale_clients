import { useTranslation } from "react-i18next";
import { errorMessageKey } from "../../lib/errors";
import { useNotificationStatus, useNotificationToggle } from "../../lib/platform-queries";

/** Opt-in notifications for background sync failures. */
export function NotificationSection() {
  const { t } = useTranslation();
  const status = useNotificationStatus();
  const toggle = useNotificationToggle();
  const enabled = status.data?.enabled ?? false;

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.notifications")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.notificationsDescription")}</p>
      {status.data ? (
        <div className="mt-4 flex items-start gap-3">
          <input
            id="notify-sync-failures"
            type="checkbox"
            className="mt-1 size-4 accent-accent"
            checked={enabled}
            disabled={toggle.isPending}
            onChange={(event) => toggle.mutate(event.target.checked)}
          />
          <label htmlFor="notify-sync-failures" className="text-sm">
            {t("settings.notificationsLabel")}
          </label>
        </div>
      ) : null}
      {status.data && !status.data.permissionGranted ? (
        <p className="mt-2 text-sm text-muted">{t("settings.notificationsPermission")}</p>
      ) : null}
      {toggle.isError ? (
        <p role="alert" className="mt-2 text-sm font-medium text-danger">
          {t(errorMessageKey(toggle.error))}
        </p>
      ) : null}
    </fieldset>
  );
}
