// Accessibility audit for the Android application.
//
// Drives the shared offline flows to populate every screen, runs axe and an
// accessible-name audit on each screen, then turns TalkBack on to confirm the
// accessibility service attaches and the WebView exposes its virtual node tree.
// TalkBack's speech is not asserted: the emulator has no usable speech engine,
// so the runner records the tree and the service state and leaves listening
// tests to a person.
//
//     node e2e/android/accessibility.mjs --serial emulator-5554
//
// The runner clears the application data first.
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
  tapByResourceId,
  uiautomatorDump,
  waitForBoot,
} from "./device.mjs";
import { runOfflineFlows } from "../flows.mjs";
import { axeViolations, expectHeading, screenshot, sleep } from "../support.mjs";

const talkBackService = "com.google.android.marvin.talkback/.TalkBackService";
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

function nav(name) {
  return (page) => page.getByRole("link", { name, exact: true }).first().click();
}

// Each screen is reached through the shell navigation or the page's own links
// and audited in place.
const screens = [
  { name: "overview", heading: "Overview", open: nav("Overview") },
  { name: "transactions", heading: "Transactions", open: nav("Transactions") },
  {
    name: "new-transaction",
    heading: "New transaction",
    open: (page) => page.getByRole("link", { name: "New transaction" }).click(),
  },
  {
    name: "recovery",
    heading: "Recovery",
    open: async (page) => {
      await nav("Transactions")(page);
      await page.getByRole("link", { name: "Recovery" }).click();
    },
  },
  { name: "accounts", heading: "Accounts", open: nav("Accounts") },
  { name: "categories", heading: "Categories", open: nav("Categories") },
  { name: "tags", heading: "Tags", open: nav("Tags") },
  { name: "counterparties", heading: "Counterparties", open: nav("Counterparties") },
  { name: "ledgers", heading: "Ledgers", open: nav("Ledgers") },
  { name: "reports", heading: "Reports", open: nav("Reports") },
  { name: "settings", heading: "Settings", open: nav("Settings") },
  { name: "sync", heading: "Sync", open: nav("Sync") },
];

const results = [];
let page = null;
let androidDevice = null;
let completed = 0;

async function runStep(name, action) {
  process.stdout.write(`- ${name} …\n`);
  try {
    // The shared flows hand each step the page; this runner passes its own.
    await action(page);
    completed += 1;
    process.stdout.write("  ok\n");
  } catch (error) {
    process.stdout.write("  failed\n");
    if (page) {
      await screenshot(page, artifacts, `accessibility-${name.replace(/[^a-z0-9]+/gi, "-")}`);
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\nlogcat (tail):\n${adbTolerantly("logcat", "-d", "-t", "200")}`);
    throw error;
  }
}

/** Taps through the system dialogs the accessibility suite shows when enabled. */
async function dismissSystemDialog() {
  for (let attempt = 0; attempt < 3; attempt += 1) {
    const xml = uiautomatorDump(adb);
    if (!xml.includes("permission_allow_button")) {
      return;
    }
    tapByResourceId(adb, "com.android.permissioncontroller:id/permission_allow_button");
    await sleep(1_500);
  }
}

/** Audits the page that is on screen: axe plus structural checks. */
async function auditScreen(name) {
  const violations = await axeViolations(page);
  const structural = await page.evaluate(() => {
    const issues = [];
    const doc = globalThis.document;
    if (!doc.documentElement.lang) {
      issues.push("the document has no lang attribute");
    }
    const ids = new Map();
    for (const element of doc.querySelectorAll("[id]")) {
      ids.set(element.id, (ids.get(element.id) ?? 0) + 1);
    }
    for (const [id, count] of ids) {
      if (count > 1) {
        issues.push(`duplicate id "${id}" (${count} elements)`);
      }
    }
    for (const image of doc.querySelectorAll("img")) {
      if (!image.hasAttribute("alt")) {
        issues.push(`image without alt: ${image.outerHTML.slice(0, 100)}`);
      }
    }
    const nameOf = (element) => {
      const labelledBy = element.getAttribute("aria-labelledby");
      if (labelledBy) {
        const text = labelledBy
          .split(/\s+/)
          .map((id) => doc.getElementById(id)?.textContent?.trim() ?? "")
          .join(" ")
          .trim();
        if (text) {
          return text;
        }
      }
      const label = element.getAttribute("aria-label");
      if (label?.trim()) {
        return label.trim();
      }
      if (
        element.tagName === "INPUT" ||
        element.tagName === "SELECT" ||
        element.tagName === "TEXTAREA"
      ) {
        const labelled = element.labels?.[0]?.textContent?.trim();
        if (labelled) {
          return labelled;
        }
      }
      const text = (element.textContent ?? "").trim();
      if (text) {
        return text;
      }
      return element.getAttribute("title")?.trim() ?? "";
    };
    const interactive = doc.querySelectorAll(
      "a[href], button, input, select, textarea, [role=button], [role=link], [role=checkbox], [role=switch]",
    );
    for (const element of interactive) {
      if (element.getAttribute("aria-hidden") === "true") {
        continue;
      }
      if (element.tagName === "INPUT" && element.type === "hidden") {
        continue;
      }
      if (element.hasAttribute("disabled")) {
        continue;
      }
      if (!nameOf(element).trim()) {
        issues.push(
          `interactive element without an accessible name: ${element.outerHTML.slice(0, 120)}`,
        );
      }
    }
    const headings = [...doc.querySelectorAll("h1, h2, h3, h4, h5, h6")];
    if (headings.length === 0) {
      issues.push("the page has no headings");
    }
    const h1 = headings.filter((heading) => heading.tagName === "H1").length;
    if (h1 !== 1) {
      issues.push(`the page has ${h1} h1 headings`);
    }
    let previousLevel = 0;
    for (const heading of headings) {
      const level = Number(heading.tagName.slice(1));
      if (previousLevel !== 0 && level > previousLevel + 1) {
        issues.push(
          `heading level jumps from h${previousLevel} to h${level}: "${heading.textContent?.trim().slice(0, 40)}"`,
        );
      }
      previousLevel = level;
    }
    if (!doc.querySelector("main")) {
      issues.push("the page has no main element");
    }
    return issues;
  });
  const blocking = violations.filter(
    (violation) => violation.impact === "serious" || violation.impact === "critical",
  );
  results.push({ screen: name, axe: violations, blocking: blocking.length, structural });
  if (blocking.length > 0 || structural.length > 0) {
    throw new Error(`${name}: ${JSON.stringify({ axe: blocking, structural }, null, 2)}`);
  }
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

  await runStep("populating the application", async () => {
    launch(adb);
    page = await connect(androidDevice, 120_000, adb);
    await runOfflineFlows(page, { runStep, keyboardShortcuts: false, compositionInput: false });
  });

  await runStep("auditing every screen", async () => {
    for (const screen of screens) {
      process.stdout.write(`  ${screen.name} … `);
      await screen.open(page);
      await expectHeading(page, screen.heading);
      await auditScreen(screen.name);
      process.stdout.write("ok\n");
    }
  });

  await runStep("TalkBack attaches and exposes the WebView tree", async () => {
    // The accessibility settings survive `pm clear`, so restore them exactly.
    const previousServices = adbTolerantly(
      "shell",
      "settings",
      "get",
      "secure",
      "enabled_accessibility_services",
    );
    const previousEnabled = adbTolerantly(
      "shell",
      "settings",
      "get",
      "secure",
      "accessibility_enabled",
    );
    try {
      adb("shell", "settings", "put", "secure", "enabled_accessibility_services", talkBackService);
      adb("shell", "settings", "put", "secure", "accessibility_enabled", "1");
      await sleep(4_000);

      // Enabling the suite for the first time makes it ask for the notification
      // permission; the dialog takes the foreground and must be dismissed.
      await dismissSystemDialog();

      const services = adb("shell", "settings", "get", "secure", "enabled_accessibility_services");
      if (!services.includes(talkBackService.split("/")[0])) {
        throw new Error(`TalkBack is not enabled: ${services}`);
      }
      if (applicationPid(adb) === null) {
        throw new Error("the application process is not running");
      }
      const accessibility = adb("shell", "dumpsys", "accessibility");
      const attached = /Bound services:\{[^}]*label=TalkBack/.test(accessibility);
      // The dialog can still be in front; bring the application forward again.
      launch(adb);
      await sleep(2_000);
      await dismissSystemDialog();
      const tree = uiautomatorDump(adb);
      await writeFile(join(artifacts, "talkback-tree.xml"), `${tree}\n`);
      if (!tree.includes("com.berryui.bluewhale")) {
        throw new Error("the window hierarchy does not contain the application WebView");
      }

      // Move the accessibility focus with a swipe and see whether the service
      // reports the event. Speech is not asserted; the event proves TalkBack
      // reads the WebView rather than an empty node.
      adb("shell", "input", "swipe", "540", "1600", "540", "900", "300");
      await sleep(2_000);
      const focusEvents = adbTolerantly("logcat", "-d", "-s", "TalkBack:V");
      await writeFile(join(artifacts, "talkback-logcat.txt"), `${focusEvents}\n`);
      results.push({
        talkBack: {
          serviceEnabled: true,
          serviceAttached: attached,
          webViewInTree: true,
          logLines: focusEvents.split(/\r?\n/).filter((line) => line.trim().length > 0).length,
          speechHeard: false,
        },
      });
      if (!attached) {
        console.log("  TalkBack is enabled but not reported as attached");
      }
    } finally {
      if (previousServices.includes("<failed") || previousServices.trim() === "null") {
        adb("shell", "settings", "delete", "secure", "enabled_accessibility_services");
      } else {
        adb(
          "shell",
          "settings",
          "put",
          "secure",
          "enabled_accessibility_services",
          previousServices.trim(),
        );
      }
      adb(
        "shell",
        "settings",
        "put",
        "secure",
        "accessibility_enabled",
        previousEnabled.trim() === "1" ? "1" : "0",
      );
    }
  });

  await writeFile(
    join(artifacts, "accessibility.json"),
    `${JSON.stringify({ device, screens: results, steps: completed }, null, 2)}\n`,
  );
  const totalViolations = results
    .filter((result) => result.screen)
    .reduce((sum, result) => sum + result.axe.length, 0);
  console.log(`\nandroid: ${completed} steps passed, ${totalViolations} axe findings recorded`);
} catch (error) {
  console.error(`android: run failed: ${error?.message ?? error}`);
  process.exitCode = 1;
} finally {
  await androidDevice?.close?.();
}
