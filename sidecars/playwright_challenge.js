#!/usr/bin/env node
/**
 * Optional Playwright sidecar.
 * Usage:
 *   node playwright_challenge.js challenge <url> <sessionDir>
 *   node playwright_challenge.js fetch <url> <sessionDir> <headed 0|1> <timeoutSecs>
 *
 * Headed window + persistent context under data/sessions/{host}/.
 * User completes the check. No captcha farm, no fingerprint spoofing, no IP rotation.
 */
const fs = require("fs");
const path = require("path");

async function main() {
  let playwright;
  try {
    playwright = require("playwright");
  } catch (e) {
    console.error("Playwright is not installed. npm i playwright && npx playwright install chromium");
    process.exit(2);
  }
  const [mode, url, sessionDir, headed, timeout] = process.argv.slice(2);
  if (!mode || !url || !sessionDir) {
    console.error("usage: challenge|fetch url sessionDir [headed] [timeout]");
    process.exit(1);
  }
  fs.mkdirSync(sessionDir, { recursive: true });
  const userData = path.join(sessionDir, "user-data");
  const timeoutMs = (parseInt(timeout || "180", 10) || 180) * 1000;
  const context = await playwright.chromium.launchPersistentContext(userData, {
    headless: headed === "0",
    viewport: { width: 1100, height: 800 }
  });
  const page = context.pages()[0] || await context.newPage();
  await page.goto(url, { waitUntil: "domcontentloaded", timeout: timeoutMs });
  if (mode === "challenge") {
    console.error("Complete the check in the opened window. This process waits until navigation is idle or timeout.");
    try {
      await page.waitForLoadState("networkidle", { timeout: timeoutMs });
    } catch (_) {
      // timeout: still persist whatever cookies we have
    }
    const state = await context.storageState();
    fs.writeFileSync(path.join(sessionDir, "storage_state.json"), JSON.stringify(state, null, 2));
    await context.close();
    process.exit(0);
  }
  const html = await page.content();
  const state = await context.storageState();
  fs.writeFileSync(path.join(sessionDir, "storage_state.json"), JSON.stringify(state, null, 2));
  await context.close();
  process.stdout.write(html);
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
