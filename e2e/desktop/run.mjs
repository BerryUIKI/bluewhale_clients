// End-to-end checks for the Windows desktop application.
//
// The runner starts the built application with a fresh data directory and a
// remote debugging port, connects with Playwright over CDP, and drives the
// offline flows. Sync is covered by its own runtime tests and the local server
// harness; this suite does not need a server.
import { mkdir, rm } from "node:fs/promises";
import { join } from "node:path";
import {
  connectApp,
  createDataDir,
  expectAccessible,
  expectHeading,
  expectText,
  findPort,
  launchApp,
  repoRoot,
  screenshot,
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

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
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

  await runStep("first-run setup", async (page) => {
    await expectHeading(page, "Set up your ledger");
    await page.getByLabel("Ledger name").fill("Household");
    await page.getByLabel("Emoji").fill("🐳");
    await page.getByLabel("Reporting currency").selectOption("CNY");
    await page.getByLabel("Time zone").selectOption("Asia/Shanghai");
    await page.getByRole("button", { name: "Create ledger" }).click();
    await page.getByRole("link", { name: "Transactions" }).waitFor();
    await expectHeading(page, "Dashboard");
    await expectAccessible(page, "overview");
  });

  await runStep("an account in another currency", async (page) => {
    await page.getByRole("link", { name: "Accounts" }).click();
    await expectHeading(page, "Accounts");
    await page.getByRole("button", { name: "New account" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Account name").fill("Dollar wallet");
    await dialog.getByLabel("Currency").selectOption("USD");
    await dialog.getByLabel("Opening balance").fill("25.00");
    await dialog.getByRole("button", { name: "Create" }).click();
    await expectText(page, "Dollar wallet");

    await page.getByRole("link", { name: "Overview" }).click();
    await expectText(page, "Exchange rate missing");
  });

  await runStep("recording an expense and an income", async (page) => {
    await page.getByRole("link", { name: "Transactions" }).click();
    await expectHeading(page, "Transactions");
    await expectAccessible(page, "transactions");

    await page.getByRole("link", { name: "New transaction" }).click();
    await expectHeading(page, "New transaction");
    await page.getByLabel(/^Amount/).fill("88.50");
    await page.getByLabel("Account").selectOption({ label: "Cash · CNY" });
    await page.getByLabel("Category").selectOption({ label: "Food" });
    await page.getByLabel("Note").fill("Lunch");
    await page.getByRole("button", { name: "Create" }).click();
    await expectText(page, "−88.50 CNY");

    await page.getByRole("link", { name: "New transaction" }).click();
    await expectHeading(page, "New transaction");
    await page.getByLabel("Kind").selectOption("income");
    await page.getByLabel(/^Amount/).fill("5000.00");
    await page.getByLabel("Account").selectOption({ label: "Cash · CNY" });
    await page.getByLabel("Category").selectOption({ label: "Salary" });
    await page.getByRole("button", { name: "Create" }).click();
    await expectText(page, "5000.00 CNY");
  });

  await runStep("search and filters", async (page) => {
    await page.getByLabel("Search").fill("Lunch");
    await expectText(page, "−88.50 CNY");
    await page.getByLabel("Kind").selectOption("income");
    await expectText(page, "5000.00 CNY");
    await page.getByRole("button", { name: "Clear filters" }).click();
    await expectText(page, "−88.50 CNY");
  });

  await runStep("editing and deleting an entry", async (page) => {
    const row = page.getByRole("listitem").filter({ hasText: "Lunch" });
    await row.getByRole("button", { name: "Edit" }).click();
    await expectHeading(page, "Edit transaction");
    await page.getByLabel("Note").fill("Lunch with Alex");
    await page.getByRole("button", { name: "Save" }).click();
    await expectText(page, "Lunch with Alex");

    const edited = page.getByRole("listitem").filter({ hasText: "Lunch with Alex" });
    await edited.getByRole("button", { name: "Delete" }).click();
    const dialog = page.getByRole("alertdialog");
    await dialog.getByRole("button", { name: "Delete" }).click();
    await expectText(page, "Transaction deleted");
  });

  await runStep("recovering a deleted entry", async (page) => {
    await page.getByRole("link", { name: "Recovery", exact: true }).click();
    await expectHeading(page, "Recovery");
    await page
      .getByRole("listitem")
      .filter({ hasText: "Lunch with Alex" })
      .getByRole("button", { name: "Restore" })
      .click();
    await page.getByRole("link", { name: "Back to history" }).click();
    await expectText(page, "Lunch with Alex");
  });

  await runStep("reports", async (page) => {
    await page.getByRole("link", { name: "Reports" }).click();
    await expectHeading(page, "Reports");
    await expectText(page, "Cash flow");
    await expectText(page, "Food");
    await expectAccessible(page, "reports");
  });

  await runStep("settings and exchange rates", async (page) => {
    await page.getByRole("link", { name: "Settings" }).click();
    await expectHeading(page, "Settings");
    const profile = page.getByRole("group", { name: "Ledger profile" });
    await profile.getByLabel("Name").fill("Home");
    await profile.getByRole("button", { name: "Save" }).click();
    await expectText(page, "Saved.");

    const rates = page.getByRole("group", { name: "Manual exchange rates" });
    await rates.getByLabel("Rate").fill("7.245");
    await rates.getByRole("button", { name: "Add rate" }).click();
    await expectText(page, "7.245");
    await expectAccessible(page, "settings");

    await page.getByRole("link", { name: "Overview" }).click();
    await page.waitForFunction(
      () => !globalThis.document.body.innerText.includes("Exchange rate missing"),
      undefined,
      { timeout: 20_000 },
    );
    await expectText(page, "5092.63");
  });

  await runStep("keyboard shortcuts and dialogs", async (page) => {
    await page.keyboard.press("Alt+r");
    await expectHeading(page, "Reports");
    await page.keyboard.press("Alt+t");
    await expectHeading(page, "Transactions");
    await page.keyboard.press("Alt+s");
    await expectHeading(page, "Settings");

    await page.getByRole("link", { name: "Accounts" }).click();
    const newAccount = page.getByRole("button", { name: "New account" });
    await newAccount.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("dialog").waitFor({ state: "visible" });
    await page.keyboard.press("Escape");
    await page.getByRole("dialog").waitFor({ state: "hidden" });
  });

  await runStep("Chinese composition input", async (page) => {
    await page.getByRole("link", { name: "Settings" }).click();
    const profile = page.getByRole("group", { name: "Ledger profile" });
    const name = profile.getByLabel("Name");
    await name.click();
    await page.keyboard.press("Control+a");

    const client = await page.context().newCDPSession(page);
    await client.send("Input.imeSetComposition", {
      text: "zhongwen",
      selectionStart: 8,
      selectionEnd: 8,
    });
    const composing = await name.inputValue();
    await client.send("Input.insertText", { text: "中文账本" });
    await client.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Process" });
    const committed = await name.inputValue();
    await client.detach();

    if (!composing.includes("zhongwen") && !composing.includes("zhong")) {
      throw new Error(`composition text did not reach the field: ${JSON.stringify(composing)}`);
    }
    if (!committed.includes("中文账本")) {
      throw new Error(`the committed text is missing: ${JSON.stringify(committed)}`);
    }
    await profile.getByRole("button", { name: "Save" }).click();
    await expectText(page, "Saved.");
  });

  await runStep("sync screen states", async (page) => {
    await page.getByRole("link", { name: "Sync", exact: true }).click();
    await expectHeading(page, "Sync");
    await expectText(page, "Server address");
    await expectAccessible(page, "sync");
  });

  await sleep(200);
  console.log(`\ne2e: ${completed} steps passed (data directory ${dataDir})`);
} finally {
  await stopApp({ browser: connected?.browser, child: app?.child });
  await rm(dataDir, { recursive: true, force: true }).catch(() => {});
}
