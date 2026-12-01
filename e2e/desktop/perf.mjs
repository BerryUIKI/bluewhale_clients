// Measures the desktop application with a large synthetic ledger.
//
// Usage (from the repository root, with the native build environment set up):
//     node e2e/desktop/perf.mjs [--transactions 10000]
//
// The seeder writes synthetic entries only. The script records startup, first
// list render, search, and "show more" timings and fails when a generous
// ceiling is exceeded.
import { spawnSync } from "node:child_process";
import { mkdir, rm, writeFile } from "node:fs/promises";
import { join } from "node:path";
import {
  connectApp,
  createDataDir,
  expectHeading,
  expectText,
  findPort,
  launchApp,
  repoRoot,
  screenshot,
  stopApp,
} from "./harness.mjs";

const artifacts = join(repoRoot, "e2e", "desktop", "artifacts");
await mkdir(artifacts, { recursive: true });

let count = 10_000;
const argumentsList = process.argv.slice(2);
for (let index = 0; index < argumentsList.length; index += 1) {
  if (argumentsList[index] === "--transactions") {
    count = Number(argumentsList[index + 1]);
  }
}

const dataDir = await createDataDir("bluewhale-perf-");
console.log(`seeding ${count} synthetic transactions into ${dataDir}`);
const seeded = spawnSync(
  "cargo",
  [
    "run",
    "-q",
    "-p",
    "clients-runtime",
    "--example",
    "seed_ledger",
    "--",
    "--data-dir",
    dataDir,
    "--transactions",
    String(count),
  ],
  { cwd: repoRoot, stdio: "inherit" },
);
if (seeded.status !== 0) {
  throw new Error(`seeding failed with exit code ${seeded.status}`);
}

const port = await findPort();
const measurements = {};
let connected = null;
let app = null;

try {
  const started = performance.now();
  app = launchApp({ dataDir, port });
  connected = await connectApp(port);
  const page = connected.page;

  await expectHeading(page, "Dashboard", 30_000);
  measurements.startupMs = Math.round(performance.now() - started);

  const listStarted = performance.now();
  await page.getByRole("link", { name: "Transactions" }).click();
  await expectHeading(page, "Transactions");
  await expectText(page, "Synthetic entry", 30_000);
  measurements.listFirstScreenMs = Math.round(performance.now() - listStarted);

  const searchStarted = performance.now();
  await page.getByLabel("Search").fill("Synthetic entry 9000");
  await expectText(page, "Synthetic entry 9000", 30_000);
  measurements.searchMs = Math.round(performance.now() - searchStarted);

  await page.getByRole("button", { name: "Clear filters" }).click();
  await expectText(page, "Synthetic entry", 30_000);
  const moreStarted = performance.now();
  await page.getByRole("button", { name: /Show \d+ more/ }).click();
  await expectText(page, "Showing 200 of", 30_000);
  measurements.showMoreMs = Math.round(performance.now() - moreStarted);

  measurements.transactions = count;
  console.log(JSON.stringify(measurements, null, 2));
  await writeFile(
    join(artifacts, "performance.json"),
    `${JSON.stringify(measurements, null, 2)}\n`,
    "utf8",
  );

  const ceilings = {
    startupMs: 5_000,
    listFirstScreenMs: 3_000,
    searchMs: 3_000,
    showMoreMs: 2_000,
  };
  const exceeded = Object.entries(ceilings).filter(([key, ceiling]) => measurements[key] > ceiling);
  if (exceeded.length > 0) {
    throw new Error(
      `budget exceeded: ${exceeded.map(([key, ceiling]) => `${key} > ${ceiling} ms`).join(", ")}`,
    );
  }
} catch (error) {
  if (connected) {
    await screenshot(connected.page, artifacts, "performance");
  }
  console.error(`performance check failed: ${error}`);
  process.exitCode = 1;
} finally {
  await stopApp({ browser: connected?.browser, child: app?.child });
  await rm(dataDir, { recursive: true, force: true }).catch(() => {});
}
