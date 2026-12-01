import * as AlertDialog from "@radix-ui/react-alert-dialog";
import { useEffect, useId, useState } from "react";
import { useTranslation } from "react-i18next";
import type { LedgerSettingsDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import { useSettingsUpdate } from "../../lib/settings-queries";
import { CURRENCIES, TIME_ZONES } from "../ledgers/options";

/** Changes the reporting currency and, with explicit confirmation, the time zone. */
export function LedgerCurrencySection({ settings }: { settings: LedgerSettingsDto }) {
  const { t } = useTranslation();
  const formId = useId();
  const update = useSettingsUpdate();
  const [currencyCode, setCurrencyCode] = useState(settings.reportingCurrency);
  const [timeZone, setTimeZone] = useState(settings.timeZoneIdentifier);
  const [confirming, setConfirming] = useState(false);

  useEffect(() => {
    setCurrencyCode(settings.reportingCurrency);
    setTimeZone(settings.timeZoneIdentifier);
  }, [settings.reportingCurrency, settings.timeZoneIdentifier]);

  const timeZoneOptions = TIME_ZONES.includes(
    settings.timeZoneIdentifier as (typeof TIME_ZONES)[number],
  )
    ? TIME_ZONES
    : [settings.timeZoneIdentifier, ...TIME_ZONES];
  const timeZoneChanged = timeZone !== settings.timeZoneIdentifier;
  const unchanged = currencyCode === settings.reportingCurrency && !timeZoneChanged;

  const save = (confirmTimeZoneChange: boolean) => {
    update.mutate(
      { currencyCode, timeZoneIdentifier: timeZone, confirmTimeZoneChange },
      { onSuccess: () => setConfirming(false) },
    );
  };

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.currency")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.currencyDescription")}</p>
      <form
        className="mt-4 space-y-4"
        onSubmit={(event) => {
          event.preventDefault();
          if (timeZoneChanged) {
            setConfirming(true);
          } else {
            save(false);
          }
        }}
      >
        <div className="grid gap-4 sm:grid-cols-2">
          <div>
            <label htmlFor={`${formId}-currency`} className="block text-sm font-medium">
              {t("settings.reportingCurrency")}
            </label>
            <select
              id={`${formId}-currency`}
              className="input mt-1"
              value={currencyCode}
              aria-describedby={`${formId}-currency-hint`}
              onChange={(event) => setCurrencyCode(event.target.value)}
            >
              {CURRENCIES.map((code) => (
                <option key={code} value={code}>
                  {code}
                </option>
              ))}
            </select>
            <p id={`${formId}-currency-hint`} className="mt-1 text-xs text-muted">
              {t("settings.reportingCurrencyHint")}
            </p>
          </div>

          <div>
            <label htmlFor={`${formId}-zone`} className="block text-sm font-medium">
              {t("settings.timeZone")}
            </label>
            <select
              id={`${formId}-zone`}
              className="input mt-1"
              value={timeZone}
              aria-describedby={`${formId}-zone-hint`}
              onChange={(event) => setTimeZone(event.target.value)}
            >
              {timeZoneOptions.map((identifier) => (
                <option key={identifier} value={identifier}>
                  {identifier}
                </option>
              ))}
            </select>
            <p id={`${formId}-zone-hint`} className="mt-1 text-xs text-muted">
              {t("settings.timeZoneHint")}
            </p>
          </div>
        </div>

        {update.isError ? (
          <div role="alert" className="rounded-md border border-danger/40 bg-danger/10 p-3 text-sm">
            <p className="font-medium text-danger">{t(errorMessageKey(update.error))}</p>
          </div>
        ) : null}
        {update.isSuccess && !update.isPending ? (
          <p role="status" className="text-sm text-muted">
            {t("settings.saved")}
          </p>
        ) : null}

        <div className="flex justify-end">
          <button type="submit" className="button" disabled={update.isPending || unchanged}>
            {update.isPending ? t("settings.saving") : t("settings.save")}
          </button>
        </div>
      </form>

      <AlertDialog.Root open={confirming} onOpenChange={setConfirming}>
        <AlertDialog.Portal>
          <AlertDialog.Overlay className="fixed inset-0 z-40 bg-black/40" />
          <AlertDialog.Content className="fixed top-1/2 left-1/2 z-50 w-[min(92vw,34rem)] -translate-x-1/2 -translate-y-1/2 rounded-lg border border-line bg-surface p-6 shadow-xl">
            <AlertDialog.Title className="text-lg font-semibold">
              {t("settings.timeZoneChangeTitle")}
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 text-sm text-muted">
              {t("settings.timeZoneChangeBody")}
            </AlertDialog.Description>
            <div className="mt-6 flex justify-end gap-3">
              <AlertDialog.Cancel asChild>
                <button type="button" className="button button-secondary">
                  {t("settings.timeZoneChangeCancel")}
                </button>
              </AlertDialog.Cancel>
              <AlertDialog.Action asChild>
                <button
                  type="button"
                  className="button"
                  disabled={update.isPending}
                  onClick={() => save(true)}
                >
                  {t("settings.timeZoneChangeConfirm")}
                </button>
              </AlertDialog.Action>
            </div>
          </AlertDialog.Content>
        </AlertDialog.Portal>
      </AlertDialog.Root>
    </fieldset>
  );
}
