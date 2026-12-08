// Android background sync against the local server harness.
//
// Start PostgreSQL and the harness first (android/README.md records the
// command), then run with the harness address:
//
//     node e2e/android/sync.mjs --harness http://127.0.0.1:18080
//
// The runner forwards the harness port over adb, signs in through the
// interface, enables sync, records an entry, and leaves the app so the
// WorkManager worker pushes it. The emulator's network is not validated, so
// WorkManager holds the work until the runner forces the job; a device with
// connectivity runs it on its own. The last step removes the port forward to
// make the worker fail and checks the failure notification.
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  activityName,
  connect,
  createAdb,
  createTolerantAdb,
  launch,
  packageName,
  prepareAdbEnvironment,
  resolveSerial,
  startDevice,
  waitAndTapText,
  workJobs,
} from "./device.mjs";
import { expectHeading, expectText, screenshot, sleep } from "../support.mjs";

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
// A fresh account per run keeps the device limit and the operation counts clean.
const email = `e2e-${Date.now()}@example.invalid`;
console.log(`android: using ${adbPath} for ${serial}; harness ${harness}`);

let androidDevice = null;
let page = null;
let completed = 0;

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

/** Waits until the harness records more operations than `before`. */
async function waitForOperations(before, timeout) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const counts = await summary();
    if (counts.operations > before) {
      return counts;
    }
    await sleep(2_000);
  }
  return null;
}

/** Runs the one-time background worker; WorkManager waits on the emulator. */
function runBackgroundWorker() {
  const jobs = workJobs(adb);
  if (jobs.length === 0) {
    return false;
  }
  const job = jobs[jobs.length - 1];
  const namespace = job.namespace === packageName ? [] : ["-n", job.namespace];
  adb("shell", "cmd", "jobscheduler", "run", "-f", ...namespace, packageName, job.id);
  return true;
}

try {
  const sdk = adb("shell", "getprop", "ro.build.version.sdk").trim();
  const initial = await summary();
  console.log(`android: harness summary ${JSON.stringify(initial)}`);
  adb("reverse", `tcp:${port}`, `tcp:${port}`);
  // Clearing the application data also resets its runtime permissions, so the
  // notification permission is granted afterwards.
  adb("shell", "pm", "clear", packageName);
  // The runtime notification permission exists from Android 13; older releases
  // grant it at install time.
  if (Number(sdk) >= 33) {
    adb("shell", "pm", "grant", packageName, "android.permission.POST_NOTIFICATIONS");
  }
  const coldStart = launch(adb);
  console.log(`android: cold start ${coldStart.totalTimeMs ?? "?"} ms`);

  androidDevice = await startDevice(serial);
  page = await connect(androidDevice, 120_000, adb);

  const result = { harness, coldStartMs: coldStart.totalTimeMs };

  await runStep("first-run setup", async () => {
    await expectHeading(page, "Set up your ledger");
    await page.getByLabel("Ledger name").fill("Household");
    await page.getByLabel("Emoji").fill("🐳");
    await page.getByLabel("Reporting currency").selectOption("CNY");
    await page.getByLabel("Time zone").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "Create ledger" }).click();
    await expectHeading(page, "Dashboard");
  });

  await runStep("signing in and enabling sync", async () => {
    await page.getByRole("link", { name: "Sync", exact: true }).click();
    await page.getByLabel("Server address").fill(`http://127.0.0.1:${port}`);
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await expectText(page, "Server address saved.");
    await page.getByLabel("Email").fill(email);
    await page.getByRole("button", { name: "Send sign-in link" }).click();
    await expectText(page, "a sign-in link is on its way");
    const links = (await (await fetch(`${harness}/debug/magic-links`)).json()).links;
    if (!links || links.length === 0) {
      throw new Error("the harness captured no magic link");
    }
    await page.getByLabel("Sign-in link or code").fill(links.at(-1));
    await page.getByRole("button", { name: "Sign in", exact: true }).click();
    await expectText(page, "Signed in as");
    await page.getByRole("button", { name: "Enable sync for this ledger" }).click();
    await expectText(page, "This ledger syncs with your account.", 60_000);
    // The status card, the empty conflict queue, and the device list render.
    await expectText(page, "Last sync", 30_000);
    await expectText(page, "No conflicts.", 30_000);
    await expectText(page, "Devices", 30_000);
    const status = await expectInvoke("sync_status");
    result.enabled = {
      signedIn: status.signedIn,
      ledgerEnabled: status.ledgerEnabled,
      lastSyncAt: status.lastSyncAt,
    };
    if (!status.signedIn || !status.ledgerEnabled) {
      throw new Error(`sync was not enabled: ${JSON.stringify(status)}`);
    }
    result.bootstrap = await summary();
  });

  await runStep("recording an entry to push", async () => {
    await page.getByRole("link", { name: "Transactions" }).click();
    await page.getByRole("link", { name: "New transaction" }).click();
    await page.getByLabel(/^Amount/).fill("12.34");
    await page.getByLabel("Account").selectOption({ label: "Cash · CNY" });
    await page.getByLabel("Category").selectOption({ label: "Food" });
    await page.getByLabel("Note").fill("Background lunch");
    await page.getByRole("button", { name: "Create" }).click();
    await expectText(page, "Background lunch");
    const status = await expectInvoke("sync_status");
    if (status.pending < 1) {
      throw new Error(`the entry was not queued for sync: ${JSON.stringify(status)}`);
    }
    result.queuedPending = status.pending;
  });

  await runStep("queueing survives process death", async () => {
    const before = await expectInvoke("sync_status");
    if (before.pending < 1) {
      throw new Error(`the entry was not queued before the kill: ${JSON.stringify(before)}`);
    }
    const operationsBefore = (await summary()).operations;
    // The driver caches the WebView it has seen; drop it for the relaunch.
    await androidDevice?.close().catch(() => {});
    androidDevice = null;
    adb("shell", "am", "force-stop", packageName);
    await sleep(1_500);
    launch(adb);
    await sleep(3_000);
    androidDevice = await startDevice(serial);
    page = await connect(androidDevice, 120_000, adb);
    const after = await expectInvoke("sync_status");
    const operationsAfter = (await summary()).operations;
    // The scheduled work may run on launch and drain the queue; losing the
    // queued entry is the failure this step checks for.
    const pushedOnLaunch = after.pending === 0 && operationsAfter > operationsBefore;
    if (after.pending !== before.pending && !pushedOnLaunch) {
      throw new Error(
        `the queue changed across process death: ${before.pending} -> ${after.pending}`,
      );
    }
    const list = await expectInvoke("transaction_list", {
      request: { scope: "active", searchText: "Background lunch" },
    });
    if (!list.transactions.some((entry) => entry.note === "Background lunch")) {
      throw new Error("the recorded entry was lost across process death");
    }
    result.processDeath = {
      pendingBefore: before.pending,
      pendingAfter: after.pending,
      operationsBefore,
      operationsAfter,
      pushedOnLaunch,
    };
  });

  await runStep("pushing an entry from the background worker", async () => {
    // Record a fresh entry so the worker path runs even when the launch sync
    // already drained the queue.
    const master = await expectInvoke("master_data");
    await expectInvoke("transaction_create", {
      request: {
        kind: "expense",
        amountText: "4.56",
        occurredAt: "2026-12-03T18:00",
        accountId: master.accounts[0].id,
        categoryId: master.categories[0].id,
        tagIds: [],
        note: "Background worker lunch",
      },
    });
    const queued = await expectInvoke("sync_status");
    if (queued.pending < 1) {
      throw new Error(`the worker entry was not queued: ${JSON.stringify(queued)}`);
    }
    const before = (await summary()).operations;
    adb("shell", "input", "keyevent", "3");
    await sleep(3_000);
    let counts = await waitForOperations(before, 10_000);
    if (!counts) {
      if (!runBackgroundWorker()) {
        throw new Error("the one-time background work was not scheduled");
      }
      counts = await waitForOperations(before, 60_000);
    }
    if (!counts) {
      throw new Error(`the worker did not push the entry: ${JSON.stringify(await summary())}`);
    }
    result.pushed = { before, after: counts.operations };
    adb("shell", "am", "start", "-n", activityName);
    await sleep(2_000);
    const status = await expectInvoke("sync_status");
    result.lastSyncAt = status.lastSyncAt;
    if (status.pending !== 0) {
      throw new Error(`the queue still has pending entries: ${JSON.stringify(status)}`);
    }
  });

  await runStep("a second background run changes nothing", async () => {
    const before = (await summary()).operations;
    adb("shell", "input", "keyevent", "3");
    await sleep(3_000);
    if (!runBackgroundWorker()) {
      throw new Error("the one-time background work was not scheduled");
    }
    await sleep(10_000);
    const after = (await summary()).operations;
    adb("shell", "am", "start", "-n", activityName);
    await sleep(2_000);
    if (after !== before) {
      throw new Error(`the idle worker pushed operations: ${before} -> ${after}`);
    }
    result.idempotent = true;
  });

  await runStep("notifying a failed background sync", async () => {
    const enabled = await invoke("notification_set_enabled", { enabled: true });
    if (!enabled.ok) {
      // The system permission dialog may still be waiting; allow it and retry.
      const allowed =
        (await waitAndTapText(adb, "Allow", 5_000)) || (await waitAndTapText(adb, "允许", 5_000));
      if (!allowed) {
        throw new Error(`notification_set_enabled failed: ${enabled.error}`);
      }
      await sleep(1_000);
      await expectInvoke("notification_set_enabled", { enabled: true });
    }
    adb("reverse", "--remove", `tcp:${port}`);
    adb("shell", "input", "keyevent", "3");
    await sleep(3_000);
    if (!runBackgroundWorker()) {
      throw new Error("the one-time background work was not scheduled");
    }
    let seen = false;
    const deadline = Date.now() + 30_000;
    while (!seen && Date.now() < deadline) {
      await sleep(2_000);
      const dump = adb("shell", "dumpsys", "notification", "--noredact");
      seen = dump.includes("Sync failed");
    }
    adb("reverse", `tcp:${port}`, `tcp:${port}`);
    await expectInvoke("notification_set_enabled", { enabled: false });
    if (!seen) {
      throw new Error("the failure notification was not posted");
    }
    result.failureNotification = true;
  });

  await writeFile(
    join(artifacts, "sync-run.json"),
    `${JSON.stringify({ ...result, steps: completed }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} sync steps passed`);
} catch (error) {
  console.error(`android: sync run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  adb(`reverse`, `tcp:${port}`, `tcp:${port}`);
  await androidDevice?.close?.();
}
