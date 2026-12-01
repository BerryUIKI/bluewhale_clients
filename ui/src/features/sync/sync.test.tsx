import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { RouterProvider, createMemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";
import type { SyncStatusDto } from "@bluewhale/ipc";
import { IpcError } from "@bluewhale/ipc";
import { AppProviders } from "../../app/providers";
import { routes } from "../../app/routes";
import {
  activeProfile,
  createFakeIpc,
  ledgerSummary,
  syncConflictData,
  syncDeviceData,
  syncStatusData,
} from "../../test/fake-ipc";

function renderSync(status: SyncStatusDto = syncStatusData(), state = {}) {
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
    syncStatus: status,
    ...state,
  });
  const router = createMemoryRouter(routes, { initialEntries: ["/sync"] });
  render(
    <AppProviders ipc={fake.ipc} initialPreferences={{ language: "en", theme: "system" }}>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return { fake, router, user: userEvent.setup() };
}

const signedIn = syncStatusData({
  configured: true,
  signedIn: true,
  email: "owner@example.invalid",
  serverUrl: "https://sync.example.invalid",
  deviceName: "Studio",
});

describe("sync page", () => {
  it("configures the server, requests a link, and signs in", async () => {
    const { fake, user } = renderSync();
    const account = await screen.findByRole("region", { name: "Account" });

    const server = within(account).getByLabelText("Server address");
    await user.type(server, "https://sync.example.invalid");
    await user.click(within(account).getByRole("button", { name: "Save" }));

    const email = await within(account).findByLabelText("Email");
    await user.type(email, "owner@example.invalid");
    await user.click(within(account).getByRole("button", { name: "Send sign-in link" }));

    const link = await within(account).findByLabelText("Sign-in link or code");
    await user.type(link, "bluewhale://auth/verify?token=abc123");
    await user.click(within(account).getByRole("button", { name: "Sign in" }));

    expect(await screen.findByText("owner@example.invalid")).toBeTruthy();
    expect(fake.state.lastMagicEmail).toBe("owner@example.invalid");
    expect(fake.state.lastVerifiedLink).toBe("bluewhale://auth/verify?token=abc123");
    expect(fake.state.syncStatus?.signedIn).toBe(true);
  });

  it("enables sync for the ledger and runs a manual sync", async () => {
    const { fake, user } = renderSync(signedIn);
    const ledger = await screen.findByRole("region", { name: "This ledger" });

    await user.click(within(ledger).getByRole("button", { name: "Enable sync for this ledger" }));

    await waitFor(() => expect(fake.state.syncStatus?.ledgerEnabled).toBe(true));
    const syncNow = await screen.findByRole("button", { name: "Sync now" });
    await user.click(syncNow);

    expect(await screen.findByText("Pushed 0 and pulled 0 changes.")).toBeTruthy();
  });

  it("shows the registered-elsewhere state when enabling fails", async () => {
    const { fake, user } = renderSync(signedIn, {
      syncActionError: new IpcError({
        code: "invalid_request",
        messageKey: "errors.sync_registered_elsewhere",
        details: null,
      }),
    });
    const ledger = await screen.findByRole("region", { name: "This ledger" });

    await user.click(within(ledger).getByRole("button", { name: "Enable sync for this ledger" }));

    expect(
      await screen.findByText(/already registered with the server, but this device has no key/),
    ).toBeTruthy();
    expect(fake.state.syncStatus?.ledgerEnabled).toBe(false);
  });

  it("lists conflicts and keeps the local version", async () => {
    const { fake, user } = renderSync(
      { ...signedIn, ledgerEnabled: true },
      {
        syncConflicts: [
          syncConflictData({ id: "conflict-1", entityType: "account", entityLabel: "Cash" }),
        ],
      },
    );
    const conflicts = await screen.findByRole("region", { name: "Conflicts" });
    expect(within(conflicts).getByText(/Account · Cash/)).toBeTruthy();

    await user.click(within(conflicts).getByRole("button", { name: "Keep local" }));

    expect(await within(conflicts).findByText(/Kept the local version/)).toBeTruthy();
    expect(fake.state.syncConflicts[0]?.resolution).toBe("local");
  });

  it("revokes a device after confirmation", async () => {
    const { fake, user } = renderSync(
      { ...signedIn, ledgerEnabled: true },
      {
        syncDevices: [
          syncDeviceData({ id: "device-1", name: "Studio", isCurrent: true }),
          syncDeviceData({ id: "device-2", name: "Laptop" }),
        ],
      },
    );
    const devices = await screen.findByRole("region", { name: "Devices" });
    const revokeButtons = within(devices).getAllByRole("button", { name: "Revoke" });
    const revoke = revokeButtons[1];
    if (!revoke) {
      throw new Error("the second device has no revoke button");
    }
    await user.click(revoke);

    const dialog = await screen.findByRole("alertdialog");
    await user.click(within(dialog).getByRole("button", { name: "Revoke" }));

    await waitFor(() => expect(fake.state.lastRevokedDevice).toBe("device-2"));
    expect(within(devices).getByText(/Laptop/)).toBeTruthy();
  });

  it("lists devices with the current marker", async () => {
    renderSync(
      { ...signedIn, ledgerEnabled: true },
      {
        syncDevices: [syncDeviceData({ id: "device-1", name: "Studio", isCurrent: true })],
      },
    );
    const devices = await screen.findByRole("region", { name: "Devices" });
    expect(await within(devices).findByText(/This device/)).toBeTruthy();
  });
});
