// Localization audit for the Android application.
//
// Starts the application in Simplified Chinese, creates a ledger through the
// Chinese setup screen (which also localizes the default account and category
// names), and audits every screen for layout overflow, untranslated English,
// and Chinese date, month, and amount formatting. It then switches back to
// English through the settings screen to confirm the preference still applies.
//
//     node e2e/android/localization.mjs --serial emulator-5554
//
// The runner clears the application data first. Entries are synthetic and are
// written through the debug-only seeding command.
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
import { axeViolations, expectHeading, expectText, screenshot } from "../support.mjs";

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

// Chinese names for the shell navigation and the pages reached through it.
function nav(name) {
  return (page) => page.getByRole("link", { name, exact: true }).first().click();
}
const screens = [
  { name: "overview", heading: "概览", open: nav("概览") },
  { name: "transactions", heading: "交易", open: nav("交易") },
  {
    name: "new-transaction",
    heading: "新建交易",
    open: (page) => page.getByRole("link", { name: "新建交易" }).click(),
  },
  {
    name: "recovery",
    heading: "恢复",
    open: async (page) => {
      await nav("交易")(page);
      await page.getByRole("link", { name: "恢复" }).click();
    },
  },
  { name: "accounts", heading: "账户", open: nav("账户") },
  { name: "categories", heading: "分类", open: nav("分类") },
  { name: "tags", heading: "标签", open: nav("标签") },
  { name: "counterparties", heading: "交易对手", open: nav("交易对手") },
  { name: "ledgers", heading: "账本", open: nav("账本") },
  { name: "reports", heading: "报表", open: nav("报表") },
  { name: "settings", heading: "设置", open: nav("设置") },
  { name: "sync", heading: "同步", open: nav("同步") },
];

// Words that are product names, data values, identifiers, or synthetic test
// data and may stay in Latin script inside a Chinese screen. Currency codes and
// time zone identifiers come from the ledger data, not from the interface.
const allowedLatin = [
  /Bluewhale/g,
  /\b[A-Z]{3}\b/g,
  /\bUTC\b/g,
  /\b(?:Africa|America|Antarctica|Asia|Atlantic|Australia|Europe|Indian|Pacific)\/[A-Za-z_]+/g,
  // File paths and ledger identifiers shown for support, not prose.
  /\/[A-Za-z0-9_.-]+(?:\/[A-Za-z0-9_.-]+){2,}/g,
  /\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/g,
  /Synthetic entry \d+/g,
  /\b(?:HTTPS|JSON|CSV|PDF|PIN|WebView|English)\b/g,
  // A URL scheme inside Chinese copy.
  /\bhttps?\b/gi,
];

/** Audits the screen on display for layout and language problems. */
async function auditScreen(name) {
  const axe = await axeViolations(page);
  const findings = await page.evaluate(
    (allowedSources) => {
      const doc = globalThis.document;
      const allowed = allowedSources.map((source) => new RegExp(source, "g"));
      const issues = [];
      const viewportWidth = doc.documentElement.clientWidth;
      const pageOverflow = doc.documentElement.scrollWidth - viewportWidth;
      if (pageOverflow > 1) {
        issues.push(`the page scrolls horizontally by ${pageOverflow} px`);
      }
      const wide = [];
      for (const element of doc.querySelectorAll("body *")) {
        const rect = element.getBoundingClientRect();
        if (rect.width === 0 || rect.height === 0) {
          continue;
        }
        if (rect.right > viewportWidth + 1 || rect.left < -1) {
          wide.push(
            `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 30)}" ${Math.round(rect.left)}–${Math.round(rect.right)}`,
          );
        }
      }
      if (wide.length > 0) {
        issues.push(`elements outside the viewport: ${wide.slice(0, 4).join("; ")}`);
      }
      const leaks = [];
      for (const line of (doc.body.innerText ?? "").split(/\r?\n/)) {
        const trimmed = line.trim();
        if (!trimmed) {
          continue;
        }
        let remainder = trimmed;
        for (const pattern of allowed) {
          remainder = remainder.replace(pattern, " ");
        }
        if (/[A-Za-z]{2,}/.test(remainder)) {
          leaks.push(trimmed);
        }
      }
      const htmlLang = doc.documentElement.lang;
      if (htmlLang !== "zh-Hans") {
        issues.push(`the document language is "${htmlLang}", expected "zh-Hans"`);
      }
      return { issues, leaks, htmlLang, pageOverflow };
    },
    allowedLatin.map((pattern) => pattern.source),
  );

  const blocking = axe.filter(
    (violation) => violation.impact === "serious" || violation.impact === "critical",
  );
  const failure = blocking.length > 0 || findings.issues.length > 0 || findings.leaks.length > 0;
  return {
    screen: name,
    axe: axe.length,
    blocking,
    issues: findings.issues,
    leaks: findings.leaks,
    failure,
  };
}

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
      await screenshot(page, artifacts, `localization-${name.replace(/[^a-z0-9]+/gi, "-")}`);
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${adbTolerantly("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

/** Switches the interface language through the persisted preference. */
async function setLanguage(language) {
  await page.evaluate((value) => {
    globalThis.localStorage.setItem(
      "bluewhale.preferences.v1",
      JSON.stringify({ language: value, theme: "system" }),
    );
  }, language);
  await page.reload({ waitUntil: "domcontentloaded" });
}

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

  await runStep("starting in Simplified Chinese", async () => {
    launch(adb);
    page = await connect(androidDevice, 120_000, adb);
    await expectHeading(page, "Set up your ledger");
    await setLanguage("zh-Hans");
    await expectHeading(page, "设置账本");
    await expectText(page, "账本会预置一个现金账户和几个可稍后编辑的分类。");
    const setup = await auditScreen("setup");
    results.push(setup);
    if (setup.failure) {
      throw new Error(
        `setup: ${JSON.stringify({ issues: setup.issues, leaks: setup.leaks }, null, 2)}`,
      );
    }
  });

  await runStep("creating a ledger through the Chinese setup", async () => {
    await page.getByLabel("账本名称").fill("家庭账本");
    await page.getByLabel("图标").fill("🐳");
    await page.getByLabel("记账货币").selectOption("CNY");
    await page.getByLabel("时区").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "创建账本" }).click();
    await page.getByRole("link", { name: "交易", exact: true }).waitFor();
    await expectHeading(page, "概览");
    // The seeded default names are localized at creation time.
    await expectText(page, "现金");
  });

  await runStep("seeding synthetic entries", async () => {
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

  await runStep("auditing the Chinese screens", async () => {
    for (const screen of screens) {
      process.stdout.write(`  ${screen.name} … `);
      await screen.open(page);
      await expectHeading(page, screen.heading);
      const result = await auditScreen(screen.name);
      results.push(result);
      if (result.failure) {
        process.stdout.write("failed\n");
        throw new Error(
          `${screen.name}: ${JSON.stringify({ axe: result.blocking, issues: result.issues, leaks: result.leaks }, null, 2)}`,
        );
      }
      process.stdout.write("ok\n");
    }
  });

  await runStep("Chinese dates, months, and amounts", async () => {
    await nav("交易")(page);
    await expectHeading(page, "交易");
    const text = await page.evaluate(() => globalThis.document.body.innerText);
    if (!/\d{4}年\d{1,2}月\d{1,2}日/.test(text)) {
      throw new Error("the transaction day headers are not in Chinese date format");
    }
    if (!/[−+]\d+\.\d{2} CNY/.test(text)) {
      throw new Error("the amount labels are not formatted as expected");
    }
    await nav("概览")(page);
    await expectHeading(page, "概览");
    const overview = await page.evaluate(() => globalThis.document.body.innerText);
    if (!/\d{4}年\d{1,2}月/.test(overview)) {
      throw new Error("the dashboard month is not in Chinese month format");
    }
    await nav("同步")(page);
    await expectHeading(page, "同步");
    await expectText(page, "上次同步");
    await expectText(page, "从未");
  });

  await runStep("switching back to English", async () => {
    await nav("设置")(page);
    await expectHeading(page, "设置");
    await page.getByRole("group", { name: "语言" }).getByRole("radio", { name: "English" }).check();
    await expectHeading(page, "Settings");
    await nav("Overview")(page);
    await expectHeading(page, "Overview");
    const english = await page.evaluate(() => globalThis.document.documentElement.lang);
    if (english !== "en") {
      throw new Error(`the document language is "${english}" after switching back`);
    }
  });

  await writeFile(
    join(artifacts, "localization.json"),
    `${JSON.stringify(
      {
        device,
        screens: results.map((result) => ({
          screen: result.screen,
          axe: result.axe,
          issues: result.issues,
          leaks: result.leaks,
        })),
        steps: completed,
      },
      null,
      2,
    )}\n`,
  );
  console.log(`\nandroid: ${completed} steps passed`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  await androidDevice?.close?.();
}
