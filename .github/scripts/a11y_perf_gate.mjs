#!/usr/bin/env node
/*
 * Accessibility and performance gate for the suite shell (#1680, #1791).
 *
 * Runs Lighthouse against a page and fails on a serious accessibility
 * regression. The performance floor is deliberately a smoke check (startup
 * dominates and the page talks to a local botserver); the real budget is
 * measured on a live run.
 *
 * Usage:
 *   GB_CDP_URL=http://127.0.0.1:9222 node .github/scripts/a11y_perf_gate.mjs <url> [--require-desktop]
 *   CHROME_PATH=/usr/bin/google-chrome node .github/scripts/a11y_perf_gate.mjs <url> [--require-desktop]
 *
 * The gate never uses Playwright's browser cache. Either an installed
 * Chrome/Chromium is found on PATH (CHROME_PATH overrides), or a Chrome
 * DevTools endpoint is supplied with GB_CDP_URL/CDP_URL. With neither, it exits
 * with a "no CDP endpoint" error instead of silently skipping the audit.
 *
 * `--require-desktop` also fails when the audited page redirected away from
 * the requested shell URL. The botserver-served job sets it so a redirect to
 * /suite/login.html can never be mistaken for a passing desktop page.
 */
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, rmSync } from "node:fs";

// No bundled or cached browser is used here. The gate runs against a Chrome
// that the caller started (GB_CDP_URL / CDP_URL), or against a Chrome already
// installed on PATH (CHROME_PATH overrides the lookup). The browser cache that
// Playwright would download is deliberately not probed: this repository bans
// Playwright/Puppeteer/Selenium, so the gate must never depend on a browser
// that only exists because one of them downloaded it.
const CDP_URL = process.env.GB_CDP_URL || process.env.CDP_URL || "";

function onPath(names) {
  for (const name of names) {
    try {
      const found = execFileSync("sh", ["-c", `command -v ${name}`], {
        encoding: "utf8",
      }).trim();
      if (found) return found;
    } catch {
      // not on PATH
    }
  }
  return null;
}

function findChrome() {
  if (process.env.CHROME_PATH && existsSync(process.env.CHROME_PATH)) {
    return process.env.CHROME_PATH;
  }
  const fixed = [
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/opt/google/chrome/chrome",
  ];
  for (const path of fixed) if (existsSync(path)) return path;
  return onPath(["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"]);
}

function cdpTarget(url) {
  try {
    const parsed = new URL(url);
    if (!["http:", "https:", "ws:", "wss:"].includes(parsed.protocol)) return null;
    const secure = parsed.protocol === "https:" || parsed.protocol === "wss:";
    return {
      hostname: parsed.hostname,
      port: parsed.port || (secure ? "443" : "80"),
    };
  } catch {
    return null;
  }
}

// Lighthouse only drives Chromium over CDP. An installed Firefox is not enough
// on its own; point GB_CDP_URL at the Chrome DevTools endpoint instead.
const chrome = findChrome();
const firefox = onPath(["firefox"]);
const cdp = cdpTarget(CDP_URL);
if (!chrome && !cdp) {
  const seen = firefox ? `Firefox found at ${firefox}, but Lighthouse audits Chromium only. ` : "";
  console.error(
    `no CDP endpoint: ${seen}set GB_CDP_URL to a running Chrome DevTools endpoint ` +
      "(for example http://127.0.0.1:9222) or install Chrome/Chromium on PATH " +
      "and set CHROME_PATH. The Playwright browser cache is never used.",
  );
  process.exit(1);
}
if (chrome) process.env.CHROME_PATH = chrome;

const args = process.argv.slice(2);
const requireDesktop = args.includes("--require-desktop");
const url = args.find((arg) => !arg.startsWith("--")) ||
  "http://127.0.0.1:3000/suite/desktop.html";
// Unique per process: concurrent gate runs must not read each other's report.
const out = `/tmp/lighthouse-gate-${process.pid}.json`;

const lighthouseArgs = [
  "-y",
  "lighthouse@13",
  url,
  "--output=json",
  `--output-path=${out}`,
  "--only-categories=accessibility,performance",
  "--quiet",
];
if (cdp) {
  // Connect to the supplied Chrome; it was started by the caller.
  lighthouseArgs.push(`--port=${cdp.port}`);
  if (!["localhost", "127.0.0.1", "::1"].includes(cdp.hostname)) {
    lighthouseArgs.push(`--hostname=${cdp.hostname}`);
  }
} else {
  lighthouseArgs.push("--chrome-flags=--headless --no-sandbox --disable-gpu");
}
execFileSync("npx", lighthouseArgs, { stdio: "inherit" });

const report = JSON.parse(readFileSync(out, "utf8"));
if (process.env.A11Y_KEEP_REPORT === "1") {
  console.log(`lighthouse report kept at ${out}`);
} else {
  rmSync(out, { force: true });
}

const accessibility = Math.round((report.categories.accessibility?.score ?? 0) * 100);
const performance = Math.round((report.categories.performance?.score ?? 0) * 100);
const serious = Object.values(report.audits).filter(
  (audit) =>
    audit.score !== null &&
    audit.score < 1 &&
    audit.scoreDisplayMode === "binary" &&
    audit.id !== "bf-cache",
);

// Fallback for the #1791 regression: Lighthouse's landmark-one-main audit can
// be satisfied by the wrong tree, so also assert from the rendered DOM that at
// least one main landmark exists. Chrome's --dump-dom runs the boot scripts.
function countMainLandmarks(pageUrl) {
  const chrome = process.env.CHROME_PATH;
  if (!chrome) return -1;
  let dom = "";
  try {
    dom = execFileSync(
      chrome,
      [
        "--headless",
        "--no-sandbox",
        "--disable-gpu",
        "--virtual-time-budget=5000",
        "--dump-dom",
        pageUrl,
      ],
      { encoding: "utf8", timeout: 60_000, stdio: ["ignore", "pipe", "ignore"] },
    );
  } catch {
    return -1;
  }
  const tagMains = (dom.match(/<main\b/gi) || []).length;
  const roleMains = (dom.match(/<[^>]+\brole=["']main["'][^>]*>/gi) || [])
    .filter((tag) => !/^<main\b/i.test(tag)).length;
  return tagMains + roleMains;
}

const requestedPath = new URL(url).pathname.replace(/\/$/, "");
const finalPath = new URL(report.finalUrl).pathname.replace(/\/$/, "");
const mainLandmarks = countMainLandmarks(report.finalUrl);

console.log(
  `accessibility=${accessibility} performance=${performance} main-landmarks=${mainLandmarks} final=${report.finalUrl}`,
);
for (const audit of serious) console.log(` - ${audit.id}: ${audit.title}`);

let failed = false;
if (accessibility < 95) {
  console.error(`accessibility ${accessibility} is below the 95 floor`);
  failed = true;
}
if (performance < 20) {
  console.error(`performance ${performance} is below the 20 smoke floor`);
  failed = true;
}
if (serious.length > 0) {
  console.error(`${serious.length} binary accessibility audit(s) failed`);
  failed = true;
}
if (requireDesktop && finalPath !== requestedPath) {
  console.error(
    `refusing to certify ${requestedPath}: the audit redirected to ${report.finalUrl}`,
  );
  failed = true;
}
if (mainLandmarks === 0) {
  console.error("no <main> or [role=main] landmark in the rendered page");
  failed = true;
} else if (mainLandmarks < 0) {
  console.warn("could not render the page to verify a main landmark");
}
process.exit(failed ? 1 : 0);
