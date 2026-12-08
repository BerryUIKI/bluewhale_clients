// End-to-end checks for the Android application.
//
// Build and install the x86_64 debug APK first (android/build-debug.ps1), boot
// the emulator, and run this script with `adb` on PATH (or ADB pointing at it):
//
//     node e2e/android/run.mjs --serial emulator-5554
//
// The runner clears the application data, starts the package, and drives the
// shared offline flows through Playwright's Android WebView support, which
// connects to the WebView's DevTools socket over adb. It also checks the
// hardware back button, kills the process with `am force-stop` and reopens the
// ledger, and records the ledger files on the device. Sync is covered by its
// own runtime tests and needs a server.
import { execFileSync } from "node:child_process";
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { _android } from "playwright-core";
import { runOfflineFlows } from "../flows.mjs";
import { expectHeading, expectText, screenshot, sleep } from "../support.mjs";

const packageName = "com.berryui.bluewhale";
const activityName = `${packageName}/.MainActivity`;
const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const artifacts = join(repoRoot, "e2e", "android", "artifacts");
await mkdir(artifacts, { recursive: true });

const argumentsList = process.argv.slice(2);
function option(name) {
  const index = argumentsList.indexOf(name);
  return index >= 0 ? argumentsList[index + 1] : undefined;
}

const adbPath = option("--adb") ?? process.env.ADB ?? "adb";
let serial = option("--serial") ?? process.env.ANDROID_SERIAL ?? null;

// Playwright's Android driver runs adb itself; give it the same binary the
// runner uses.
if (adbPath.includes("/") || adbPath.includes("\\")) {
  process.env.PATH = `${dirname(adbPath)};${process.env.PATH}`;
  if (!process.env.ANDROID_HOME) {
    process.env.ANDROID_HOME = dirname(dirname(adbPath));
  }
}

function adb(...command) {
  const fullArguments = serial ? ["-s", serial, ...command] : command;
  return execFileSync(adbPath, fullArguments, { encoding: "utf8", timeout: 120_000 }).trim();
}

function adbTolerantly(...command) {
  try {
    return adb(...command);
  } catch (error) {
    return `<failed: ${error?.message ?? error}>`;
  }
}

const attached = execFileSync(adbPath, ["devices"], { encoding: "utf8" })
  .split(/\r?\n/)
  .slice(1)
  .map((line) => line.trim())
  .filter((line) => line.length > 0)
  .map((line) => line.split(/\s+/))
  .filter((parts) => parts[1] === "device")
  .map((parts) => parts[0]);
if (serial === null) {
  if (attached.length !== 1) {
    throw new Error(`select a device with --serial; attached: ${attached.join(", ") || "none"}`);
  }
  serial = attached[0];
} else if (!attached.includes(serial)) {
  throw new Error(`device ${serial} is not attached; attached: ${attached.join(", ") || "none"}`);
}
console.log(`android: using ${adbPath} for ${serial}`);

async function waitForBoot(timeout = 180_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (adb("shell", "getprop", "sys.boot_completed").trim() === "1") {
      return;
    }
    await sleep(2_000);
  }
  throw new Error("the device did not finish booting");
}

function isInstalled() {
  try {
    return adb("shell", "pm", "path", packageName).startsWith("package:");
  } catch {
    return false;
  }
}

function launch() {
  const output = adb("shell", "am", "start", "-W", "-n", activityName);
  const total = /TotalTime:\s*(\d+)/.exec(output);
  return { totalTimeMs: total ? Number(total[1]) : null };
}

function applicationPid() {
  try {
    const value = adb("shell", "pidof", packageName).trim();
    return value.length > 0 ? value.split(/\s+/)[0] : null;
  } catch {
    return null;
  }
}

// A release build is not debuggable, so `run-as` cannot read its data
// directory. The same flows run there; only this file check needs a debug
// package.
function isDebuggable() {
  try {
    return adb("shell", "run-as", packageName, "id").startsWith("uid=");
  } catch {
    return false;
  }
}

let androidDevice = null;
let webView = null;
let connected = null;
let completed = 0;

/** Opens a Playwright handle on the selected device. */
async function startDevice() {
  const device = (await _android.devices()).find((candidate) => candidate.serial() === serial);
  if (!device) {
    throw new Error(`Playwright did not find the device ${serial}`);
  }
  androidDevice = device;
  return device;
}

/** Connects to the running WebView and returns its Playwright page. */
async function connect(timeout = 120_000) {
  const deadline = Date.now() + timeout;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      webView = await androidDevice.webView({ pkg: packageName }, { timeout: 30_000 });
      console.log("android: WebView found");
      // A freshly started WebView can accept the socket before its page
      // target is attached; `page()` waits for that event without a timeout,
      // so race it and retry instead of blocking the run.
      const page = await Promise.race([webView.page(), sleep(10_000).then(() => undefined)]);
      console.log(`android: page ${page ? "ready" : "missing"}`);
      if (page) {
        connected = { page };
        await page
          .locator("body")
          .waitFor({ state: "attached", timeout: 15_000 })
          .catch(() => {});
        return page;
      }
      lastError = new Error("the WebView exposed no page yet");
      // The driver keeps the web view it saw; when it connected before the
      // page target existed, reopen the device so the next attempt attaches to
      // a web view that has a page.
      await androidDevice?.close().catch(() => {});
      androidDevice = null;
      await startDevice();
    } catch (error) {
      lastError = error;
    }
    await sleep(1_000);
  }
  throw new Error(`could not connect to the application WebView: ${lastError}`);
}

async function runStep(name, action) {
  process.stdout.write(`- ${name} …\n`);
  try {
    await action(connected.page);
    completed += 1;
    process.stdout.write("  ok\n");
  } catch (error) {
    process.stdout.write("  failed\n");
    if (connected?.page) {
      await screenshot(connected.page, artifacts, name.replace(/[^a-z0-9]+/gi, "-"));
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${adbTolerantly("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

try {
  await waitForBoot();
  const device = {
    serial,
    model: adb("shell", "getprop", "ro.product.model"),
    release: adb("shell", "getprop", "ro.build.version.release"),
    sdk: adb("shell", "getprop", "ro.build.version.sdk"),
    abi: adb("shell", "getprop", "ro.product.cpu.abi"),
    size: adb("shell", "wm", "size"),
    density: adb("shell", "wm", "density"),
  };
  console.log(
    `android: ${device.model} · Android ${device.release} (API ${device.sdk}) · ${device.abi} · ${device.size} · ${device.density}`,
  );

  if (!isInstalled()) {
    throw new Error(
      `${packageName} is not installed; run android/build-debug.ps1 and install the debug APK first`,
    );
  }
  adb("shell", "pm", "clear", packageName);

  await startDevice();

  const coldStart = launch();
  console.log(`android: cold start ${coldStart.totalTimeMs ?? "?"} ms`);
  console.log("android: connecting to the WebView");
  const page = await connect();
  console.log("android: connected");

  await runOfflineFlows(page, {
    runStep,
    keyboardShortcuts: false,
    compositionInput: false,
  });

  await runStep("hardware back navigation", async () => {
    await page.getByRole("link", { name: "Reports" }).click();
    await expectHeading(page, "Reports");
    adb("shell", "input", "keyevent", "4");
    await expectHeading(page, "Sync");
  });

  let warmStart = null;
  await runStep("reopening after the process is killed", async () => {
    connected = null;
    // The driver caches the web views it has seen; drop the device so the
    // relaunched application is discovered with a fresh page target.
    await androidDevice?.close().catch(() => {});
    androidDevice = null;
    adb("shell", "am", "force-stop", packageName);
    await sleep(1_000);
    if (applicationPid() !== null) {
      throw new Error("the process is still running after force-stop");
    }
    warmStart = launch();
    console.log(`\nandroid: warm start ${warmStart.totalTimeMs ?? "?"} ms`);
    await startDevice();
    const reopened = await connect();
    await expectHeading(reopened, "Dashboard");
    // The ledger switcher keeps an <option> with the same name, so match the
    // profile card's heading rather than raw text.
    await expectHeading(reopened, "Home");
    await reopened.getByRole("link", { name: "Transactions" }).click();
    await expectText(reopened, "Lunch with Alex");
  });

  const debuggable = isDebuggable();
  if (debuggable) {
    await runStep("ledger files on the device", async () => {
      const listing = adb("shell", "run-as", packageName, "ls", "-lR", "ledgers");
      await writeFile(join(artifacts, "device-data.txt"), `${listing}\n`);
      for (const file of ["ledger.db", "ledger.key"]) {
        if (!listing.includes(file)) {
          throw new Error(`${file} is missing from the application data:\n${listing}`);
        }
      }
    });
  } else {
    console.log("- ledger files on the device … skipped, the package is not debuggable");
  }

  await writeFile(
    join(artifacts, "android-run.json"),
    `${JSON.stringify({ device, coldStartMs: coldStart.totalTimeMs, warmStartMs: warmStart?.totalTimeMs, steps: completed, debuggable }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} steps passed`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  await androidDevice?.close?.();
}
