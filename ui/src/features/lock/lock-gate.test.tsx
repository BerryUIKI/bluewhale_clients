import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { RouterProvider, createMemoryRouter } from "react-router-dom";
import { describe, expect, it } from "vitest";
import { AppProviders } from "../../app/providers";
import { routes } from "../../app/routes";
import { createFakeIpc } from "../../test/fake-ipc";
import type { FakeState } from "../../test/fake-ipc";
import { LockGate } from "./lock-gate";

function renderLocked(overrides: Partial<FakeState> = {}) {
  const fake = createFakeIpc(overrides);
  const router = createMemoryRouter(routes, { initialEntries: ["/"] });
  render(
    <AppProviders ipc={fake.ipc} initialPreferences={{ language: "en", theme: "system" }}>
      <LockGate>
        <RouterProvider router={router} />
      </LockGate>
    </AppProviders>,
  );
  return { fake, user: userEvent.setup() };
}

describe("lock gate", () => {
  it("shows the lock screen instead of the interface while locked", async () => {
    renderLocked({ appLock: { enabled: true, locked: true, available: true } });

    expect(await screen.findByRole("heading", { name: "Bluewhale is locked" })).toBeTruthy();
    expect(screen.queryByRole("navigation")).toBeNull();
    expect(screen.queryByRole("heading", { name: "Set up your ledger" })).toBeNull();
  });

  it("unlocks and shows the interface", async () => {
    const { fake, user } = renderLocked({
      appLock: { enabled: true, locked: true, available: true },
    });

    await user.click(await screen.findByRole("button", { name: "Unlock" }));

    await waitFor(() => expect(fake.state.appLock.locked).toBe(false));
    expect(await screen.findByRole("heading", { name: "Set up your ledger" })).toBeTruthy();
  });

  it("offers to turn the lock off when the device cannot authenticate", async () => {
    renderLocked({ appLock: { enabled: true, locked: true, available: false } });

    expect(await screen.findByText(/Authentication is unavailable/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Turn off the app lock" })).toBeTruthy();
  });

  it("shows the interface when the lock is disabled", async () => {
    renderLocked({ appLock: { enabled: false, locked: false, available: false } });

    expect(await screen.findByRole("heading", { name: "Set up your ledger" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Unlock" })).toBeNull();
  });

  it("shows the lock screen when the native side locks the app", async () => {
    const { fake } = renderLocked({
      appLock: { enabled: true, locked: false, available: true },
    });
    await screen.findByRole("heading", { name: "Set up your ledger" });

    fake.state.appLock = { ...fake.state.appLock, locked: true };
    for (const listener of fake.state.lockListeners) {
      listener();
    }

    expect(await screen.findByRole("heading", { name: "Bluewhale is locked" })).toBeTruthy();
  });
});
