#!/usr/bin/env node
"use strict";

/*
 * #3556 — reliable regression baseline for botui.
 *
 * Runs every node test, the shared #3379/#3422 UI harnesses and the browser
 * contracts in isolated child processes, with one fresh HOME/TMP/XDG tree per
 * test. Results are classified so an environment problem never hides a product
 * assertion:
 *
 *   passed | failed | launch-failure | timeout | missing | static-failure
 *
 * Browser contracts need an explicit CHROMIUM_PATH (see lib/browser_contract).
 * They are reported separately from the node suite and from the #3462 static
 * app-contract checks, which only run with --with-app-contract.
 *
 * Usage:
 *   node tests/run_suite_baseline.cjs
 *   CHROMIUM_PATH=/path/to/chrome node tests/run_suite_baseline.cjs --label dev2
 *   node tests/run_suite_baseline.cjs --only node --json /tmp/baseline.json
 *   node tests/run_suite_baseline.cjs --with-app-contract --require-all
 */

const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawnSync, execFileSync } = require("child_process");
const browser = require("./lib/browser_contract.cjs");

const TESTS = __dirname;
const REPO = path.resolve(__dirname, "..", "..");
const SUITE_TESTS = path.join(__dirname, "..", "ui", "suite", "tests");
const BROWSER_CONTRACTS = ["office_save_close.cjs", "meet_invites.cjs"];
const SHARED_HARNESSES = ["3379_close_all_test.js", "3422_3423_shared_ui_test.js"];
const DEFAULT_TIMEOUT = 120000;
const BROWSER_TIMEOUT = 180000;

function parseArgs(argv) {
  const opts = {
    only: null,
    label: process.env.GB_SUITE_LABEL || "",
    json: process.env.GB_SUITE_REPORT || "",
    timeout: 0,
    withAppContract: process.env.GB_SUITE_APP_CONTRACT === "1",
    requireAll: false,
    keep: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--only") opts.only = String(argv[++i] || "").split(",").filter(Boolean);
    else if (arg === "--label") opts.label = String(argv[++i] || "");
    else if (arg === "--json") opts.json = String(argv[++i] || "");
    else if (arg === "--timeout") opts.timeout = parseInt(argv[++i], 10) || 0;
    else if (arg === "--with-app-contract") opts.withAppContract = true;
    else if (arg === "--require-all") opts.requireAll = true;
    else if (arg === "--keep") opts.keep = true;
    else if (arg === "--help" || arg === "-h") {
      console.log(fs.readFileSync(__filename, "utf8").split("*/")[0].replace(/^[\s\S]*?\/\*/, "").trim());
      process.exit(0);
    }
  }
  return opts;
}

function branchLabel(opts) {
  if (opts.label) return opts.label;
  try {
    return execFileSync("git", ["rev-parse", "--abbrev-ref", "HEAD"], {
      cwd: REPO,
      encoding: "utf8",
      timeout: 5000,
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch (error) {
    return "working-tree";
  }
}

function discover(opts) {
  const nodeFiles = fs.readdirSync(TESTS)
    .filter((name) => name.endsWith(".test.js"))
    .sort()
    .map((name) => ({ category: "node", file: name, abs: path.join(TESTS, name), cwd: TESTS }));
  const browserFiles = fs.readdirSync(TESTS)
    .filter((name) => name.endsWith(".cjs") && name !== "run_suite_baseline.cjs")
    .sort()
    .map((name) => ({ category: "browser", file: name, abs: path.join(TESTS, name), cwd: TESTS }));
  const shared = SHARED_HARNESSES.map((name) => ({
    category: "shared-ui",
    file: name,
    abs: path.join(SUITE_TESTS, name),
    cwd: SUITE_TESTS,
    missing: !fs.existsSync(path.join(SUITE_TESTS, name)),
  }));
  const records = nodeFiles.concat(browserFiles, shared);
  const only = opts.only;
  return records.filter((record) => !only || only.indexOf(record.category) !== -1);
}

function isolate(record, baseDir) {
  const slug = record.file.replace(/[^a-z0-9._-]+/gi, "-");
  const dir = fs.mkdtempSync(path.join(baseDir, slug + "-"));
  const env = Object.assign({}, process.env);
  ["home", "tmp", "cache", "config", "data"].forEach((name) => {
    const target = path.join(dir, name);
    fs.mkdirSync(target, { recursive: true });
    env[{ home: "HOME", tmp: "TMPDIR", cache: "XDG_CACHE_HOME", config: "XDG_CONFIG_HOME", data: "XDG_DATA_HOME" }[name]] = target;
  });
  env.GB_SUITE_ISOLATED = "1";
  env.GB_SUITE_TEST = record.file;
  return { dir, env };
}

function classify(record, result) {
  if (result.error && (result.error.code === "ETIMEDOUT" || result.signal === "SIGTERM")) return "timeout";
  if (result.status === 0) return "passed";
  if (result.status === browser.EXIT_SKIP) return "skipped";
  if (record.category === "browser") {
    if (result.status === browser.EXIT_LAUNCH) return "launch-failure";
    const output = String(result.stderr || "") + String(result.stdout || "");
    if (/LAUNCH-FAIL|CDP_ENDPOINT_|CDP_NOT_BROWSER/.test(output)) return "launch-failure";
  }
  return "failed";
}

function runOne(record, baseDir, timeout) {
  if (record.missing) {
    return { record, status: "missing", duration: 0, output: "file not present in this branch", dir: "" };
  }
  const started = Date.now();
  const sandbox = isolate(record, baseDir);
  const result = spawnSync(process.execPath, [record.abs], {
    cwd: record.cwd,
    env: sandbox.env,
    encoding: "utf8",
    timeout: timeout || DEFAULT_TIMEOUT,
    maxBuffer: 16 * 1024 * 1024,
  });
  const status = classify(record, result);
  const output = [result.stdout, result.stderr].filter(Boolean).join("\n");
  return { record, status, duration: Date.now() - started, output, dir: sandbox.dir };
}

function runAppContract(timeout, baseDir) {
  const script = path.join(REPO, "scripts", "app_smoke.py");
  if (!fs.existsSync(script)) {
    return { record: { category: "app-contract", file: "scripts/app_smoke.py" }, status: "missing", duration: 0, output: "file not present", dir: "" };
  }
  const started = Date.now();
  const sandbox = isolate({ file: "app-contract", category: "app-contract" }, baseDir);
  const result = spawnSync("python3", [script, "--self-test"], {
    cwd: REPO,
    env: sandbox.env,
    encoding: "utf8",
    timeout: timeout || DEFAULT_TIMEOUT,
    maxBuffer: 16 * 1024 * 1024,
  });
  const status = result.status === 0 ? "passed" : (result.error ? "timeout" : "static-failure");
  return {
    record: { category: "app-contract", file: "scripts/app_smoke.py --self-test" },
    status,
    duration: Date.now() - started,
    output: [result.stdout, result.stderr].filter(Boolean).join("\n"),
    dir: sandbox.dir,
  };
}

async function verifyBrowser() {
  try {
    const found = await browser.detectBrowser(process.env);
    return { ok: true, browser: found.browser, endpoint: found.endpoint };
  } catch (error) {
    return { ok: false, code: error.code || "UNKNOWN", message: error.message };
  }
}

function tailLines(text, limit) {
  const lines = String(text || "").trim().split("\n");
  return lines.slice(-(limit || 30)).join("\n");
}

function totals(entries) {
  const out = { passed: 0, failed: 0, "launch-failure": 0, timeout: 0, missing: 0, "static-failure": 0, skipped: 0 };
  entries.forEach((entry) => { out[entry.status] = (out[entry.status] || 0) + 1; });
  return out;
}

function printCategory(name, entries) {
  const t = totals(entries);
  console.log(
    "  " + name.padEnd(14) +
    String(t.passed).padStart(4) + " passed  " +
    String(t.failed).padStart(3) + " failed  " +
    String(t["launch-failure"]).padStart(2) + " launch  " +
    String(t.skipped).padStart(2) + " skipped  " +
    String(t.timeout).padStart(2) + " timeout  " +
    String(t.missing).padStart(2) + " missing" +
    (t["static-failure"] ? "  " + t["static-failure"] + " static" : ""),
  );
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const started = Date.now();
  const label = branchLabel(opts);
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  const baseDir = fs.mkdtempSync(path.join(os.tmpdir(), "gb-suite-" + stamp + "-"));
  const records = discover(opts);
  const browserInfo = records.some((r) => r.category === "browser") ? await verifyBrowser() : null;

  console.log(`Suite baseline "${label}"`);
  if (browserInfo) {
    console.log(browserInfo.ok
      ? `  browser: ${browserInfo.browser} (${browserInfo.endpoint})`
      : `  browser: ${browserInfo.code} — ${browserInfo.message}`);
  }

  const noBrowser = Boolean(browserInfo) && !browserInfo.ok && browser.NO_BROWSER_CODES.indexOf(browserInfo.code) !== -1;
  const entries = [];
  records.forEach((record) => {
    if (record.category === "browser" && browserInfo && !browserInfo.ok) {
      entries.push({
        record,
        status: noBrowser ? "skipped" : "launch-failure",
        duration: 0,
        output: noBrowser
          ? `SKIP ${record.file}: no Chrome/Firefox DevTools browser (${browserInfo.code})`
          : `LAUNCH-FAIL ${browserInfo.code}: ${browserInfo.message}`,
        dir: "",
      });
      return;
    }
    entries.push(runOne(record, baseDir, opts.timeout || (record.category === "browser" ? BROWSER_TIMEOUT : DEFAULT_TIMEOUT)));
  });
  if (opts.withAppContract) entries.push(runAppContract(opts.timeout, baseDir));

  ["node", "browser", "shared-ui", "app-contract"].forEach((category) => {
    const subset = entries.filter((entry) => entry.record.category === category);
    if (!subset.length) return;
    printCategory(category, subset);
    subset.filter((entry) => entry.status !== "passed").forEach((entry) => {
      console.log(`    ${entry.status.toUpperCase().padEnd(14)} ${entry.record.file}`);
    });
  });

  const notices = [];
  if (!opts.withAppContract) notices.push("#3462 app-contract not requested (--with-app-contract)");
  BROWSER_CONTRACTS.forEach((name) => {
    if (!fs.existsSync(path.join(TESTS, name))) notices.push(`browser contract missing in this branch: ${name}`);
  });
  notices.forEach((notice) => console.log("  note: " + notice));

  const summary = totals(entries);
  const missingRequired = opts.requireAll && (summary.missing > 0 || !opts.withAppContract);
  const exitCode = summary.failed || summary.timeout || summary["static-failure"] || missingRequired
    ? 1
    : (summary["launch-failure"] ? 2 : 0);
  console.log(
    `Totals: ${summary.passed} passed, ${summary.failed} failed, ` +
    `${summary["launch-failure"]} launch failures, ${summary.skipped} skipped, ` +
    `${summary.timeout} timeouts, ${summary.missing} missing`,
  );

  const report = {
    issue: 3556,
    label,
    started_at: new Date(started).toISOString(),
    duration_ms: Date.now() - started,
    browser: browserInfo,
    options: { only: opts.only, with_app_contract: opts.withAppContract, require_all: opts.requireAll },
    totals: summary,
    categories: ["node", "browser", "shared-ui", "app-contract"]
      .map((category) => ({ category, totals: totals(entries.filter((entry) => entry.record.category === category)) }))
      .filter((item) => item.totals.passed + item.totals.failed + item.totals["launch-failure"] + item.totals.skipped + item.totals.timeout + item.totals.missing + item.totals["static-failure"] > 0),
    tests: entries.map((entry) => ({
      file: entry.record.file,
      category: entry.record.category,
      status: entry.status,
      duration_ms: entry.duration,
      output_tail: entry.status === "passed" ? "" : tailLines(entry.output, 30),
    })),
    isolated_run_dir: baseDir,
  };
  const reportPath = opts.json || path.join(os.tmpdir(), `gb-suite-baseline-${Date.now()}.json`);
  fs.writeFileSync(reportPath, JSON.stringify(report, null, 2) + "\n");
  console.log(`Report: ${reportPath}`);

  if (!opts.keep) {
    entries.forEach((entry) => {
      if (entry.dir && (entry.status === "passed" || entry.status === "missing" || entry.status === "skipped")) {
        fs.rmSync(entry.dir, { recursive: true, force: true });
      }
    });
  }
  process.exit(exitCode);
}

main().catch((error) => {
  console.error(error);
  process.exit(browser.EXIT_HARNESS);
});
