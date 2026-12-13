"use strict";

/*
 * #3556 — shared browser-contract bootstrap.
 *
 * A browser contract must never look like a product assertion failure when the
 * executable, Playwright or the launch itself is missing. This module verifies
 * an explicit CHROMIUM_PATH, launches Chromium and reports the three outcomes
 * with different exit codes so the suite baseline can count them separately:
 *
 *   0  every contract passed
 *   1  a contract assertion failed
 *   2  the browser could not be launched (environment problem)
 *   3  the harness itself is broken
 */

const fs = require("fs");
const path = require("path");
const { execFileSync } = require("child_process");

const EXIT_OK = 0;
const EXIT_ASSERTION = 1;
const EXIT_LAUNCH = 2;
const EXIT_HARNESS = 3;

class LaunchFailure extends Error {
  constructor(code, message, cause) {
    super(message);
    this.name = "LaunchFailure";
    this.kind = "launch";
    this.code = code;
    if (cause) this.cause = cause;
  }
}

function tail(value, limit) {
  const text = String(value == null ? "" : value);
  return text.length > limit ? text.slice(-limit) : text;
}

function verifyChromium(env) {
  const source = env || process.env;
  const configured = String(source.CHROMIUM_PATH || "").trim();
  if (!configured) {
    throw new LaunchFailure(
      "CHROMIUM_PATH_UNSET",
      "CHROMIUM_PATH is not set; browser contracts need an explicit Chromium executable",
    );
  }
  const executablePath = path.resolve(configured);
  let stat;
  try {
    stat = fs.statSync(executablePath);
  } catch (error) {
    throw new LaunchFailure(
      "CHROMIUM_PATH_MISSING",
      `CHROMIUM_PATH does not exist: ${executablePath}`,
      error,
    );
  }
  if (!stat.isFile()) {
    throw new LaunchFailure(
      "CHROMIUM_PATH_NOT_FILE",
      `CHROMIUM_PATH is not a file: ${executablePath}`,
    );
  }
  try {
    fs.accessSync(executablePath, fs.constants.X_OK);
  } catch (error) {
    throw new LaunchFailure(
      "CHROMIUM_PATH_NOT_EXECUTABLE",
      `CHROMIUM_PATH is not executable: ${executablePath}`,
      error,
    );
  }
  let version = "";
  try {
    version = execFileSync(executablePath, ["--version"], {
      encoding: "utf8",
      timeout: 10000,
      stdio: ["ignore", "pipe", "pipe"],
    }).trim();
  } catch (error) {
    throw new LaunchFailure(
      "CHROMIUM_VERSION_FAILED",
      `CHROMIUM_PATH could not report its version: ${executablePath}`,
      error,
    );
  }
  if (!/chrome|chromium/i.test(version)) {
    throw new LaunchFailure(
      "CHROMIUM_NOT_CHROMIUM",
      `CHROMIUM_PATH is not a Chromium build ("${tail(version, 120)}")`,
    );
  }
  return { executablePath, version };
}

async function launchChromium(options) {
  const opts = options || {};
  const verified = verifyChromium(opts.env);
  let chromium;
  try {
    ({ chromium } = require("playwright"));
  } catch (error) {
    throw new LaunchFailure(
      "PLAYWRIGHT_UNAVAILABLE",
      "the playwright package is not installed in botui/node_modules",
      error,
    );
  }
  let browser;
  try {
    browser = await chromium.launch({
      executablePath: verified.executablePath,
      headless: opts.headless !== false,
      args: ["--no-sandbox"].concat(opts.args || []),
    });
  } catch (error) {
    throw new LaunchFailure(
      "CHROMIUM_LAUNCH_FAILED",
      `Chromium could not start (${verified.executablePath})`,
      error,
    );
  }
  return {
    browser,
    executablePath: verified.executablePath,
    version: verified.version,
  };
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

async function runContract(name, fn) {
  try {
    await fn();
    console.log(`PASS ${name}`);
    process.exitCode = EXIT_OK;
  } catch (error) {
    const kind = classifyFailure(error);
    console.error(formatFailure(error));
    process.exitCode = kind === "launch" ? EXIT_LAUNCH : EXIT_ASSERTION;
  }
}

module.exports = {
  EXIT_OK,
  EXIT_ASSERTION,
  EXIT_LAUNCH,
  EXIT_HARNESS,
  LaunchFailure,
  verifyChromium,
  launchChromium,
  classifyFailure,
  formatFailure,
  runContract,
  tail,
};
