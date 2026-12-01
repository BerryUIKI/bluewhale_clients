import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useMemo, useState } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import type { LedgerSettingsDto } from "@bluewhale/ipc";
import { ledgerToday } from "../../lib/dates";
import { useExchangeRateSet } from "../../lib/settings-queries";
import { FormError, SelectField, TextField } from "../master-data/shared";

const rateSchema = z.object({
  sourceCurrency: z.string().min(1, "settings.rateSourceRequired"),
  quoteText: z
    .string()
    .trim()
    .min(1, "settings.rateQuoteRequired")
    .regex(/^\d+(\.\d{1,9})?$/, "settings.rateQuoteInvalid"),
  effectiveOn: z.string().min(1, "settings.rateDateRequired"),
});

type RateValues = z.infer<typeof rateSchema>;

/** Lists the exchange rates and records new manual ones. */
export function ExchangeRateSection({ settings }: { settings: LedgerSettingsDto }) {
  const { t } = useTranslation();
  const formId = useId();
  const resolver = useMemo(() => zodResolver(rateSchema), []);
  const save = useExchangeRateSet();
  const [showReplaced, setShowReplaced] = useState(false);

  const candidates = settings.accountCurrencies.filter(
    (code) => code !== settings.reportingCurrency,
  );
  const rows = settings.exchangeRates.filter((rate) => showReplaced || !rate.isSuperseded);

  const { register, handleSubmit, reset, formState } = useForm<RateValues>({
    resolver,
    defaultValues: {
      sourceCurrency: candidates[0] ?? "",
      quoteText: "",
      effectiveOn: ledgerToday(settings.timeZoneIdentifier),
    },
  });

  const submit = (values: RateValues) => {
    save.mutate(values, {
      onSuccess: () => reset({ ...values, quoteText: "" }),
    });
  };

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.exchangeRates")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.exchangeRatesDescription")}</p>

      {rows.length === 0 ? (
        <p className="mt-4 text-sm text-muted">{t("settings.rateEmpty")}</p>
      ) : (
        <>
          <div className="mt-4">
            <label className="flex items-center gap-2 text-sm text-muted">
              <input
                type="checkbox"
                checked={showReplaced}
                onChange={(event) => setShowReplaced(event.target.checked)}
              />
              {t("settings.rateShowReplaced")}
            </label>
          </div>
          <div className="mt-2 overflow-x-auto">
            <table className="w-full text-sm">
              <caption className="sr-only">{t("settings.exchangeRates")}</caption>
              <thead>
                <tr className="border-b border-line text-left">
                  <th scope="col" className="py-2 pr-4 font-medium">
                    {t("settings.rateDate")}
                  </th>
                  <th scope="col" className="py-2 pr-4 font-medium">
                    {t("settings.ratePair")}
                  </th>
                  <th scope="col" className="py-2 pr-4 text-right font-medium">
                    {t("settings.rateQuote")}
                  </th>
                  <th scope="col" className="py-2 font-medium">
                    {t("settings.rateOrigin")}
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((rate, index) => (
                  <tr key={`${rate.sourceCurrency}-${rate.effectiveOn}-${index}`}>
                    <td className="py-2 pr-4 font-mono">{rate.effectiveOn}</td>
                    <td className="py-2 pr-4">
                      {rate.sourceCurrency} → {rate.reportingCurrency}
                    </td>
                    <td className="py-2 pr-4 text-right font-mono">{rate.quoteText}</td>
                    <td className="py-2">
                      {rate.source === "manual"
                        ? t("settings.rateManual")
                        : t("settings.rateReference")}
                      {rate.isSuperseded ? (
                        <span className="text-muted"> · {t("settings.rateReplaced")}</span>
                      ) : null}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}

      {candidates.length === 0 ? (
        <p className="mt-4 text-sm text-muted">{t("settings.rateNoCurrencies")}</p>
      ) : (
        <form className="mt-6 space-y-4" onSubmit={handleSubmit(submit)} noValidate>
          <div className="grid gap-4 sm:grid-cols-3">
            <SelectField
              id={`${formId}-source`}
              label={t("settings.rateSource")}
              error={formState.errors.sourceCurrency?.message}
              {...register("sourceCurrency")}
            >
              {candidates.map((code) => (
                <option key={code} value={code}>
                  {code}
                </option>
              ))}
            </SelectField>
            <TextField
              id={`${formId}-quote`}
              label={t("settings.rateQuote")}
              inputMode="decimal"
              autoComplete="off"
              hint="settings.rateQuoteHint"
              error={formState.errors.quoteText?.message}
              {...register("quoteText")}
            />
            <TextField
              id={`${formId}-date`}
              label={t("settings.rateDate")}
              type="date"
              error={formState.errors.effectiveOn?.message}
              {...register("effectiveOn")}
            />
          </div>

          {save.isError ? <FormError error={save.error} /> : null}
          {save.isSuccess && !save.isPending ? (
            <p role="status" className="text-sm text-muted">
              {t("settings.rateSaved")}
            </p>
          ) : null}

          <div className="flex justify-end">
            <button type="submit" className="button" disabled={save.isPending}>
              {save.isPending ? t("settings.rateAdding") : t("settings.rateAdd")}
            </button>
          </div>
        </form>
      )}
    </fieldset>
  );
}
