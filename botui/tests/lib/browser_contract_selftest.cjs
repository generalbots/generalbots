"use strict";

/*
 * #3556 — offline self-test for the browser-contract bootstrap. It does not
 * launch a browser: it proves the executable verification and the
 * launch-vs-assertion classification with throwaway scripts in the OS temp dir.
 */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const harness = require("./browser_contract.cjs");

const root = fs.mkdtempSync(path.join(os.tmpdir(), "gb-chromium-selftest-"));
let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed += 1;
    console.log("[PASS] " + label);
  } else {
    failed += 1;
    console.error("[FAIL] " + label);
  }
}

function script(name, body, mode) {
  const file = path.join(root, name);
  fs.writeFileSync(file, "#!/bin/sh\n" + body + "\n", { mode: mode || 0o755 });
  return file;
}

try {
  const chromium = script("chromium", 'echo "Chromium 131.0.6778.85"');
  const verified = harness.verifyChromium({ CHROMIUM_PATH: chromium });
  check(verified.executablePath === chromium, "an executable Chromium path is accepted");
  check(/Chromium 131/.test(verified.version), "the version probe is recorded");

  const notChromium = script("bash", 'echo "GNU bash, version 5.2"');
  assert.throws(
    () => harness.verifyChromium({ CHROMIUM_PATH: notChromium }),
    (error) => error.kind === "launch" && error.code === "CHROMIUM_NOT_CHROMIUM",
  );
  check(true, "a non-Chromium executable is a launch failure");

  assert.throws(
    () => harness.verifyChromium({}),
    (error) => error.kind === "launch" && error.code === "CHROMIUM_PATH_UNSET",
  );
  check(true, "an unset CHROMIUM_PATH is a launch failure");

  assert.throws(
    () => harness.verifyChromium({ CHROMIUM_PATH: path.join(root, "nope") }),
    (error) => error.kind === "launch" && error.code === "CHROMIUM_PATH_MISSING",
  );
  check(true, "a missing executable is a launch failure");

  const plain = script("plain", "echo nope", 0o644);
  assert.throws(
    () => harness.verifyChromium({ CHROMIUM_PATH: plain }),
    (error) => error.kind === "launch" && error.code === "CHROMIUM_PATH_NOT_EXECUTABLE",
  );
  check(true, "a non-executable path is a launch failure");

  const broken = script("broken", "exit 7");
  assert.throws(
    () => harness.verifyChromium({ CHROMIUM_PATH: broken }),
    (error) => error.kind === "launch" && error.code === "CHROMIUM_VERSION_FAILED",
  );
  check(true, "a failing version probe is a launch failure");

  const assertion = new Error("expected true");
  check(harness.classifyFailure(assertion) === "assertion", "ordinary errors stay assertions");
  check(harness.classifyFailure(new harness.LaunchFailure("X", "no browser")) === "launch",
    "LaunchFailure is classified as a launch problem");
  check(/^FAIL expected true/.test(harness.formatFailure(assertion)),
    "assertion output starts with FAIL");
  check(/^LAUNCH-FAIL X: no browser/.test(harness.formatFailure(new harness.LaunchFailure("X", "no browser"))),
    "launch output starts with LAUNCH-FAIL and the code");
} finally {
  fs.rmSync(root, { recursive: true, force: true });
}

console.log((failed ? "FAILED " : "OK ") + passed + " passed, " + failed + " failed");
process.exit(failed ? 1 : 0);
