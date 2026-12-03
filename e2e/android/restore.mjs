// Two-device ledger restore against the local server harness.
//
// Prepare PostgreSQL and the harness (android/README.md records the command),
// build the second client, then run:
//
//     cargo build -p clients-runtime --example device_a
//     node e2e/android/restore.mjs --adb "D:\dev\android\sdk\platform-tools\adb.exe" \
//         --serial emulator-5554 --harness http://127.0.0.1:18080
//
// The runner signs a host client (device A) into a fresh account, creates and
// syncs a ledger, then starts a cleared Android install and restores that
// ledger through the interface. The first restore attempt waits for device A to
// authorize the new device; after that the ledger and its entry appear. The
// Android side then edits the entry and syncs, device A edits the same entry and
// syncs, the older local revision surfaces as a conflict on the Android side,
// and keeping the local value converges both devices.
import { execFile } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import {
  connect,
  createAdb,
  createTolerantAdb,
  launch,
  packageName,
  prepareAdbEnvironment,
  resolveSerial,
  startDevice,
} from "./device.mjs";
import { expectHeading, expectText, screenshot, sleep } from "../support.mjs";

const execFileAsync = promisify(execFile);
const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const artifacts = join(repoRoot, "e2e", "android", "artifacts");
await mkdir(artifacts, { recursive: true });

const argumentsList = process.argv.slice(2);
function option(name) {
  const index = argumentsList.indexOf(name);
  return index >= 0 ? argumentsList[index + 1] : undefined;
}

const adbPath = option("--adb") ?? process.env.ADB ?? "adb";
const serial = resolveSerial(adbPath, option("--serial") ?? process.env.ANDROID_SERIAL ?? null);
prepareAdbEnvironment(adbPath);
const adb = createAdb(adbPath, serial);
const tolerant = createTolerantAdb(adb);
const harness = (option("--harness") ?? "http://127.0.0.1:18080").replace(/\/$/, "");
const port = new URL(harness).port || "18080";
const deviceAExecutable =
  option("--device-a") ??
  join(
    repoRoot,
    "target",
    "debug",
    "examples",
    process.platform === "win32" ? "device_a.exe" : "device_a",
  );
const deviceAData = join(artifacts, `device-a-${Date.now()}`);
const email = `restore-${Date.now()}@example.invalid`;
console.log(`android: using ${adbPath} for ${serial}; harness ${harness}`);

let androidDevice = null;
let page = null;
let completed = 0;
let transactionId = null;

/** Runs one device A command and returns its `key=value` output. */
async function deviceA(command, options = []) {
  const args = ["--data-dir", deviceAData, command, ...options];
  let stdout;
  try {
    ({ stdout } = await execFileAsync(deviceAExecutable, args, {
      maxBuffer: 4 * 1024 * 1024,
    }));
  } catch (error) {
    throw new Error(`device_a ${command} failed: ${error.stderr ?? error.message}`.trim());
  }
  const values = { devices: [] };
  for (const line of stdout.split(/\r?\n/)) {
    if (line.startsWith("device ")) {
      values.devices.push(line.slice("device ".length));
      continue;
    }
    const index = line.indexOf("=");
    if (index > 0) {
      values[line.slice(0, index)] = line.slice(index + 1);
    }
  }
  return values;
}

async function invoke(command, payload) {
  return page.evaluate(
    async ([name, data]) => {
      try {
        const value = await Promise.race([
          globalThis.__TAURI_INTERNALS__.invoke(name, data ?? {}),
          new Promise((_, reject) => setTimeout(() => reject(new Error("timeout")), 15_000)),
        ]);
        return { ok: true, value };
      } catch (error) {
        return { ok: false, error: String(error) };
      }
    },
    [command, payload],
  );
}

async function expectInvoke(command, payload) {
  const result = await invoke(command, payload);
  if (!result.ok) {
    throw new Error(`${command} failed: ${result.error}`);
  }
  return result.value;
}

async function summary() {
  const response = await fetch(`${harness}/debug/summary`);
  if (!response.ok) {
    throw new Error(`the harness answered ${response.status}`);
  }
  return response.json();
}

/** Waits until the sync status shows no pending changes and no conflicts. */
async function waitForIdle(timeout) {
  const deadline = Date.now() + timeout;
  let status = null;
  while (Date.now() < deadline) {
    status = await expectInvoke("sync_status");
    if (status.pending === 0 && status.conflicts === 0) {
      return status;
    }
    await sleep(2_000);
  }
  throw new Error(`sync did not settle: ${JSON.stringify(status)}`);
}

async function runStep(name, action) {
  process.stdout.write(`- ${name} …\n`);
  try {
    await action();
    completed += 1;
    process.stdout.write("  ok\n");
  } catch (error) {
    process.stdout.write("  failed\n");
    if (page) {
      await screenshot(page, artifacts, name.replace(/[^a-z0-9]+/gi, "-"));
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${tolerant("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

try {
  const initial = await summary();
  console.log(`android: harness summary ${JSON.stringify(initial)}`);
  adb("reverse", `tcp:${port}`, `tcp:${port}`);
  adb("shell", "pm", "clear", packageName);

  const result = { harness, email, deviceAData };

  await runStep("device A creates a ledger and syncs it", async () => {
    await deviceA("configure", ["--server", `http://127.0.0.1:${port}`]);
    await deviceA("request-link", ["--email", email]);
    const links = (await (await fetch(`${harness}/debug/magic-links`)).json()).links;
    if (!links || links.length === 0) {
      throw new Error("the harness captured no magic link");
    }
    const verified = await deviceA("verify", ["--link", links.at(-1)]);
    if (verified.signed_in !== "true") {
      throw new Error(`device A did not sign in: ${JSON.stringify(verified)}`);
    }
    const created = await deviceA("create", ["--name", "Household"]);
    if (!created.ledger_id) {
      throw new Error("device A created no ledger");
    }
    const recorded = await deviceA("record", ["--amount", "25.50", "--note", "Device A lunch"]);
    transactionId = recorded.transaction_id;
    if (!transactionId || recorded.amount !== "25.50") {
      throw new Error(`device A recorded no entry: ${JSON.stringify(recorded)}`);
    }
    const enabled = await deviceA("enable");
    if (enabled.ledger_enabled !== "true") {
      throw new Error(`device A did not enable sync: ${JSON.stringify(enabled)}`);
    }
    result.deviceA = {
      ...result.deviceA,
      ledgerId: created.ledger_id,
      transactionId,
      bootstrap: await summary(),
    };
  });

  const coldStart = launch(adb);
  console.log(`android: cold start ${coldStart.totalTimeMs ?? "?"} ms`);
  androidDevice = await startDevice(serial);
  page = await connect(androidDevice, 120_000, adb);
  result.coldStartMs = coldStart.totalTimeMs;

  await runStep("the second device signs in on the restore page", async () => {
    await expectHeading(page, "Set up your ledger");
    await page.getByRole("link", { name: "Restore a ledger from your account" }).click();
    await expectHeading(page, "Restore a ledger");
    await page.getByLabel("Server address").fill(`http://127.0.0.1:${port}`);
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expectText(page, "Server address saved.");
    await page.getByLabel("Email").fill(email);
    await page.getByRole("button", { name: "Send sign-in link" }).click();
    await expectText(page, "a sign-in link is on its way");
    const links = (await (await fetch(`${harness}/debug/magic-links`)).json()).links;
    if (!links || links.length === 0) {
      throw new Error("the harness captured no magic link for the second device");
    }
    await page.getByLabel("Sign-in link or code").fill(links.at(-1));
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expectText(page, "Signed in as");
    await expectText(page, "Ledgers on your account", 30_000);
    const devices = await deviceA("devices");
    result.devicesAfterSignIn = devices.devices;
    if (devices.devices.filter((device) => !device.includes("revoked=true")).length !== 2) {
      throw new Error(`the account does not hold two devices: ${devices.devices.join(" | ")}`);
    }
  });

  await runStep("the new device waits for authorization", async () => {
    await page.getByRole("button", { name: "Restore", exact: true }).click();
    await expectText(page, "This device is not authorized yet", 30_000);
    result.pendingAuthorization = true;
  });

  await runStep("device A authorizes the new device", async () => {
    const synced = await deviceA("sync");
    if (synced.pushed !== "0") {
      throw new Error(`device A pushed unexpected operations: ${JSON.stringify(synced)}`);
    }
    result.authorized = true;
  });

  await runStep("the second device restores the ledger", async () => {
    await page.getByRole("button", { name: "Try again" }).click();
    await expectHeading(page, "Dashboard", 120_000);
    result.restore = await expectInvoke("sync_status");
    if (!result.restore.ledgerEnabled) {
      throw new Error(`the restored ledger has sync disabled: ${JSON.stringify(result.restore)}`);
    }
    await page.getByRole("link", { name: "Transactions" }).click();
    await expectText(page, "Device A lunch", 30_000);
    await expectText(page, "25.50", 30_000);
    result.restored = true;
  });

  await runStep("the second device edits the entry and syncs", async () => {
    await page.getByRole("button", { name: "Edit", exact: true }).click();
    await expectHeading(page, "Edit transaction");
    await page.getByLabel("Note").fill("Device B update");
    await page.getByRole("button", { name: "Save" }).click();
    await expectText(page, "Transaction updated.", 30_000);
    await page.getByRole("link", { name: "Sync", exact: true }).click();
    await page.getByRole("button", { name: "Sync now" }).click();
    const status = await waitForIdle(60_000);
    result.deviceBEdit = { note: "Device B update", pending: status.pending };
  });

  await runStep("device A edits the same entry and syncs", async () => {
    const edited = await deviceA("edit", [
      "--transaction",
      transactionId,
      "--amount",
      "30.00",
      "--note",
      "Device A update",
    ]);
    if (edited.amount !== "30.00") {
      throw new Error(`device A did not edit the entry: ${JSON.stringify(edited)}`);
    }
    const synced = await deviceA("sync");
    if (synced.pushed !== "1") {
      throw new Error(`device A did not push the edit: ${JSON.stringify(synced)}`);
    }
    result.deviceAEdit = { amount: edited.amount, pushed: synced.pushed };
  });

  await runStep("the second device resolves the conflict and syncs", async () => {
    await page.getByRole("button", { name: "Sync now" }).click();
    await expectText(page, "Keep local", 60_000);
    await page.getByRole("button", { name: "Keep local", exact: true }).click();
    await expectText(page, "Kept local changes are queued", 30_000);
    await page.getByRole("button", { name: "Sync now" }).click();
    const status = await waitForIdle(60_000);
    result.conflictResolved = status;
  });

  await runStep("both devices converge on the second device's value", async () => {
    const synced = await deviceA("sync");
    if (synced.pulled !== "1") {
      throw new Error(`device A did not pull the resolution: ${JSON.stringify(synced)}`);
    }
    const shown = await deviceA("show", ["--transaction", transactionId]);
    if (shown.note !== "Device B update" || shown.amount !== "25.50") {
      throw new Error(`device A did not converge: ${JSON.stringify(shown)}`);
    }
    result.converged = {
      note: shown.note,
      amount: shown.amount,
      pulled: synced.pulled,
    };
  });

  await writeFile(
    join(artifacts, "restore-run.json"),
    `${JSON.stringify({ ...result, steps: completed }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} restore steps passed`);
} catch (error) {
  console.error(`android: restore run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  adb(`reverse`, `tcp:${port}`, `tcp:${port}`);
  await androidDevice?.close?.();
}
