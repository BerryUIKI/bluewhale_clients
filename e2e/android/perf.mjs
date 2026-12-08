// Performance check for a large ledger on Android.
//
// Seeds a synthetic ledger with 10,000 entries through the debug-only
// `debug_seed_transactions` command, restarts the process, and measures the
// dashboard, the transaction list, a search, and paging. The numbers are
// recorded in `perf.json` and compared with generous regression budgets; raise
// the budgets (or the flags) only with a measured reason.
//
//     node e2e/android/perf.mjs --serial emulator-5554
//
// The runner clears the application data first, so it must not be pointed at
// a device that holds real data.
import { mkdir, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import {
  applicationPid,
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
import { expectHeading, expectText, screenshot, sleep } from "../support.mjs";

const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
const artifacts = join(repoRoot, "e2e", "android", "artifacts");
await mkdir(artifacts, { recursive: true });

const argumentsList = process.argv.slice(2);
function option(name) {
  const index = argumentsList.indexOf(name);
  return index >= 0 ? argumentsList[index + 1] : undefined;
}
function numberOption(name, fallback) {
  const value = option(name);
  return value === undefined ? fallback : Number(value);
}

const adbPath = option("--adb") ?? process.env.ADB ?? "adb";
prepareAdbEnvironment(adbPath);
let serial = resolveSerial(adbPath, option("--serial") ?? process.env.ANDROID_SERIAL ?? null);
const adb = createAdb(adbPath, serial);
const adbTolerantly = createTolerantAdb(adb);

const entryCount = numberOption("--entries", 10_000);
const budgets = {
  seed: numberOption("--max-seed", 180_000),
  dashboard: numberOption("--max-dashboard", 8_000),
  list: numberOption("--max-list", 8_000),
  search: numberOption("--max-search", 8_000),
  showMore: numberOption("--max-show-more", 4_000),
  pssMb: numberOption("--max-pss-mb", 600),
};

const timings = {};
function record(name, milliseconds) {
  timings[name] = Math.round(milliseconds);
  console.log(`android: ${name} ${timings[name]} ms`);
}
async function timed(name, action) {
  const started = performance.now();
  const value = await action();
  record(name, performance.now() - started);
  return value;
}
function checkBudget(name, budget, unit = "ms") {
  const value = timings[name];
  if (value === undefined) {
    throw new Error(`the ${name} timing was not recorded`);
  }
  if (value > budget) {
    throw new Error(`${name} took ${value} ${unit}, above the ${budget} ${unit} budget`);
  }
}

function memoryKilobytes() {
  const output = adb("shell", "dumpsys", "meminfo", packageName);
  const match = /TOTAL PSS:\s*(\d+)/.exec(output);
  if (!match) {
    throw new Error("dumpsys meminfo did not report a total PSS");
  }
  return Number(match[1]);
}

let androidDevice = null;
let completed = 0;

async function runStep(name, action) {
  process.stdout.write(`- ${name} …\n`);
  const started = performance.now();
  try {
    await action();
    completed += 1;
    process.stdout.write(`  ok (${Math.round(performance.now() - started)} ms)\n`);
  } catch (error) {
    process.stdout.write("  failed\n");
    if (page) {
      await screenshot(page, artifacts, `perf-${name.replace(/[^a-z0-9]+/gi, "-")}`);
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${adbTolerantly("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

let page = null;

try {
  await waitForBoot(adb);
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

  if (!isInstalled(adb)) {
    throw new Error(
      `${packageName} is not installed; run android/build-debug.ps1 and install the debug APK first`,
    );
  }
  adb("shell", "pm", "clear", packageName);

  androidDevice = await startDevice(serial);

  await runStep("first-run setup", async () => {
    await timed("coldStart", async () => {
      launch(adb);
      page = await connect(androidDevice, 120_000, adb);
      await expectHeading(page, "Set up your ledger");
    });
    await page.getByLabel("Ledger name").fill("Household");
    await page.getByLabel("Emoji").fill("🐳");
    await page.getByLabel("Reporting currency").selectOption("CNY");
    await page.getByLabel("Time zone").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "Create ledger" }).click();
    await page.getByRole("link", { name: "Transactions" }).waitFor();
    await expectHeading(page, "Dashboard");
  });

  await runStep(`seeding ${entryCount} entries`, async () => {
    await timed("seed", async () => {
      const created = await page.evaluate(async (count) => {
        const result = await globalThis.__TAURI_INTERNALS__.invoke("debug_seed_transactions", {
          count,
        });
        return result.created;
      }, entryCount);
      if (created !== entryCount) {
        throw new Error(`the command reported ${created} entries`);
      }
    });
    checkBudget("seed", budgets.seed);
    // The seeding call blocks the IPC thread that every other command shares;
    // the interface must come back once it returns.
    await timed("afterSeed", async () => {
      await page.getByRole("link", { name: "Overview" }).click();
      await expectHeading(page, "Overview", 30_000);
    });
  });

  await runStep("cold start with a large ledger", async () => {
    page = null;
    // The driver caches the WebViews it has seen; drop the device so the
    // relaunched application is discovered with a fresh page target.
    await androidDevice?.close().catch(() => {});
    androidDevice = null;
    adb("shell", "am", "force-stop", packageName);
    await sleep(1_000);
    if (applicationPid(adb) !== null) {
      throw new Error("the process is still running after force-stop");
    }
    const start = await timed("startCommand", async () => launch(adb));
    console.log(`android: am start -W total ${start.totalTimeMs ?? "?"} ms`);
    timings.startCommand = start.totalTimeMs ?? timings.startCommand;
    androidDevice = await startDevice(serial);
    await timed("dashboard", async () => {
      page = await connect(androidDevice, 120_000, adb);
      // The profile card and the dashboard content are separate queries; the
      // dashboard is usable when its balances are on screen.
      await expectHeading(page, "Household", 60_000);
      await expectHeading(page, "Balances", 60_000);
    });
    checkBudget("dashboard", budgets.dashboard);
    const layout = await page.evaluate(() => ({
      height: globalThis.document.documentElement.scrollHeight,
      rows: globalThis.document.querySelectorAll("li").length,
    }));
    timings.dashboardHeight = layout.height;
    console.log(`android: dashboard ${layout.height} px tall, ${layout.rows} list rows`);
  });

  await runStep("listing 10,000 entries", async () => {
    const rows = await timed("list", async () => {
      await page.getByRole("link", { name: "Transactions" }).click();
      await expectHeading(page, "Transactions", 60_000);
      await page.getByRole("listitem").first().waitFor({ state: "visible", timeout: 60_000 });
      return page.getByRole("listitem").count();
    });
    checkBudget("list", budgets.list);
    // The list renders one page of entries; rendering all of them is what this
    // budget protects against.
    if (rows > 200) {
      throw new Error(`the list rendered ${rows} rows at once`);
    }
    console.log(`android: list rendered ${rows} rows`);
  });

  await runStep("searching the large ledger", async () => {
    await timed("search", async () => {
      await page.getByLabel("Search").fill("Synthetic entry 9000");
      await expectText(page, "Synthetic entry 9000", 60_000);
    });
    checkBudget("search", budgets.search);
    const rows = await page.getByRole("listitem").count();
    if (rows !== 1) {
      throw new Error(`the search returned ${rows} rows`);
    }
  });

  await runStep("clearing the search and paging", async () => {
    await timed("clearFilters", async () => {
      await page.getByRole("button", { name: "Clear filters" }).click();
      await page.getByRole("listitem").nth(99).waitFor({ state: "visible", timeout: 60_000 });
    });
    const before = await page.getByRole("listitem").count();
    const after = await timed("showMore", async () => {
      await page.getByRole("button", { name: /Show \d+ more/ }).click();
      await page.getByRole("listitem").nth(before).waitFor({ state: "visible", timeout: 60_000 });
      return page.getByRole("listitem").count();
    });
    checkBudget("showMore", budgets.showMore);
    if (after <= before) {
      throw new Error(`paging did not add rows (${before} before, ${after} after)`);
    }
    console.log(`android: paging rendered ${before} → ${after} rows`);
  });

  await runStep("memory", async () => {
    const kilobytes = memoryKilobytes();
    const megabytes = Math.round(kilobytes / 1024);
    console.log(`android: total PSS ${megabytes} MB`);
    timings.pssMb = megabytes;
    if (megabytes > budgets.pssMb) {
      throw new Error(`the process used ${megabytes} MB, above the ${budgets.pssMb} MB budget`);
    }
  });

  await writeFile(
    join(artifacts, "perf.json"),
    `${JSON.stringify({ device, entries: entryCount, timings, budgets, steps: completed }, null, 2)}\n`,
  );
  console.log(`\nandroid: ${completed} steps passed`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  await androidDevice?.close?.();
}
