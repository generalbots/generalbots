"use strict";
/* #3083 — the Mail send guard, unit-tested without a browser.
 * Run: node tests/ui_orchestrator_mail_guard.test.js
 *
 * The guard lives in the orchestrator IIFE, so the module is loaded in a
 * minimal window/document shim and asserted through the exported function.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULE = path.join(__dirname, "..", "ui", "suite", "js", "ui-orchestrator", "99_execute.js");

let passed = 0;
let failed = 0;

function check(actual, expected, label) {
  if (actual === expected) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + ": expected " + expected + ", got " + actual);
  }
}

function load() {
  const sandbox = {
    window: { dispatchEvent: function () {} },
    document: {
      __gb_mod_ui_orchestrator: {
        s: { ACTIVE: null },
        reportStep: function () {},
        ensureOverlay: function () {},
        resetStepCard: function () {},
        EXECUTORS: {},
        openApp: function () { return Promise.resolve(true); },
        waitFor: function () { return Promise.resolve(null); },
        normalize: function (v) { return String(v || ""); },
        STEP_TIMEOUT_MS: 1000,
        getElementRect: function () { return {}; },
        moveCursorTo: function (_rect, done) { done(); },
        highlightFlash: function () {},
        pulseClick: function () {},
      },
    },
    CustomEvent: function () {},
    Promise: Promise,
    setTimeout: function (fn) { return fn(); },
    console: console,
  };
  sandbox.window.document = sandbox.document;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox);
  return sandbox.window.GBUiOrchestrator;
}

const orchestrator = load();
if (!orchestrator || typeof orchestrator.isMailSendStep !== "function") {
  console.error("FAIL the guard is not exported");
  process.exit(1);
}

const guard = orchestrator.isMailSendStep;

check(guard({ op: "click", label: "send" }, { app: "mail" }), true, "mail click send");
check(guard({ op: "click", label: "Send" }, { app: "mail" }), true, "mail click Send");
check(guard({ op: "click", label: "Enviar" }, { app: "mail" }), true, "mail click Enviar");
check(guard({ op: "submit" }, { app: "mail" }), true, "mail form submit");
check(guard({ op: "click", label: "Compose" }, { app: "mail" }), false, "mail click compose");
check(guard({ op: "fill", field: "To", value: "a@b.c" }, { app: "mail" }), false, "mail fill");
check(guard({ op: "click", label: "Send" }, { app: "campaigns" }), false, "other app send");
check(guard({ op: "click", app: "mail", label: "Send" }, { app: "drive" }), true, "step app wins");
check(guard(null, { app: "mail" }), false, "missing step");

if (failed) {
  console.error(failed + " failed, " + passed + " passed");
  process.exit(1);
}
console.log("ui_orchestrator_mail_guard: " + passed + " passed");
