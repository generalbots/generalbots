"use strict";

/*
 * #3556 — shared browser-contract bootstrap, Playwright-free.
 *
 * Browser contracts drive an already-running Chrome or Firefox over its
 * DevTools (CDP) endpoint — no Playwright/Puppeteer/Selenium and no npm
 * dependency. The harness keeps four outcomes apart so the suite baseline can
 * count them separately:
 *
 *   0  every contract passed
 *   1  a contract assertion failed
 *   2  a browser is running but could not be driven (environment problem)
 *   3  the harness itself is broken
 *   4  no CDP endpoint is available, so the contract was skipped
 *
 * Point the harness at a non-default port with GB_CDP_ENDPOINT, e.g.
 * GB_CDP_ENDPOINT=http://127.0.0.1:9224 for the Firefox instance.
 */

const client = require("./cdp_client.cjs");
const { CdpPage } = require("./cdp_page.cjs");

const EXIT_OK = 0;
const EXIT_ASSERTION = 1;
const EXIT_LAUNCH = 2;
const EXIT_HARNESS = 3;
const EXIT_SKIP = 4;

const NO_BROWSER_CODES = ["CDP_ENDPOINT_UNREACHABLE", "CDP_NOT_BROWSER"];

class LaunchFailure extends Error {
  constructor(code, message, cause) {
    super(message);
    this.name = "LaunchFailure";
    this.kind = "launch";
    this.code = code;
    if (cause) this.cause = cause;
  }
}

async function detectBrowser(env) {
  try {
    return await client.detectBrowser(env);
  } catch (error) {
    throw new LaunchFailure(error.code || "CDP_ERROR", error.message, error);
  }
}

async function openPage(options) {
  const settings = options || {};
  const browser = await detectBrowser(settings.env);
  try {
    return await CdpPage.open(browser, settings);
  } catch (error) {
    throw new LaunchFailure(error.code || "CDP_OPEN_FAILED", error.message, error);
  }
}

function isNoBrowser(error) {
  return Boolean(error) && error.kind === "launch" && NO_BROWSER_CODES.indexOf(error.code) !== -1;
}

function classifyFailure(error) {
  if (error && error.kind === "launch") return "launch";
  return "assertion";
}

function formatFailure(error) {
  const message = error && error.message ? error.message : String(error);
  if (error && error.kind === "launch") {
    return `LAUNCH-FAIL ${error.code}: ${message}`;
  }
  const where = error && error.stack ? String(error.stack).split("\n").slice(0, 4).join("\n") : "";
  return `FAIL ${message}${where ? "\n" + where : ""}`;
}

function skipMessage(name, error) {
  return `SKIP ${name}: no Chrome/Firefox DevTools browser (${error.code}: ${error.message})`;
}

async function runContract(name, fn) {
  let page;
  try {
    page = await openPage();
  } catch (error) {
    if (isNoBrowser(error)) {
      console.log(skipMessage(name, error));
      process.exitCode = EXIT_SKIP;
      return { status: "skipped", reason: error.code };
    }
    const kind = classifyFailure(error);
    console.error(formatFailure(error));
    process.exitCode = kind === "launch" ? EXIT_LAUNCH : EXIT_HARNESS;
    return { status: kind, reason: error.code || "unknown" };
  }
  try {
    await fn({ page, browser: page.browserInfo });
    console.log(`PASS ${name} (${page.browserInfo.browser})`);
    process.exitCode = EXIT_OK;
    return { status: "passed" };
  } catch (error) {
    const kind = classifyFailure(error);
    console.error(formatFailure(error));
    process.exitCode = kind === "launch" ? EXIT_LAUNCH : EXIT_ASSERTION;
    return { status: kind, reason: error.message };
  } finally {
    await page.close();
  }
}

module.exports = {
  EXIT_OK,
  EXIT_ASSERTION,
  EXIT_LAUNCH,
  EXIT_HARNESS,
  EXIT_SKIP,
  NO_BROWSER_CODES,
  LaunchFailure,
  detectBrowser,
  openPage,
  isNoBrowser,
  classifyFailure,
  formatFailure,
  runContract,
};
