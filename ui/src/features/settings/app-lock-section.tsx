import { useTranslation } from "react-i18next";
import { errorMessageKey } from "../../lib/errors";
import {
  useAppLockStatus,
  useDeviceSettings,
  useDeviceSettingsUpdate,
} from "../../lib/platform-queries";

const graceOptions = [0, 30, 60, 300] as const;

function graceLabelKey(seconds: number): string {
  switch (seconds) {
    case 30:
      return "settings.appLockGrace30";
    case 60:
      return "settings.appLockGrace60";
    case 300:
      return "settings.appLockGrace300";
    default:
      return "settings.appLockGraceImmediately";
  }
}

/** The opt-in application lock. */
export function AppLockSection() {
  const { t } = useTranslation();
  const status = useAppLockStatus();
  const settings = useDeviceSettings();
  const update = useDeviceSettingsUpdate();
  const available = status.data?.available ?? false;
  const enabled = status.data?.enabled ?? false;
  const configuredGrace = settings.data?.appLockGraceSeconds ?? 0;
  const grace = graceOptions.some((option) => option === configuredGrace) ? configuredGrace : 0;

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.appLock")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.appLockDescription")}</p>
      <div className="mt-4 flex items-start gap-3">
        <input
          id="app-lock"
          type="checkbox"
          className="mt-1 size-4 accent-accent"
          checked={enabled}
          disabled={!available || !settings.data || update.isPending}
          onChange={(event) => {
            if (!settings.data) {
              return;
            }
            update.mutate({ ...settings.data, appLockEnabled: event.target.checked });
          }}
        />
        <label htmlFor="app-lock" className="text-sm">
          {t("settings.appLockLabel")}
        </label>
      </div>
      {enabled && settings.data ? (
        <div className="mt-4 space-y-1">
          <label htmlFor="app-lock-grace" className="block text-sm font-medium">
            {t("settings.appLockGrace")}
          </label>
          <select
            id="app-lock-grace"
            className="input"
            value={grace}
            disabled={!available || update.isPending}
            onChange={(event) => {
              update.mutate({
                ...settings.data,
                appLockGraceSeconds: Number(event.target.value),
              });
            }}
          >
            {graceOptions.map((seconds) => (
              <option key={seconds} value={seconds}>
                {t(graceLabelKey(seconds))}
              </option>
            ))}
          </select>
          <p className="text-xs text-muted">{t("settings.appLockGraceHint")}</p>
        </div>
      ) : null}
      {!available ? (
        <p className="mt-2 text-sm text-muted">{t("settings.appLockUnavailable")}</p>
      ) : null}
      {update.isError ? (
        <p role="alert" className="mt-2 text-sm font-medium text-danger">
          {t(errorMessageKey(update.error))}
        </p>
      ) : null}
    </fieldset>
  );
}
