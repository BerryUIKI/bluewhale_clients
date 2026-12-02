import { useQuery } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import type { SyncStatusDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import { useIpc } from "../../lib/ipc-context";
import { usePreferences } from "../../lib/preferences-context";
import type { Language, Theme } from "../../lib/preferences";
import { useSettings } from "../../lib/settings-queries";
import { useSyncStatus } from "../../lib/sync-queries";
import { usePlatformCapabilities } from "../../lib/platform-queries";
import { AppLockSection } from "./app-lock-section";
import { ExchangeRateSection } from "./exchange-rate-section";
import { ExportSection } from "./export-section";
import { LedgerCurrencySection } from "./ledger-currency-section";
import { LedgerProfileSection } from "./ledger-profile-section";
import { NotificationSection } from "./notification-section";
import { ShortcutsSection } from "./shortcuts-section";

export function SettingsPage() {
  const { t } = useTranslation();
  const ipc = useIpc();
  const { preferences, setPreferences } = usePreferences();
  const about = useQuery({ queryKey: ["app", "info"], queryFn: () => ipc.appInfo() });
  const settings = useSettings();
  const sync = useSyncStatus();
  const capabilities = usePlatformCapabilities();

  return (
    <section className="mx-auto max-w-3xl space-y-8">
      <header className="space-y-1">
        <h1 className="text-2xl font-semibold tracking-tight">{t("settings.title")}</h1>
        <p className="text-muted">{t("settings.subtitle")}</p>
      </header>

      {settings.isPending ? (
        <p className="text-sm text-muted" role="status">
          {t("settings.loading")}
        </p>
      ) : null}
      {settings.isError ? (
        <div role="alert" className="rounded-md border border-danger/40 bg-danger/10 p-3 text-sm">
          <p className="font-medium text-danger">{t(errorMessageKey(settings.error))}</p>
          <button
            type="button"
            className="button button-secondary mt-3"
            onClick={() => void settings.refetch()}
          >
            {t("settings.retry")}
          </button>
        </div>
      ) : null}
      {settings.data ? (
        <>
          <LedgerProfileSection settings={settings.data} />
          <LedgerCurrencySection settings={settings.data} />
          <ExchangeRateSection settings={settings.data} />
        </>
      ) : null}

      <fieldset className="rounded-lg border border-line bg-surface p-6">
        <legend className="px-1 text-base font-semibold">{t("settings.language")}</legend>
        <p className="mt-1 text-sm text-muted">{t("settings.languageDescription")}</p>
        <div className="mt-4 flex flex-col gap-3">
          <Choice
            name="language"
            value="en"
            checked={preferences.language === "en"}
            label="English"
            onSelect={() => setPreferences({ ...preferences, language: "en" })}
          />
          <Choice
            name="language"
            value="zh-Hans"
            checked={preferences.language === "zh-Hans"}
            label="简体中文"
            onSelect={() => setPreferences({ ...preferences, language: "zh-Hans" })}
          />
        </div>
      </fieldset>

      <fieldset className="rounded-lg border border-line bg-surface p-6">
        <legend className="px-1 text-base font-semibold">{t("settings.appearance")}</legend>
        <p className="mt-1 text-sm text-muted">{t("settings.appearanceDescription")}</p>
        <div className="mt-4 flex flex-col gap-3">
          <Choice
            name="theme"
            value="system"
            checked={preferences.theme === "system"}
            label={t("settings.appearanceSystem")}
            onSelect={() => setPreferences({ ...preferences, theme: "system" })}
          />
          <Choice
            name="theme"
            value="light"
            checked={preferences.theme === "light"}
            label={t("settings.appearanceLight")}
            onSelect={() => setPreferences({ ...preferences, theme: "light" })}
          />
          <Choice
            name="theme"
            value="dark"
            checked={preferences.theme === "dark"}
            label={t("settings.appearanceDark")}
            onSelect={() => setPreferences({ ...preferences, theme: "dark" })}
          />
        </div>
      </fieldset>

      <SyncSettingsSection status={sync.data} />

      <ExportSection />
      {capabilities.data?.notifications ? <NotificationSection /> : null}
      {capabilities.data?.biometric ? <AppLockSection /> : null}

      <ShortcutsSection />

      <section
        aria-labelledby="about-heading"
        className="rounded-lg border border-line bg-surface p-6"
      >
        <h2 id="about-heading" className="text-base font-semibold">
          {t("settings.about")}
        </h2>
        <div className="mt-4 text-sm" aria-live="polite">
          {about.isPending ? <p className="text-muted">{t("settings.aboutLoading")}</p> : null}
          {about.isError ? (
            <p role="alert" className="font-medium text-danger">
              {t(errorMessageKey(about.error))}
            </p>
          ) : null}
          {about.data ? (
            <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2">
              <dt className="text-muted">{t("settings.aboutName")}</dt>
              <dd>{about.data.name}</dd>
              <dt className="text-muted">{t("settings.aboutVersion")}</dt>
              <dd className="font-mono">{about.data.version}</dd>
            </dl>
          ) : null}
        </div>
      </section>
    </section>
  );
}

function Choice({
  name,
  value,
  checked,
  label,
  onSelect,
}: {
  name: "language" | "theme";
  value: Language | Theme;
  checked: boolean;
  label: string;
  onSelect: () => void;
}) {
  const id = `${name}-${value}`;
  return (
    <div className="flex items-center gap-3">
      <input
        id={id}
        type="radio"
        name={name}
        value={value}
        checked={checked}
        onChange={onSelect}
        className="size-4 accent-accent"
      />
      <label htmlFor={id} className="text-sm">
        {label}
      </label>
    </div>
  );
}

function SyncSettingsSection({ status }: { status?: SyncStatusDto | undefined }) {
  const { t } = useTranslation();
  let summary = t("settings.syncNotConfigured");
  if (status?.signedIn && status.ledgerEnabled) {
    summary = t("settings.syncOn", { email: status.email });
  } else if (status?.signedIn) {
    summary = t("settings.syncLedgerOff", { email: status.email });
  } else if (status?.configured) {
    summary = t("settings.syncSignedOut");
  }
  return (
    <section
      aria-labelledby="sync-settings-heading"
      className="rounded-lg border border-line bg-surface p-6"
    >
      <h2 id="sync-settings-heading" className="text-base font-semibold">
        {t("settings.sync")}
      </h2>
      <p className="mt-1 text-sm text-muted">{t("settings.syncDescription")}</p>
      <p className="mt-3 text-sm">{summary}</p>
      <div className="mt-4 flex justify-end">
        <Link to="/sync" className="button button-secondary">
          {t("settings.syncOpen")}
        </Link>
      </div>
    </section>
  );
}
