"use strict";

// #3402 — SPED has no generation/download route; the UI must say so truthfully
// and never announce a save that did not happen.
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var TAX = path.resolve(__dirname, "..", "tax", "tax.js");
var failures = [];
function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}

function fallbackTranslate(key, fallback, params) {
  var text = String(fallback == null ? key : fallback);
  if (!params) return text;
  return text.replace(/\{\s*\$?(\w+)\s*\}/g, function (match, name) {
    return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
  });
}

function element() {
  return {
    textContent: "",
    className: "",
    innerHTML: "",
    value: "",
    dataset: {},
    style: {},
    classList: { add: function () {}, remove: function () {} },
    addEventListener: function () {},
    setAttribute: function () {},
    appendChild: function () {},
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  };
}

function boot(fetchImpl) {
  var nodes = {};
  var sandbox = {
    console: { log: function () {}, warn: function () {}, error: function () {}, debug: function () {} },
    setTimeout: function () { return 1; },
    clearTimeout: function () {},
    Promise: Promise,
    fetch: fetchImpl,
    localStorage: { getItem: function () { return null; }, setItem: function () {} }
  };
  sandbox.console.info = function () {};
  sandbox.window = sandbox;
  sandbox.gbT = fallbackTranslate;
  sandbox.gbFormatDate = function () { return "today"; };
  sandbox.gbFormatCurrency = function (value) { return String(value); };
  sandbox.gbFormatDateTime = function () { return "now"; };
  sandbox.escapeHtml = function (value) { return String(value == null ? "" : value); };
  sandbox.addEventListener = function () {};
  sandbox.document = {
    getElementById: function (id) {
      if (!nodes[id]) nodes[id] = element();
      return nodes[id];
    },
    querySelectorAll: function () { return []; },
    querySelector: function () { return null; },
    createElement: function () { return element(); }
  };
  vm.runInNewContext(fs.readFileSync(TAX, "utf8"), sandbox, { filename: "tax.js" });
  return { sandbox: sandbox, nodes: nodes };
}

function tick() { return new Promise(function (resolve) { setTimeout(resolve, 0); }); }

(async function run() {
  var empty = boot(function () {
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve([]); } });
  });
  await tick();
  var api = empty.sandbox.GBTax;
  check(!!api, "tax.js exposes GBTax for regression checks");
  if (!api) process.exit(1);
  check(api.spedSupport.generate === false, "SPED generation is marked unavailable");
  check(api.spedSupport.download === false, "SPED download is marked unavailable");
  check(api.spedSupport.listRoute === "/api/tax/sped", "only the read-only list route is advertised");
  var reason = api.spedUnavailableReason();
  check(reason.indexOf("no route") !== -1, "the reason names the missing route: " + reason);
  check(empty.nodes.spedContribStatus.textContent.indexOf("cannot generate") !== -1,
    "an empty list explains that no file can be generated");
  var denied = boot(function () {
    return Promise.resolve({ ok: false, status: 401, json: function () { return Promise.resolve({}); } });
  });
  await tick();
  check(denied.nodes.spedContribStatus.textContent.indexOf("HTTP 401") !== -1,
    "an authorization failure is shown as such");
  check(denied.nodes.spedContribStatus.textContent.indexOf("sign in") !== -1,
    "the 401 message tells the user to sign in");

  var listed = boot(function () {
    return Promise.resolve({
      ok: true, status: 200,
      json: function () {
        return Promise.resolve([{ period: "2026-11", kind: "fiscal", status: "open" }]);
      }
    });
  });
  await tick();
  check(listed.nodes.spedFiscalStatus.textContent.indexOf("2026-11") !== -1,
    "a recorded period is reported with its status");
  check(listed.nodes.spedFiscalStatus.textContent.indexOf("generation not supported") !== -1,
    "the recorded period is not presented as a generated file");

  if (failures.length) {
    console.log("\n" + failures.length + " failure(s)");
    process.exit(1);
  }
  console.log("\nall tax SPED checks passed");
})();
