// End-to-end checks for the Windows desktop application.
//
// The runner starts the built application with a fresh data directory and a
// remote debugging port, connects with Playwright over CDP, and drives the
// shared offline flows. Sync is covered by its own runtime tests and the local
// server harness; this suite does not need a server.
import { mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import { runOfflineFlows } from "../flows.mjs";
import {
  connectApp,
  createDataDir,
  findPort,
  launchApp,
  repoRoot,
  screenshot,
  sleep,
  stopApp,
} from "./harness.mjs";

const artifacts = join(repoRoot, "e2e", "desktop", "artifacts");
console.log(`e2e: node ${process.version} ${process.arch} on ${process.platform}`);
await mkdir(artifacts, { recursive: true });

const dataDir = await createDataDir();
console.log(`e2e: data directory ${dataDir}`);
const port = await findPort();
console.log(`e2e: debugging port ${port}`);
const app = launchApp({ dataDir, port });
console.log(`e2e: application started with pid ${app.child.pid}`);
let connected = null;

process.on("uncaughtException", (error) => {
  console.error(`e2e: uncaught exception: ${error?.stack ?? error}`);
  process.exitCode = 1;
});
process.on("unhandledRejection", (error) => {
  console.error(`e2e: unhandled rejection: ${error?.stack ?? error}`);
  process.exitCode = 1;
});

let completed = 0;

async function runStep(name, action) {
  process.stdout.write(`- ${name} … `);
  try {
    await action(connected.page);
    completed += 1;
    process.stdout.write("ok\n");
  } catch (error) {
    process.stdout.write("failed\n");
    if (connected) {
      await screenshot(connected.page, artifacts, name.replace(/[^a-z0-9]+/gi, "-"));
    }
    console.error(`\nstep "${name}" failed: ${error}`);
    console.error(`\napplication output:\n${app.log().slice(-4000)}`);
    await stopApp({ browser: connected?.browser, child: app?.child });
    process.exit(1);
  }
}

try {
  connected = await connectApp(port, { app });
  await runOfflineFlows(connected.page, { runStep });

  await sleep(200);
  console.log(`\ne2e: ${completed} steps passed (data directory ${dataDir})`);
} finally {
  await stopApp({ browser: connected?.browser, child: app?.child });
  await rm(dataDir, { recursive: true, force: true }).catch(() => {});
}
