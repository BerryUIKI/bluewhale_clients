// Helpers shared by the desktop and Android end-to-end runners.
import { readFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { createServer } from "node:net";
import { join } from "node:path";

const require = createRequire(import.meta.url);

export const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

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
