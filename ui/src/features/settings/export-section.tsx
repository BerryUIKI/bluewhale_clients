import { useTranslation } from "react-i18next";
import { errorMessageKey } from "../../lib/errors";
import { useLedgerExport } from "../../lib/platform-queries";

/** Exports the open ledger through the platform save flow. */
export function ExportSection() {
  const { t } = useTranslation();
  const exporter = useLedgerExport();
  const result = exporter.data;

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.export")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.exportDescription")}</p>
      {result?.saved ? (
        <p role="status" className="mt-3 text-sm">
          {t("settings.exportSaved", { fileName: result.fileName })}
        </p>
      ) : null}
      {result && !result.saved ? (
        <p role="status" className="mt-3 text-sm text-muted">
          {t("settings.exportCanceled")}
        </p>
      ) : null}
      {exporter.isError ? (
        <p role="alert" className="mt-3 text-sm font-medium text-danger">
          {t(errorMessageKey(exporter.error))}
        </p>
      ) : null}
      <div className="mt-4 flex justify-end">
        <button
          type="button"
          className="button button-secondary"
          onClick={() => exporter.mutate()}
          disabled={exporter.isPending}
        >
          {exporter.isPending ? t("settings.exportWorking") : t("settings.exportAction")}
        </button>
      </div>
    </fieldset>
  );
}
