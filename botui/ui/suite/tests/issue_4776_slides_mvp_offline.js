#!/usr/bin/env node
"use strict";
/*
 * #4776 — offline regression for Slides MVP boot, seeded deck discovery and
 * honest empty/error state. Run with:
 *   node botui/ui/suite/tests/issue_4776_slides_mvp_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.join(__dirname, "..");
let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}
function read(pathname) {
  return fs.readFileSync(pathname, "utf8");
}

function makeSandbox(fetchImpl) {
  const calls = { opened: [], blank: 0, status: [] };
  const sandbox = {
    console: console,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    Math: Math,
    Error: Error,
    Promise: Promise,
    encodeURIComponent: encodeURIComponent,
    fetch: fetchImpl,
    gbT: function (key, fallback) { return fallback == null ? key : String(fallback); },
    loadDeckById: function (id) {
      calls.opened.push(id);
      return Promise.resolve({ ok: true, id: id });
    },
    loadNewBlankDeck: function () { calls.blank += 1; },
    openedDeckStatus: function (message) { calls.status.push(message); }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(
    read(path.join(SUITE, "slides", "modules", "00b_boot_deck.js")),
    sandbox,
    { filename: "00b_boot_deck.js" }
  );
  return { sandbox, calls };
}

function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}

async function main() {
  const bootSource = read(path.join(SUITE, "slides", "modules", "00b_boot_deck.js"));
  const initSource = read(path.join(SUITE, "slides", "modules", "99_init.js"));
  const html = read(path.join(SUITE, "slides", "slides.html"));
  check(bootSource.indexOf('"use strict";') === 0, "boot module is strict mode");
  check(html.indexOf("00b_boot_deck.js") >= 0, "slides.html loads the boot module");
  check(html.indexOf("00b_boot_deck.js") < html.indexOf("modules/99_init.js"),
    "boot module is loaded before 99_init.js");
  check(initSource.indexOf("window.gbSlidesBootDefaultDeck()") >= 0,
    "slidesInit delegates the default boot to the deck list");
  check(bootSource.indexOf("/api/slides/list") >= 0,
    "boot module asks the persisted presentation list");
  check(bootSource.indexOf("slides-files-permission") >= 0 &&
    bootSource.indexOf("slides-files-unavailable") >= 0,
    "boot failures use localized catalog keys");

  // 1. Seeded deck present: open the newest persisted deck, not a blank local deck.
  const seeded = makeSandbox(function (url) {
    check(url === "/api/slides/list", "list endpoint requested on boot");
    return jsonResponse(200, [
      { id: "seeded-deck-4776", name: "Sample Deck", slide_count: 4 },
      { id: "older-deck", name: "Older", slide_count: 2 }
    ]);
  });
  const seededResult = await seeded.sandbox.gbSlidesBootDefaultDeck();
  check(seededResult && seededResult.ok === true &&
    seeded.calls.opened.length === 1 && seeded.calls.opened[0] === "seeded-deck-4776",
    "boot opens the newest persisted deck");
  check(seeded.calls.blank === 0, "boot does not create a blank local deck when a deck exists");

  // 2. Empty library: honest blank local deck.
  const empty = makeSandbox(function () { return jsonResponse(200, []); });
  const emptyResult = await empty.sandbox.gbSlidesBootDefaultDeck();
  check(emptyResult && emptyResult.blank === true && empty.calls.blank === 1,
    "empty library opens one blank local deck");
  check(empty.calls.opened.length === 0 && empty.calls.status.length === 0,
    "empty library is not reported as an error");

  // 3. Placeholder ids and malformed rows are never opened.
  const placeholders = makeSandbox(function () {
    return jsonResponse(200, [
      { id: "current" },
      { id: "new" },
      { id: " " },
      { name: "no id" },
      { id: "valid-deck" }
    ]);
  });
  await placeholders.sandbox.gbSlidesBootDefaultDeck();
  check(placeholders.calls.opened.length === 1 &&
    placeholders.calls.opened[0] === "valid-deck",
    "placeholder ids are skipped and a valid deck id is opened");

  // 4. Permission failure: localized permission status, then blank deck.
  const denied = makeSandbox(function () { return jsonResponse(403, { error: "forbidden" }); });
  const deniedResult = await denied.sandbox.gbSlidesBootDefaultDeck();
  check(deniedResult && deniedResult.ok === false, "403 reports a failed boot");
  check(denied.calls.status.length === 1 &&
    denied.calls.status[0] === "Sign in to see your presentations.",
    "403 shows the localized permission state");
  check(denied.calls.blank === 1 && denied.calls.opened.length === 0,
    "403 still leaves an honest blank local deck");

  // 5. Network/unavailable failure: localized unavailable status, no fake deck.
  const offline = makeSandbox(function () {
    return Promise.reject(new Error("network down"));
  });
  const offlineResult = await offline.sandbox.gbSlidesBootDefaultDeck();
  check(offlineResult && offlineResult.ok === false &&
    offlineResult.reason === "network down",
    "network failure reports the reason");
  check(offline.calls.status.length === 1 &&
    offline.calls.status[0].indexOf("unavailable right now") >= 0,
    "network failure shows the localized unavailable state");
  check(offline.calls.blank === 1 && offline.calls.opened.length === 0,
    "network failure falls back to the local blank deck");

  // 6. Missing fetch/loader: offline harnesses still get a blank deck.
  const minimal = makeSandbox(null);
  const minimalResult = await minimal.sandbox.gbSlidesBootDefaultDeck();
  check(minimalResult && minimalResult.ok === false && minimalResult.reason === "unavailable" &&
    minimal.calls.blank === 1,
    "missing fetch falls back to a blank local deck");

  if (failures.length) {
    console.error("\n" + failures.length + " failed, " + passed + " passed");
    process.exit(1);
  }
  console.log("issue_4776_slides_mvp_offline.js: " + passed + " passed");
}

main().catch(function (error) {
  console.error(error);
  process.exit(1);
});
