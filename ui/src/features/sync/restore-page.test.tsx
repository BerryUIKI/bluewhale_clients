import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { RouterProvider, createMemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";
import type { RemoteLedgerDto, SyncStatusDto } from "@bluewhale/ipc";
import { IpcError } from "@bluewhale/ipc";
import { AppProviders } from "../../app/providers";
import { routes } from "../../app/routes";
import { createFakeIpc, ledgerSummary, syncStatusData } from "../../test/fake-ipc";

const signedIn = syncStatusData({
  configured: true,
  signedIn: true,
  email: "owner@example.invalid",
  serverUrl: "https://sync.example.invalid",
  deviceName: "Phone",
});

function remoteLedger(overrides: Partial<RemoteLedgerDto> & { ledgerId: string }): RemoteLedgerDto {
  return {
    latestKeyVersion: 1,
    latestSeq: "12",
    local: false,
    ...overrides,
  };
}

function renderRestore(
  path: string,
  ledgers: ReturnType<typeof ledgerSummary>[] = [],
  state: { status?: SyncStatusDto; remote?: RemoteLedgerDto[]; error?: IpcError | null } = {},
) {
  const fake = createFakeIpc({
    ledgers,
    activeLedgerId: ledgers.find((ledger) => ledger.isActive)?.id ?? null,
    syncStatus: state.status ?? signedIn,
    remoteLedgers: state.remote ?? [],
    syncActionError: state.error ?? null,
  });
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders ipc={fake.ipc} initialPreferences={{ language: "en", theme: "system" }}>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return { fake, router, user: userEvent.setup() };
}

describe("restore page", () => {
  it("lists the account ledgers and restores one on a first run", async () => {
    const { fake, router, user } = renderRestore("/setup/restore", [], {
      remote: [remoteLedger({ ledgerId: "ledger-a1b2c3d4", latestSeq: "42" })],
    });

    expect(await screen.findByRole("heading", { name: "Restore a ledger" })).toBeTruthy();
    const list = await screen.findByRole("region", { name: "Ledgers on your account" });
    expect(await within(list).findByText("Ledger a1b2c3d4")).toBeTruthy();
    expect(await within(list).findByText("42 operations")).toBeTruthy();

    await user.click(await within(list).findByRole("button", { name: "Restore" }));

    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(fake.state.activeLedgerId).toBe("ledger-a1b2c3d4");
    expect(fake.state.remoteLedgers[0]?.local).toBe(true);
  });

  it("marks a ledger that already exists on this device", async () => {
    const household = ledgerSummary({ id: "ledger-a1b2c3d4", name: "Household", isActive: true });
    renderRestore("/ledgers/restore", [household], {
      remote: [remoteLedger({ ledgerId: "ledger-a1b2c3d4", local: true })],
    });

    const list = await screen.findByRole("region", { name: "Ledgers on your account" });
    expect(await within(list).findByText("Already on this device")).toBeTruthy();
    expect(within(list).queryByRole("button", { name: "Restore" })).toBeNull();
  });

  it("explains that another device has to authorize this one", async () => {
    const { fake, router, user } = renderRestore("/setup/restore", [], {
      remote: [remoteLedger({ ledgerId: "ledger-e5f6a7b8" })],
      error: new IpcError({
        code: "unavailable",
        messageKey: "errors.sync_enrollment_pending",
        details: null,
      }),
    });

    const list = await screen.findByRole("region", { name: "Ledgers on your account" });
    await user.click(await within(list).findByRole("button", { name: "Restore" }));

    expect(
      await screen.findByText(
        "Another device has to authorize this one before the ledger can be restored.",
      ),
    ).toBeTruthy();
    expect(router.state.location.pathname).toBe("/setup/restore");

    fake.state.syncActionError = null;
    await user.click(screen.getByRole("button", { name: "Try again" }));
    const refreshed = await screen.findByRole("region", { name: "Ledgers on your account" });
    await user.click(within(refreshed).getByRole("button", { name: "Restore" }));
    await waitFor(() => expect(fake.state.activeLedgerId).toBe("ledger-e5f6a7b8"));
  });

  it("says when the account holds no ledgers yet", async () => {
    renderRestore("/setup/restore", [], { remote: [] });

    expect(
      await screen.findByText(
        "No ledgers on this account yet. Create one on another device and sync it first.",
      ),
    ).toBeTruthy();
  });
});
