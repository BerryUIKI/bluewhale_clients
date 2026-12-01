import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useMemo } from "react";
import { useForm } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { z } from "zod";
import type { LedgerSettingsDto } from "@bluewhale/ipc";
import { useProfileUpdate } from "../../lib/settings-queries";
import { FormError, TextField } from "../master-data/shared";

const profileSchema = z.object({
  name: z.string().trim().min(1, "settings.nameRequired").max(80, "settings.nameTooLong"),
  emoji: z.string().trim().min(1, "settings.emojiRequired").max(16, "settings.emojiTooLong"),
});

type ProfileValues = z.infer<typeof profileSchema>;

/** Renames the ledger and changes its emoji. */
export function LedgerProfileSection({ settings }: { settings: LedgerSettingsDto }) {
  const { t } = useTranslation();
  const formId = useId();
  const resolver = useMemo(() => zodResolver(profileSchema), []);
  const update = useProfileUpdate();
  const {
    register,
    handleSubmit,
    formState: { errors },
  } = useForm<ProfileValues>({
    resolver,
    defaultValues: { name: settings.ledgerName, emoji: settings.ledgerEmoji },
  });

  return (
    <fieldset className="rounded-lg border border-line bg-surface p-6">
      <legend className="px-1 text-base font-semibold">{t("settings.ledgerProfile")}</legend>
      <p className="mt-1 text-sm text-muted">{t("settings.ledgerProfileDescription")}</p>
      <form className="mt-4 space-y-4" onSubmit={handleSubmit((values) => update.mutate(values))}>
        <div className="grid gap-4 sm:grid-cols-[2fr_1fr]">
          <TextField
            id={`${formId}-name`}
            label={t("settings.ledgerName")}
            placeholder={t("settings.ledgerNamePlaceholder")}
            autoComplete="off"
            error={errors.name?.message}
            {...register("name")}
          />
          <TextField
            id={`${formId}-emoji`}
            label={t("settings.ledgerEmoji")}
            hint="settings.ledgerEmojiHint"
            error={errors.emoji?.message}
            {...register("emoji")}
          />
        </div>
        {update.isError ? <FormError error={update.error} /> : null}
        {update.isSuccess && !update.isPending ? (
          <p role="status" className="text-sm text-muted">
            {t("settings.saved")}
          </p>
        ) : null}
        <div className="flex justify-end">
          <button type="submit" className="button" disabled={update.isPending}>
            {update.isPending ? t("settings.saving") : t("settings.save")}
          </button>
        </div>
      </form>
    </fieldset>
  );
}
