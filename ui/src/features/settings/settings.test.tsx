import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { RouterProvider, createMemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";
import type { ExchangeRateDto } from "@bluewhale/ipc";
import { AppProviders } from "../../app/providers";
import { routes } from "../../app/routes";
import {
  activeProfile,
  createFakeIpc,
  exchangeRateData,
  ledgerSettingsData,
  ledgerSummary,
} from "../../test/fake-ipc";
import type { FakeState } from "../../test/fake-ipc";

function renderSettings(settings = ledgerSettingsData(), overrides: Partial<FakeState> = {}) {
  const household = ledgerSummary({ id: "ledger-1", name: "Household", isActive: true });
  const fake = createFakeIpc({
    ledgers: [household],
    activeLedgerId: household.id,
    profile: activeProfile({
      id: household.id,
      name: "Household",
      currencyCode: "CNY",
      timeZoneIdentifier: "Asia/Shanghai",
    }),
    settings,
    ...overrides,
  });
  const router = createMemoryRouter(routes, { initialEntries: ["/settings"] });
  render(
    <AppProviders ipc={fake.ipc} initialPreferences={{ language: "en", theme: "system" }}>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return { fake, router, user: userEvent.setup() };
}

function rates(...entries: ExchangeRateDto[]) {
  return ledgerSettingsData({ accountCurrencies: ["CNY", "USD"], exchangeRates: entries });
}

describe("settings page", () => {
  it("shows the ledger profile and saves a new name", async () => {
    const { fake, user } = renderSettings();
    const profile = await screen.findByRole("group", { name: "Ledger profile" });

    const name = within(profile).getByLabelText("Name");
    await user.clear(name);
    await user.type(name, "Home");
    await user.click(within(profile).getByRole("button", { name: "Save" }));

    await waitFor(() => expect(fake.state.settings?.ledgerName).toBe("Home"));
    expect(await within(profile).findByText("Saved.")).toBeTruthy();
    expect(fake.state.profile?.name).toBe("Home");
  });

  it("rejects an empty ledger name before sending it", async () => {
    const { fake, user } = renderSettings();
    const profile = await screen.findByRole("group", { name: "Ledger profile" });

    const name = within(profile).getByLabelText("Name");
    await user.clear(name);
    await user.click(within(profile).getByRole("button", { name: "Save" }));

    expect(await within(profile).findByText("Enter a ledger name.")).toBeTruthy();
    expect(fake.state.settings?.ledgerName).toBe("Household");
  });

  it("confirms a time-zone change before saving it", async () => {
    const { fake, user } = renderSettings();
    const currency = await screen.findByRole("group", { name: "Currency and time zone" });

    await user.selectOptions(within(currency).getByLabelText("Ledger time zone"), "Europe/Berlin");
    await user.click(within(currency).getByRole("button", { name: "Save" }));

    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText("Change the ledger time zone?")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Change time zone" }));

    await waitFor(() => expect(fake.state.lastTimeZoneConfirmed).toBe(true));
    expect(fake.state.settings?.timeZoneIdentifier).toBe("Europe/Berlin");
  });

  it("keeps the current time zone when the confirmation is cancelled", async () => {
    const { fake, user } = renderSettings();
    const currency = await screen.findByRole("group", { name: "Currency and time zone" });

    await user.selectOptions(within(currency).getByLabelText("Ledger time zone"), "Europe/Berlin");
    await user.click(within(currency).getByRole("button", { name: "Save" }));

    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));

    expect(fake.state.lastTimeZoneConfirmed).toBeNull();
    expect(fake.state.settings?.timeZoneIdentifier).toBe("Asia/Shanghai");
  });

  it("records a manual exchange rate and lists it", async () => {
    const { fake, user } = renderSettings(rates());
    const section = await screen.findByRole("group", { name: "Manual exchange rates" });

    await user.type(within(section).getByLabelText("Rate"), "7.245");
    await user.click(within(section).getByRole("button", { name: "Add rate" }));

    await waitFor(() => expect(fake.state.lastRateRequest?.quoteText).toBe("7.245"));
    expect(fake.state.lastRateRequest?.sourceCurrency).toBe("USD");
    expect(fake.state.lastRateRequest?.effectiveOn).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(await within(section).findByText("7.245")).toBeTruthy();
    expect(await within(section).findByText("Exchange rate saved.")).toBeTruthy();
  });

  it("hides replaced revisions until asked", async () => {
    const { user } = renderSettings(
      rates(
        exchangeRateData({ sourceCurrency: "USD", quoteText: "7.245" }),
        exchangeRateData({ sourceCurrency: "USD", quoteText: "7.1", isSuperseded: true }),
      ),
    );
    const section = await screen.findByRole("group", { name: "Manual exchange rates" });

    expect(within(section).queryByText(/Replaced/)).toBeNull();
    expect(within(section).queryByText("7.1")).toBeNull();

    await user.click(within(section).getByLabelText("Show replaced revisions"));

    expect(await within(section).findByText("7.1")).toBeTruthy();
    expect(await within(section).findByText(/Replaced/)).toBeTruthy();
  });

  it("navigates with the alt shortcuts", async () => {
    const { router } = renderSettings();
    await screen.findByRole("group", { name: "Ledger profile" });

    fireEvent.keyDown(window, { key: "h", altKey: true });

    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
  });

  it("exports the ledger and reports the saved file", async () => {
    const { user } = renderSettings();
    const section = await screen.findByRole("group", { name: "Export" });

    await user.click(within(section).getByRole("button", { name: "Export ledger" }));

    expect(await within(section).findByText(/Saved bluewhale-Household-/)).toBeTruthy();
  });

  it("enables sync-failure notifications", async () => {
    const { fake, user } = renderSettings(ledgerSettingsData(), {
      capabilities: {
        export: true,
        safExport: true,
        notifications: true,
        biometric: true,
        backgroundSync: true,
      },
      notificationStatus: { enabled: false, permissionGranted: true, available: true },
    });
    const section = await screen.findByRole("group", { name: "Notifications" });

    await user.click(
      within(section).getByRole("checkbox", { name: "Notify me about sync failures" }),
    );

    await waitFor(() => expect(fake.state.notificationStatus.enabled).toBe(true));
  });

  it("hides platform sections the build does not support", async () => {
    renderSettings();
    await screen.findByRole("group", { name: "Export" });

    expect(screen.queryByRole("group", { name: "Notifications" })).toBeNull();
    expect(screen.queryByRole("group", { name: "App lock" })).toBeNull();
  });

  it("stores the lock grace period", async () => {
    const { fake, user } = renderSettings(ledgerSettingsData(), {
      capabilities: {
        export: true,
        safExport: true,
        notifications: true,
        biometric: true,
        backgroundSync: true,
      },
      appLock: { enabled: true, locked: false, available: true },
      deviceSettings: {
        notifySyncFailures: false,
        appLockEnabled: true,
        appLockGraceSeconds: 0,
      },
    });
    const section = await screen.findByRole("group", { name: "App lock" });

    await user.selectOptions(
      within(section).getByRole("combobox", { name: "Lock after leaving the app" }),
      "30",
    );

    await waitFor(() => expect(fake.state.deviceSettings.appLockGraceSeconds).toBe(30));
  });

  it("disables the app lock when the device cannot authenticate", async () => {
    renderSettings(ledgerSettingsData(), {
      capabilities: {
        export: true,
        safExport: true,
        notifications: true,
        biometric: true,
        backgroundSync: true,
      },
      appLock: { enabled: false, locked: false, available: false },
    });
    const section = await screen.findByRole("group", { name: "App lock" });

    expect(within(section).getByRole("checkbox")).toBeDisabled();
    expect(within(section).getByText(/Set a screen lock/)).toBeTruthy();
  });
});
