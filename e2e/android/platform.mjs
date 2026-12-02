// Android platform plugin checks: capabilities, notifications, the app lock,
// and the Storage Access Framework export.
//
// Requires the debug APK installed (android/build-debug.ps1). The runner
// clears the application data, enables the app lock with a temporary device
// PIN, unlocks with the device credential, exports through the system picker,
// and restores the device state afterwards.
import { execFileSync } from "node:child_process";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  activityName,
  connect,
  createAdb,
  createTolerantAdb,
  inputText,
  isInstalled,
  keyevent,
  launch,
  packageName,
  prepareAdbEnvironment,
  resolveSerial,
  startDevice,
  tapByResourceId,
  tapByText,
  uiautomatorDump,
  waitForBoot,
} from "./device.mjs";
import { expectHeading, screenshot, sleep } from "../support.mjs";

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
const pin = "4471";
console.log(`android: using ${adbPath} for ${serial}`);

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
    console.error(
      `\nwindow hierarchy:\n${tolerant("shell", "uiautomator", "dump", "/sdcard/window.xml")}`,
    );
    console.error(`\nlogcat (tail):\n${tolerant("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

try {
  await waitForBoot(adb);
  const device = {
    serial,
    model: adb("shell", "getprop", "ro.product.model"),
    release: adb("shell", "getprop", "ro.build.version.release"),
    sdk: adb("shell", "getprop", "ro.build.version.sdk"),
    abi: adb("shell", "getprop", "ro.product.cpu.abi"),
  };
  console.log(
    `android: ${device.model} · Android ${device.release} (API ${device.sdk}) · ${device.abi}`,
  );
  if (!isInstalled(adb)) {
    throw new Error(
      `${packageName} is not installed; run android/build-debug.ps1 and install the debug APK first`,
    );
  }

  // The lock test needs a device credential; the picker test needs a clean slate.
  // A device that already has a credential keeps it: the lock step reports the
  // app lock as unavailable instead.
  tolerant("shell", "locksettings", "set-pin", pin);
  tolerant("shell", "locksettings", "set-disabled", "false");
  tolerant("shell", "pm", "revoke", packageName, "android.permission.POST_NOTIFICATIONS");
  adb("shell", "pm", "clear", packageName);
  const coldStart = launch(adb);
  console.log(`android: cold start ${coldStart.totalTimeMs ?? "?"} ms`);

  androidDevice = await startDevice(serial);
  page = await connect(androidDevice);

  const platform = { device, coldStartMs: coldStart.totalTimeMs };

  await runStep("platform capabilities", async () => {
    const capabilities = await expectInvoke("platform_capabilities");
    platform.capabilities = capabilities;
    for (const feature of ["export", "safExport", "notifications", "biometric", "backgroundSync"]) {
      if (!capabilities[feature]) {
        throw new Error(
          `the Android build does not offer ${feature}: ${JSON.stringify(capabilities)}`,
        );
      }
    }
  });

  await runStep("first-run setup", async () => {
    await expectHeading(page, "Set up your ledger");
    await page.getByLabel("Ledger name").fill("Household");
    await page.getByLabel("Emoji").fill("🐳");
    await page.getByLabel("Reporting currency").selectOption("CNY");
    await page.getByLabel("Time zone").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "Create ledger" }).click();
    await expectHeading(page, "Dashboard");
  });

  await runStep("notification permission and toggle", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    const section = page.getByRole("group", { name: "Notifications" });
    await section.waitFor();
    const checkbox = section.getByRole("checkbox");
    await checkbox.waitFor({ state: "visible", timeout: 30_000 });
    if (!(await checkbox.isChecked())) {
      await checkbox.click();
      await sleep(2_000);
      // The system permission dialog appears outside the WebView.
      const allowed = await waitForAllow(adb, 15_000);
      if (!allowed) {
        const texts = [...uiautomatorDump(adb).matchAll(/text="([^"]+)"/g)]
          .map((match) => match[1])
          .slice(0, 20);
        throw new Error(`the notification permission dialog did not appear: ${texts.join(" | ")}`);
      }
      await sleep(1_500);
    }
    const status = await expectInvoke("notification_status");
    platform.notifications = status;
    if (!status.enabled || !status.permissionGranted) {
      throw new Error(`notifications were not enabled: ${JSON.stringify(status)}`);
    }
  });

  await runStep("app lock and device-credential unlock", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    const section = page.getByRole("group", { name: "App lock" });
    await section.waitFor();
    const checkbox = section.getByRole("checkbox");
    await checkbox.waitFor({ state: "visible", timeout: 30_000 });
    if (await checkbox.isDisabled()) {
      throw new Error(`the app lock is unavailable: ${await section.innerText()}`);
    }
    if (!(await checkbox.isChecked())) {
      await checkbox.click();
      await sleep(1_000);
    }
    const status = await expectInvoke("app_lock_status");
    platform.appLock = status;
    if (!status.enabled || !status.available) {
      throw new Error(`the app lock was not enabled: ${JSON.stringify(status)}`);
    }

    // Leaving the task locks the app through the native hook.
    await page.getByRole("link", { name: "Overview" }).click();
    keyevent(adb, 3);
    await sleep(3_000);
    adb("shell", "am", "start", "-n", activityName);
    await sleep(3_000);
    await expectHeading(page, "Bluewhale is locked");
    await page.getByRole("button", { name: "Unlock" }).click();
    await sleep(2_500);
    inputText(adb, pin);
    await sleep(500);
    keyevent(adb, 66);
    await expectHeading(page, "Dashboard", 30_000);
    const unlocked = await expectInvoke("app_lock_status");
    if (unlocked.locked) {
      throw new Error("the ledger is still locked after the credential prompt");
    }
  });

  await runStep("Storage Access Framework export", async () => {
    await page.getByRole("link", { name: "Settings" }).click();
    const section = page.getByRole("group", { name: "Export" });
    await section.waitFor();
    await section.getByRole("button", { name: "Export ledger" }).click();
    await sleep(2_500);
    let saved = false;
    const deadline = Date.now() + 30_000;
    while (!saved && Date.now() < deadline) {
      saved = tapByResourceId(adb, "android:id/button1") || tapByText(adb, "SAVE");
      if (!saved) {
        await sleep(1_000);
      }
    }
    if (!saved) {
      throw new Error(
        `the document picker did not show a save button: ${tolerant("shell", "dumpsys", "window").slice(-300)}`,
      );
    }
    await sleep(2_000);
    const listing = adb("shell", "ls", "/sdcard/Download");
    const name = listing
      .split(/\r?\n/)
      .map((line) => line.trim())
      .find((line) => line.startsWith("bluewhale-") && line.endsWith(".json"));
    if (!name) {
      throw new Error(`no export file was written: ${listing}`);
    }
    const pulled = join(artifacts, name);
    execFileSync(adbPath, ["-s", serial, "pull", `/sdcard/Download/${name}`, pulled], {
      encoding: "utf8",
    });
    const raw = await readFile(pulled, "utf8");
    const document = JSON.parse(raw);
    platform.export = {
      name,
      bytes: Buffer.byteLength(raw),
      transactions: document.transactions?.length ?? null,
    };
    if (document.export_version !== 1 || document.profile?.name !== "Household") {
      throw new Error(
        `the export document is unexpected: ${JSON.stringify({ export_version: document.export_version, profile: document.profile?.name })}`,
      );
    }
    // The picker may append a suffix for a name that already exists, so quote
    // the path for the device shell.
    adb("shell", `rm "/sdcard/Download/${name}"`);
    await writeFile(join(artifacts, "export.json"), `${JSON.stringify(document, null, 2)}\n`);
  });

  await runStep("restoring the device state", async () => {
    await expectInvoke("notification_set_enabled", { enabled: false });
    const settings = await expectInvoke("device_settings");
    await expectInvoke("device_settings_update", {
      settings: { ...settings, appLockEnabled: false },
    });
    tolerant("shell", "locksettings", "clear", "--old", pin);
    tolerant("shell", "locksettings", "set-disabled", "true");
    await sleep(500);
  });

  await writeFile(
    join(artifacts, "platform-run.json"),
    `${JSON.stringify({ ...platform, steps: completed }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} platform steps passed`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  await androidDevice?.close?.();
}

/** Taps the permission dialog's allow button while it is visible. */
async function waitForAllow(adb, timeout) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (tapByText(adb, "Allow") || tapByText(adb, "允许")) {
      return true;
    }
    await sleep(1_000);
  }
  return false;
}
