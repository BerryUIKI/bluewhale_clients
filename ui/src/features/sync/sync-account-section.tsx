import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { SyncStatusDto } from "@bluewhale/ipc";
import { errorMessageKey } from "../../lib/errors";
import {
  useSyncConfigure,
  useSyncRequestMagicLink,
  useSyncSignOut,
  useSyncVerify,
} from "../../lib/sync-queries";

/** The server address, sign-in, and signed-in account. */
export function SyncAccountSection({ status }: { status: SyncStatusDto }) {
  const { t } = useTranslation();
  const configure = useSyncConfigure();
  const requestLink = useSyncRequestMagicLink();
  const verify = useSyncVerify();
  const signOut = useSyncSignOut();
  const [serverUrl, setServerUrl] = useState(status.serverUrl ?? "");
  const [email, setEmail] = useState(status.email ?? "");
  const [link, setLink] = useState("");

  if (status.signedIn) {
    return (
      <section
        aria-labelledby="sync-account-heading"
        className="rounded-lg border border-line bg-surface p-6"
      >
        <h2 id="sync-account-heading" className="text-base font-semibold">
          {t("sync.account")}
        </h2>
        <dl className="mt-4 grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
          <dt className="text-muted">{t("sync.signedInAs")}</dt>
          <dd>{status.email}</dd>
          <dt className="text-muted">{t("sync.server")}</dt>
          <dd className="font-mono break-all">{status.serverUrl}</dd>
          <dt className="text-muted">{t("sync.device")}</dt>
          <dd>{status.deviceName}</dd>
        </dl>
        {signOut.isError ? (
          <p role="alert" className="mt-3 text-sm font-medium text-danger">
            {t(errorMessageKey(signOut.error))}
          </p>
        ) : null}
        <div className="mt-4 flex justify-end">
          <button
            type="button"
            className="button button-secondary"
            disabled={signOut.isPending}
            onClick={() => signOut.mutate()}
          >
            {t("sync.signOut")}
          </button>
        </div>
      </section>
    );
  }

  return (
    <section
      aria-labelledby="sync-account-heading"
      className="rounded-lg border border-line bg-surface p-6"
    >
      <h2 id="sync-account-heading" className="text-base font-semibold">
        {t("sync.account")}
      </h2>
      <p className="mt-1 text-sm text-muted">{t("sync.accountDescription")}</p>

      <form
        className="mt-4 space-y-3"
        onSubmit={(event) => {
          event.preventDefault();
          configure.mutate({ serverUrl });
        }}
      >
        <label htmlFor="sync-server" className="block text-sm font-medium">
          {t("sync.serverUrl")}
        </label>
        <div className="flex flex-wrap gap-2">
          <input
            id="sync-server"
            className="input min-w-0 flex-1"
            value={serverUrl}
            placeholder={t("sync.serverUrlPlaceholder")}
            autoComplete="off"
            spellCheck={false}
            aria-describedby="sync-server-hint"
            onChange={(event) => setServerUrl(event.target.value)}
          />
          <button
            type="submit"
            className="button button-secondary"
            disabled={configure.isPending || serverUrl.trim() === ""}
          >
            {configure.isPending ? t("sync.saving") : t("sync.saveServer")}
          </button>
        </div>
        <p id="sync-server-hint" className="text-xs text-muted">
          {t("sync.serverUrlHint")}
        </p>
        {configure.isError ? (
          <p role="alert" className="text-sm font-medium text-danger">
            {t(errorMessageKey(configure.error))}
          </p>
        ) : null}
        {configure.isSuccess && !configure.isPending ? (
          <p role="status" className="text-sm text-muted">
            {t("sync.serverSaved")}
          </p>
        ) : null}
      </form>

      {status.configured ? (
        <form
          className="mt-6 space-y-3 border-t border-line pt-6"
          onSubmit={(event) => {
            event.preventDefault();
            requestLink.mutate({ email });
          }}
        >
          <label htmlFor="sync-email" className="block text-sm font-medium">
            {t("sync.email")}
          </label>
          <div className="flex flex-wrap gap-2">
            <input
              id="sync-email"
              type="email"
              className="input min-w-0 flex-1"
              value={email}
              placeholder={t("sync.emailPlaceholder")}
              autoComplete="email"
              onChange={(event) => setEmail(event.target.value)}
            />
            <button
              type="submit"
              className="button"
              disabled={requestLink.isPending || email.trim() === ""}
            >
              {requestLink.isPending ? t("sync.sendingLink") : t("sync.sendLink")}
            </button>
          </div>
          {requestLink.isError ? (
            <p role="alert" className="text-sm font-medium text-danger">
              {t(errorMessageKey(requestLink.error))}
            </p>
          ) : null}
          {requestLink.isSuccess ? (
            <p role="status" className="text-sm text-muted">
              {t("sync.linkSent")}
            </p>
          ) : null}
        </form>
      ) : null}

      {status.configured && requestLink.isSuccess ? (
        <form
          className="mt-6 space-y-3 border-t border-line pt-6"
          onSubmit={(event) => {
            event.preventDefault();
            verify.mutate({ link });
          }}
        >
          <label htmlFor="sync-link" className="block text-sm font-medium">
            {t("sync.link")}
          </label>
          <div className="flex flex-wrap gap-2">
            <input
              id="sync-link"
              className="input min-w-0 flex-1"
              value={link}
              placeholder={t("sync.linkPlaceholder")}
              autoComplete="off"
              spellCheck={false}
              onChange={(event) => setLink(event.target.value)}
            />
            <button
              type="submit"
              className="button"
              disabled={verify.isPending || link.trim() === ""}
            >
              {verify.isPending ? t("sync.verifying") : t("sync.verify")}
            </button>
          </div>
          {verify.isError ? (
            <p role="alert" className="text-sm font-medium text-danger">
              {t(errorMessageKey(verify.error))}
            </p>
          ) : null}
        </form>
      ) : null}
    </section>
  );
}
