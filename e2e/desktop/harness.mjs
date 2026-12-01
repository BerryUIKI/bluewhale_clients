// Shared helpers for the desktop end-to-end checks.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdtemp, readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const require = createRequire(import.meta.url);

export const repoRoot = fileURLToPath(new URL("../..", import.meta.url));
export const exePath = join(repoRoot, "target", "debug", "bluewhale-desktop.exe");

/** Creates an empty data directory for one run. */
export async function createDataDir(prefix = "bluewhale-e2e-") {
  return mkdtemp(join(tmpdir(), prefix));
}

/** Returns a free loopback port. */
export async function findPort() {
  return new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

/** Starts the built application with the CDP endpoint enabled. */
export function launchApp({ dataDir, port }) {
  const child = spawn(exePath, [], {
    env: {
      ...process.env,
      BLUEWHALE_DATA_DIR: dataDir,
      // Newer WebView2 builds only honor remote debugging when an explicit
      // user-data directory is present, so keep one beside the test data.
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --user-data-dir=${join(dataDir, "webview")}`,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  let output = "";
  child.stdout.on("data", (chunk) => {
    output += chunk.toString();
  });
  child.stderr.on("data", (chunk) => {
    output += chunk.toString();
  });
  return { child, log: () => output };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Connects to the running application and returns its page.
 *
 * The DevTools endpoint is polled first so a slow first start or a crashed
 * process produces a useful message rather than a bare connection error.
 */
export async function connectApp(port, { timeout = 240_000, app = null } = {}) {
  const deadline = Date.now() + timeout;
  let lastError = null;
  let endpointReady = false;
  let attempts = 0;
  while (Date.now() < deadline) {
    const exitCode = app?.child?.exitCode ?? null;
    if (exitCode !== null) {
      throw new Error(
        `the application exited with code ${exitCode}
${app?.log()?.slice(-4000) ?? ""}`,
      );
    }
    if (!endpointReady) {
      try {
        const response = await fetch(`http://127.0.0.1:${port}/json/version`);
        endpointReady = response.ok;
        lastError = endpointReady
          ? null
          : new Error(`the DevTools endpoint answered ${response.status}`);
      } catch (error) {
        lastError = error;
      }
    }
    if (endpointReady) {
      try {
        const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
        const context = browser.contexts()[0];
        const page = context?.pages()[0] ?? null;
        if (page) {
          await page.locator("body").waitFor({ state: "attached", timeout: 15_000 });
          return { browser, page };
        }
        await browser.close();
        lastError = new Error("the application exposed no page yet");
      } catch (error) {
        lastError = error;
      }
    }
    await sleep(750);
    attempts += 1;
    if (attempts % 10 === 0) {
      console.log(`e2e: still waiting for the DevTools endpoint (${lastError})`);
      probeProcesses();
    }
  }
  throw new Error(
    `could not connect to the application: ${lastError}
${app?.log()?.slice(-4000) ?? ""}`,
  );
}

/** Logs the application's window and WebView2 state while it is starting. */
function probeProcesses() {
  if (process.platform !== "win32") {
    return;
  }
  try {
    const output = execFileSync(
      "powershell.exe",
      [
        "-NoProfile",
        "-Command",
        "$app = Get-Process bluewhale-desktop -ErrorAction SilentlyContinue; " +
          "if ($app) { $app | Select-Object Id, Responding, MainWindowTitle | Format-Table -AutoSize | Out-String } " +
          "else { 'no bluewhale-desktop process' }; " +
          "$webview = @(Get-Process msedgewebview2 -ErrorAction SilentlyContinue); " +
          "Write-Output ('msedgewebview2 processes: ' + $webview.Count)",
      ],
      { encoding: "utf8", timeout: 20_000 },
    );
    console.log(`e2e: process probe
${output.trim()}`);
  } catch (error) {
    console.log(`e2e: process probe failed: ${error}`);
  }
}

/** Stops the application and its WebView2 children. */
export async function stopApp(handle) {
  const browser = handle?.browser ?? null;
  const child = handle?.child ?? null;
  await browser?.close().catch(() => {});
  if (child && child.exitCode === null) {
    spawnSync("taskkill", ["/PID", String(child.pid), "/T", "/F"], { stdio: "ignore" });
  }
}

/** Waits for a visible heading with the given accessible name. */
export async function expectHeading(page, name, timeout = 20_000) {
  await page.getByRole("heading", { name, exact: false }).first().waitFor({
    state: "visible",
    timeout,
  });
}

/** Waits for visible text containing the value. */
export async function expectText(page, text, timeout = 20_000) {
  await page.getByText(text, { exact: false }).first().waitFor({
    state: "visible",
    timeout,
  });
}

/** Runs axe on the current page and returns the violations. */
export async function axeViolations(page) {
  const source = await readFile(require.resolve("axe-core/axe.min.js"), "utf8");
  await page.evaluate(source);
  return page.evaluate(async () => {
    const result = await globalThis.axe.run(globalThis.document, {
      runOnly: { type: "tag", values: ["wcag2a", "wcag2aa"] },
    });
    return result.violations.map((violation) => ({
      id: violation.id,
      impact: violation.impact,
      help: violation.help,
      targets: violation.nodes.flatMap((node) => node.target),
    }));
  });
}

/** Fails when axe reports a serious or critical violation. */
export async function expectAccessible(page, label) {
  const violations = await axeViolations(page);
  const blocking = violations.filter(
    (violation) => violation.impact === "serious" || violation.impact === "critical",
  );
  if (blocking.length > 0) {
    throw new Error(`${label}: ${JSON.stringify(blocking, null, 2)}`);
  }
  return violations.length;
}

/** Saves a screenshot for a failed step. */
export async function screenshot(page, directory, name) {
  try {
    await page.screenshot({ path: join(directory, `${name}.png`), fullPage: true });
  } catch {
    // The page may already be gone; the original failure is what matters.
  }
}
