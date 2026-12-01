import { useTranslation } from "react-i18next";
import { SHORTCUTS } from "../../lib/shortcuts";

/** Lists the global navigation shortcuts. */
export function ShortcutsSection() {
  const { t } = useTranslation();
  return (
    <section
      aria-labelledby="shortcuts-heading"
      className="rounded-lg border border-line bg-surface p-6"
    >
      <h2 id="shortcuts-heading" className="text-base font-semibold">
        {t("settings.shortcuts")}
      </h2>
      <p className="mt-1 text-sm text-muted">{t("settings.shortcutsDescription")}</p>
      <dl className="mt-4 space-y-2 text-sm">
        {SHORTCUTS.map((shortcut) => (
          <div key={shortcut.path} className="flex items-center justify-between gap-4">
            <dt>{t(shortcut.labelKey)}</dt>
            <dd>
              <kbd className="rounded border border-line px-2 py-0.5 font-mono text-xs">
                {shortcut.keys}
              </kbd>
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
