// Device helpers shared by the Android end-to-end runners.
import { execFileSync } from "node:child_process";
import { dirname } from "node:path";
import { _android } from "playwright-core";
import { sleep } from "../support.mjs";

export const packageName = "com.berryui.bluewhale";
export const activityName = `${packageName}/.MainActivity`;

/** Points Playwright's Android driver at the adb binary the runner uses. */
export function prepareAdbEnvironment(adbPath) {
  if (adbPath.includes("/") || adbPath.includes("\\")) {
    process.env.PATH = `${dirname(adbPath)};${process.env.PATH}`;
    if (!process.env.ANDROID_HOME) {
      process.env.ANDROID_HOME = dirname(dirname(adbPath));
    }
  }
}

/** Resolves the adb serial, defaulting to the only attached device. */
export function resolveSerial(adbPath, explicit) {
  const attached = execFileSync(adbPath, ["devices"], { encoding: "utf8" })
    .split(/\r?\n/)
    .slice(1)
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
    .map((line) => line.split(/\s+/))
    .filter((parts) => parts[1] === "device")
    .map((parts) => parts[0]);
  if (explicit) {
    if (!attached.includes(explicit)) {
      throw new Error(
        `device ${explicit} is not attached; attached: ${attached.join(", ") || "none"}`,
      );
    }
    return explicit;
  }
  if (attached.length !== 1) {
    throw new Error(`select a device with --serial; attached: ${attached.join(", ") || "none"}`);
  }
  return attached[0];
}

/** Returns an adb runner bound to one device. */
export function createAdb(adbPath, serial) {
  return (...command) =>
    execFileSync(adbPath, ["-s", serial, ...command], {
      encoding: "utf8",
      timeout: 120_000,
    }).trim();
}

/** Returns a tolerant variant of the adb runner. */
export function createTolerantAdb(adb) {
  return (...command) => {
    try {
      return adb(...command);
    } catch (error) {
      return `<failed: ${error?.message ?? error}>`;
    }
  };
}

export async function waitForBoot(adb, timeout = 180_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (adb("shell", "getprop", "sys.boot_completed").trim() === "1") {
      return;
    }
    await sleep(2_000);
  }
  throw new Error("the device did not finish booting");
}

export function isInstalled(adb) {
  try {
    return adb("shell", "pm", "path", packageName).startsWith("package:");
  } catch {
    return false;
  }
}

/** Starts the application and returns its reported total start time. */
export function launch(adb) {
  const output = adb("shell", "am", "start", "-W", "-n", activityName);
  const total = /TotalTime:\s*(\d+)/.exec(output);
  return { totalTimeMs: total ? Number(total[1]) : null };
}

export function applicationPid(adb) {
  try {
    const value = adb("shell", "pidof", packageName).trim();
    return value.length > 0 ? value.split(/\s+/)[0] : null;
  } catch {
    return null;
  }
}

/** Opens a Playwright handle on the device. */
export async function startDevice(serial) {
  console.log("android: starting the Playwright Android driver");
  const device = (await _android.devices()).find((candidate) => candidate.serial() === serial);
  if (!device) {
    throw new Error(`Playwright did not find the device ${serial}`);
  }
  console.log(`android: driver attached to ${device.serial()}`);
  return device;
}

/** Connects to the running WebView and returns its Playwright page. */
export async function connect(androidDevice, timeout = 120_000, adb = null) {
  const deadline = Date.now() + timeout;
  let lastError = null;
  let attempt = 0;
  while (Date.now() < deadline) {
    attempt += 1;
    try {
      // A socket from the process killed by a data clear can linger; prefer the
      // WebView owned by the process that is running now.
      const pid = adb ? applicationPid(adb) : null;
      const views = await androidDevice.webViews();
      let webView = views.find(
        (view) => view.pkg() === packageName && (pid === null || String(view.pid()) === pid),
      );
      if (!webView && pid === null) {
        webView = await androidDevice.webView({ pkg: packageName }, { timeout: 30_000 });
      }
      if (!webView) {
        lastError = new Error(`the WebView of process ${pid ?? "?"} is not listed yet`);
      } else {
        // A freshly started WebView can accept the socket before its page
        // target is attached; `page()` waits for that event without a timeout,
        // so race it and retry instead of blocking the run.
        const page = await Promise.race([webView.page(), sleep(10_000).then(() => undefined)]);
        if (page) {
          await page
            .locator("body")
            .waitFor({ state: "attached", timeout: 15_000 })
            .catch(() => {});
          console.log(`android: WebView connected on attempt ${attempt}`);
          return page;
        }
        lastError = new Error("the WebView exposed no page yet");
      }
    } catch (error) {
      lastError = error;
    }
    if (attempt % 5 === 0) {
      console.log(`android: still waiting for the WebView (attempt ${attempt}: ${lastError})`);
    }
    await sleep(1_000);
  }
  throw new Error(`could not connect to the application WebView: ${lastError}`);
}

/** Dumps the current system window hierarchy as XML. */
export function uiautomatorDump(adb) {
  adb("shell", "uiautomator", "dump", "/sdcard/window.xml");
  return adb("shell", "cat", "/sdcard/window.xml");
}

function center(bounds) {
  const match = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(bounds);
  if (!match) {
    return null;
  }
  return {
    x: Math.round((Number(match[1]) + Number(match[3])) / 2),
    y: Math.round((Number(match[2]) + Number(match[4])) / 2),
  };
}

/** Taps the first node whose text or content description matches. */
export function tapByText(adb, text) {
  const xml = uiautomatorDump(adb);
  for (const match of xml.matchAll(/<node[^>]*>/g)) {
    const node = match[0];
    const nodeText = (node.match(/text="([^"]*)"/) || [])[1] || "";
    const description = (node.match(/content-desc="([^"]*)"/) || [])[1] || "";
    const bounds = (node.match(/bounds="([^"]*)"/) || [])[1] || "";
    const point = center(bounds);
    if (point && (nodeText === text || description === text)) {
      adb("shell", "input", "tap", String(point.x), String(point.y));
      return true;
    }
  }
  return false;
}

/** Taps the first node with the given resource id. */
export function tapByResourceId(adb, resourceId) {
  const xml = uiautomatorDump(adb);
  for (const match of xml.matchAll(/<node[^>]*>/g)) {
    const node = match[0];
    const id = (node.match(/resource-id="([^"]*)"/) || [])[1] || "";
    const bounds = (node.match(/bounds="([^"]*)"/) || [])[1] || "";
    const point = center(bounds);
    if (id === resourceId && point) {
      adb("shell", "input", "tap", String(point.x), String(point.y));
      return true;
    }
  }
  return false;
}

/** Waits until a window hierarchy contains the text, then taps it. */
export async function waitAndTapText(adb, text, timeout = 30_000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    if (tapByText(adb, text)) {
      return true;
    }
    await sleep(1_000);
  }
  return false;
}

/** Returns the sync jobs in scheduling order: their ids and command namespace. */
export function workJobs(adb) {
  // The dump names the job by the WorkManager service on newer releases and by
  // the application's own SystemJobService on Android 10; the job header and
  // the package identify it either way. `cmd jobscheduler run` addresses the
  // newer jobs through the WorkManager namespace and the older ones through
  // the package itself.
  return adb("shell", "dumpsys", "jobscheduler")
    .split(/\r?\n/)
    .filter(
      (line) =>
        line.trimStart().startsWith("JOB #") &&
        line.includes(packageName) &&
        line.includes("androidx.work"),
    )
    .map((line) => {
      const id = /u0a\d+\/(\d+)/.exec(line)?.[1];
      if (!id) {
        return null;
      }
      const namespace = line.includes("androidx.work.systemjobscheduler")
        ? "androidx.work.systemjobscheduler"
        : packageName;
      return { id, namespace };
    })
    .filter(Boolean);
}

/** Types text into the focused system field. */
export function inputText(adb, text) {
  adb("shell", "input", "text", text);
}

export function keyevent(adb, code) {
  adb("shell", "input", "keyevent", String(code));
}
