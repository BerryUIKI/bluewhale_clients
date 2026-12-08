// Display matrix check for the Android application.
//
// Switches the emulator to a 360 dp portrait screen and to landscape at the
// same width, restarts the application, and audits the primary screens in
// English and Simplified Chinese for horizontal overflow, elements outside the
// viewport, and blocking accessibility violations. The original size, density,
// and rotation are restored at the end.
//
//     node e2e/android/matrix.mjs --serial emulator-5554
//
// The runner clears the application data first.
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  connect,
  createAdb,
  createTolerantAdb,
  isInstalled,
  launch,
  packageName,
  prepareAdbEnvironment,
  resolveSerial,
  startDevice,
  waitForBoot,
} from "./device.mjs";
import { axeViolations, expectHeading, screenshot, sleep } from "../support.mjs";

const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const artifacts = join(repoRoot, "e2e", "android", "artifacts");
await mkdir(artifacts, { recursive: true });

const argumentsList = process.argv.slice(2);
function option(name) {
  const index = argumentsList.indexOf(name);
  return index >= 0 ? argumentsList[index + 1] : undefined;
}

const adbPath = option("--adb") ?? process.env.ADB ?? "adb";
prepareAdbEnvironment(adbPath);
const serial = resolveSerial(adbPath, option("--serial") ?? process.env.ANDROID_SERIAL ?? null);
const adb = createAdb(adbPath, serial);
const adbTolerantly = createTolerantAdb(adb);

const labels = {
  en: {
    overview: "Overview",
    transactions: "Transactions",
    newTransaction: "New transaction",
    reports: "Reports",
    settings: "Settings",
    sync: "Sync",
  },
  "zh-Hans": {
    overview: "概览",
    transactions: "交易",
    newTransaction: "新建交易",
    reports: "报表",
    settings: "设置",
    sync: "同步",
  },
};

const matrix = [
  { name: "portrait-360-zh", rotation: 0, language: "zh-Hans" },
  { name: "portrait-360-en", rotation: 0, language: "en" },
  { name: "landscape-360-zh", rotation: 1, language: "zh-Hans" },
  { name: "landscape-360-en", rotation: 1, language: "en" },
];

const results = [];
let page = null;
let androidDevice = null;
let completed = 0;

async function runStep(name, action) {
  process.stdout.write(`- ${name} …\n`);
  try {
    await action();
    completed += 1;
    process.stdout.write("  ok\n");
  } catch (error) {
    process.stdout.write("  failed\n");
    if (page) {
      await screenshot(page, artifacts, `matrix-${name.replace(/[^a-z0-9]+/gi, "-")}`);
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${adbTolerantly("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

/** Runs the layout audit on the screen that is on display. */
async function auditScreen(screen) {
  const axe = await axeViolations(page);
  const findings = await page.evaluate(() => {
    const doc = globalThis.document;
    const issues = [];
    const viewportWidth = doc.documentElement.clientWidth;
    const viewportHeight = doc.documentElement.clientHeight;
    const overflow = doc.documentElement.scrollWidth - viewportWidth;
    if (overflow > 1) {
      issues.push(`horizontal scroll of ${overflow} px`);
    }
    const outside = [];
    for (const element of doc.querySelectorAll("body *")) {
      const rect = element.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) {
        continue;
      }
      if (rect.right > viewportWidth + 1 || rect.left < -1) {
        outside.push(
          `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 24)}" ${Math.round(rect.left)}–${Math.round(rect.right)}`,
        );
      }
    }
    if (outside.length > 0) {
      issues.push(
        `elements outside the ${viewportWidth} px viewport: ${outside.slice(0, 3).join("; ")}`,
      );
    }
    // A form whose fields are wider than the screen cannot be used without
    // horizontal scrolling.
    for (const element of doc.querySelectorAll("input, select, textarea, button")) {
      const rect = element.getBoundingClientRect();
      if (rect.width > viewportWidth + 1) {
        issues.push(
          `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 20)}" is ${Math.round(rect.width)} px wide`,
        );
      }
    }
    return { issues, viewportWidth, viewportHeight };
  });
  const blocking = axe.filter(
    (violation) => violation.impact === "serious" || violation.impact === "critical",
  );
  const result = {
    config: null,
    screen,
    viewport: { width: findings.viewportWidth, height: findings.viewportHeight },
    axe: axe.length,
    blocking,
    issues: findings.issues,
  };
  return result;
}

async function setLanguage(language) {
  await page.evaluate((value) => {
    globalThis.localStorage.setItem(
      "bluewhale.preferences.v1",
      JSON.stringify({ language: value, theme: "system" }),
    );
  }, language);
  await page.reload({ waitUntil: "domcontentloaded" });
  await expectHeading(page, labels[language].overview);
}

/** Applies one display configuration and reopens the application. */
async function applyConfig(config) {
  adb("shell", "settings", "put", "system", "accelerometer_rotation", "0");
  adb("shell", "settings", "put", "system", "user_rotation", String(config.rotation));
  adb("shell", "wm", "size", "720x1600");
  adb("shell", "wm", "density", "320");
  await sleep(1_000);
  await androidDevice?.close().catch(() => {});
  androidDevice = null;
  adb("shell", "am", "force-stop", packageName);
  await sleep(1_000);
  launch(adb);
  androidDevice = await startDevice(serial);
  page = await connect(androidDevice, 120_000, adb);
  await setLanguage(config.language);
}

/** Restores the emulator's original display and rotation settings. */
function restoreDisplay() {
  adbTolerantly("shell", "wm", "size", "reset");
  adbTolerantly("shell", "wm", "density", "reset");
  adbTolerantly("shell", "settings", "put", "system", "accelerometer_rotation", "1");
  adbTolerantly("shell", "settings", "put", "system", "user_rotation", "0");
}

const screens = ["overview", "transactions", "newTransaction", "reports", "settings", "sync"];

try {
  await waitForBoot(adb);
  const device = {
    serial,
    model: adb("shell", "getprop", "ro.product.model"),
    release: adb("shell", "getprop", "ro.build.version.release"),
    sdk: adb("shell", "getprop", "ro.build.version.sdk"),
    size: adb("shell", "wm", "size"),
    density: adb("shell", "wm", "density"),
  };
  console.log(
    `android: ${device.model} · Android ${device.release} (API ${device.sdk}) · ${device.size} · ${device.density}`,
  );

  if (!isInstalled(adb)) {
    throw new Error(
      `${packageName} is not installed; run android/build-debug.ps1 and install the debug APK first`,
    );
  }
  adb("shell", "pm", "clear", packageName);
  androidDevice = await startDevice(serial);

  await runStep("preparing a ledger", async () => {
    launch(adb);
    page = await connect(androidDevice, 120_000, adb);
    await expectHeading(page, "Set up your ledger");
    await page.getByLabel("Ledger name").fill("Household");
    await page.getByLabel("Emoji").fill("🐳");
    await page.getByLabel("Reporting currency").selectOption("CNY");
    await page.getByLabel("Time zone").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "Create ledger" }).click();
    await expectHeading(page, "Dashboard");
    const created = await page.evaluate(async () => {
      const result = await globalThis.__TAURI_INTERNALS__.invoke("debug_seed_transactions", {
        count: 5,
      });
      return result.created;
    });
    if (created !== 5) {
      throw new Error(`the command reported ${created} entries`);
    }
  });

  for (const config of matrix) {
    await runStep(`${config.name}`, async () => {
      await applyConfig(config);
      for (const screen of screens) {
        process.stdout.write(`  ${screen} … `);
        await page
          .getByRole("link", { name: labels[config.language][screen], exact: true })
          .first()
          .click();
        await expectHeading(page, labels[config.language][screen]);
        const result = await auditScreen(screen);
        result.config = config.name;
        results.push(result);
        if (result.blocking.length > 0 || result.issues.length > 0) {
          process.stdout.write("failed\n");
          throw new Error(
            `${config.name} ${screen}: ${JSON.stringify({ axe: result.blocking, issues: result.issues }, null, 2)}`,
          );
        }
        process.stdout.write(`ok (${result.viewport.width}×${result.viewport.height})\n`);
      }
    });
  }

  await runStep("restoring the display", async () => {
    restoreDisplay();
    await sleep(1_000);
    await androidDevice?.close().catch(() => {});
    androidDevice = null;
    adb("shell", "am", "force-stop", packageName);
    await sleep(1_000);
    launch(adb);
    androidDevice = await startDevice(serial);
    page = await connect(androidDevice, 120_000, adb);
    await expectHeading(page, "Overview");
    const size = adb("shell", "wm", "size");
    if (!size.includes("1080x2400")) {
      throw new Error(`the display was not restored: ${size}`);
    }
  });

  await writeFile(
    join(artifacts, "matrix.json"),
    `${JSON.stringify({ device, screens: results, steps: completed }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} steps passed`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  restoreDisplay();
  await androidDevice?.close?.();
}
