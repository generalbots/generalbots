#!/usr/bin/env node
"use strict";

/*
 * #4049 — a slow Q1 objectives response populated the list while the period
 * selector said Q2: `loadObjectives` committed whatever finished last, so the
 * sidebar, cards and table could show the previous period under the current
 * filter. A failed obsolete request could also wipe the current results.
 *
 * This offline Node/VM regression loads the shipped goals modules (state, the
 * query builder, the hierarchy model and the period/level filter boot) over the
 * deterministic mini DOM and controlled fetch deferreds. It proves:
 *   1. reversing the Q1/Q2 responses leaves only Q2 in the list, cards and
 *      table, and fires `goals:objectives-loaded` once;
 *   2. an obsolete failure never clears current results, while a current
 *      failure says so in all three surfaces and retries with the same filters;
 *   3. rapid period/level/status changes keep only the latest response, "All
 *      periods" drops the period parameter, client-side search stays local and
 *      a stale detail selection is reset.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4049_goals_period_stale_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULES = [
  "botui/ui/suite/goals/modules/01_state_utils.js",
  "botui/ui/suite/goals/modules/02_shell.js",
  "botui/ui/suite/goals/modules/14_hierarchy_model.js",
  "botui/ui/suite/goals/modules/03_objectives.js",
  "botui/ui/suite/goals/modules/14c_hierarchy_boot.js",
];

let passed = 0;
let failed = 0;
const failures = [];

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + label);
    return;
  }
  failed += 1;
  failures.push(label + (detail ? " — " + detail : ""));
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function tick() {
  return new Promise((resolve) => setImmediate(resolve));
}

async function settle() {
  await tick();
  await tick();
  await tick();
}

function objective(id, title) {
  return {
    id: id,
    title: title,
    status: "on_track",
    progress: 0.5,
    owner_name: "Ana",
    level: "company",
  };
}

function bodyMarkup() {
  return `
    <div class="goals-app">
      <div id="objectives-list" role="list"></div>
      <div class="objectives-grid" role="list"></div>
      <div id="objectives-table-body" role="rowgroup"></div>
      <aside id="details-panel" class="details-panel">
        <div id="objective-details"></div>
      </aside>
      <p id="goals-status" role="status" aria-live="polite"></p>
    </div>
    <select id="period-select">
      <option value="q1-2026">Q1 2026</option>
      <option value="q2-2026">Q2 2026</option>
      <option value="q3-2026">Q3 2026</option>
      <option value="q4-2026">Q4 2026</option>
    </select>
    <select id="goals-level-filter">
      <option value="all">All levels</option>
      <option value="team">Team</option>
      <option value="company">Company</option>
    </select>
  `;
}

function boot() {
  const document = createDocument();
  document.body.innerHTML = bodyMarkup();
  const calls = [];
  const events = { loaded: 0 };

  function fetchImpl(url) {
    let resolve;
    const promise = new Promise((done) => { resolve = done; });
    calls.push({ url: String(url), resolve: resolve });
    return promise;
  }

  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    Map,
    Set,
    setTimeout,
    clearTimeout,
    document,
    fetch: fetchImpl,
    CustomEvent: function CustomEvent(type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    gbT: (key, fallback) => fallback || key,
    gbFormatDate: (value) => String(value == null ? "" : value),
    gbLog: { debug() {} },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(fs.readFileSync(path.join(ROOT, rel), "utf8"), sandbox, {
      filename: path.basename(rel),
    });
  });
  document.addEventListener("goals:objectives-loaded", function () {
    events.loaded += 1;
  });
  return { sandbox, app: sandbox.window.__gbGoals, document, calls, events };
}

function ok(body) {
  return { ok: true, status: 200, json: () => Promise.resolve(body) };
}

function failure() {
  return { ok: false, status: 500, json: () => Promise.resolve({ error: "boom" }) };
}

function setSelect(env, id, value) {
  const node = env.document.getElementById(id);
  node.value = value;
  node.dispatchEvent({
    type: "change",
    target: node,
    preventDefault() {},
    stopPropagation() {},
  });
}

function listText(env) {
  return env.document.getElementById("objectives-list").textContent;
}

function gridText(env) {
  return env.document.querySelector(".goals-app .objectives-grid").textContent;
}

function tableText(env) {
  return env.document.getElementById("objectives-table-body").textContent;
}

function retryButtons(env) {
  return env.document.querySelectorAll("[data-goals-load-retry]").length;
}

async function release(env, index, response) {
  env.calls[index].resolve(response);
  await settle();
}

async function reversedResponsesKeepTheLatestPeriod() {
  const env = boot();
  setSelect(env, "period-select", "q1-2026");
  setSelect(env, "period-select", "q2-2026");
  check(env.calls.length === 2, "the two period selections issued two reads", String(env.calls.length));
  check(env.calls[0].url.indexOf("period=q1-2026") !== -1, "Q1 read carried period=q1-2026", env.calls[0].url);
  check(env.calls[1].url.indexOf("period=q2-2026") !== -1, "Q2 read carried period=q2-2026", env.calls[1].url);
  check(env.document.getElementById("period-select").value === "q2-2026",
    "the selector stayed on q2-2026", env.document.getElementById("period-select").value);

  // The reproduction resolves the newer request first.
  await release(env, 1, ok([objective("q2", "Second quarter")]));
  check(listText(env).indexOf("Second quarter") !== -1, "Q2 response filled the sidebar", listText(env));

  // ... and releases the older one afterwards.
  await release(env, 0, ok([objective("q1", "First quarter")]));
  check(listText(env).indexOf("Second quarter") !== -1, "the late Q1 response kept Q2 in the sidebar", listText(env));
  check(listText(env).indexOf("First quarter") === -1, "the sidebar never showed Q1", listText(env));
  check(gridText(env).indexOf("Second quarter") !== -1 && gridText(env).indexOf("First quarter") === -1,
    "the cards stayed on Q2", gridText(env));
  check(tableText(env).indexOf("Second quarter") !== -1 && tableText(env).indexOf("First quarter") === -1,
    "the table stayed on Q2", tableText(env));
  check(env.app.state.objectives.length === 1 && env.app.state.objectives[0].id === "q2",
    "shared state kept the Q2 payload", JSON.stringify(env.app.state.objectives));
  check(env.events.loaded === 1, "an obsolete response fired no loaded event", String(env.events.loaded));
}

async function failuresRespectTheSequenceAndRetryTheSameFilters() {
  const env = boot();
  setSelect(env, "period-select", "q1-2026");
  setSelect(env, "period-select", "q2-2026");
  await release(env, 1, ok([objective("q2", "Second quarter")]));
  const before = listText(env);
  const eventsBefore = env.events.loaded;

  // The obsolete Q1 request fails after Q2 already rendered.
  await release(env, 0, failure());
  check(listText(env) === before, "a failed obsolete read kept the current list", listText(env));
  check(listText(env).indexOf("could not be loaded") === -1, "a failed obsolete read showed no failure", listText(env));
  check(retryButtons(env) === 0, "a failed obsolete read offered no retry", String(retryButtons(env)));
  check(env.events.loaded === eventsBefore, "a failed obsolete read fired no loaded event", String(env.events.loaded));

  // The current request fails: all three surfaces explain it and offer a retry.
  setSelect(env, "period-select", "q3-2026");
  const currentUrl = env.calls[env.calls.length - 1].url;
  await release(env, env.calls.length - 1, failure());
  check(listText(env).indexOf("Objectives could not be loaded.") !== -1,
    "a current failure explained itself in the sidebar", listText(env));
  check(gridText(env).indexOf("Objectives could not be loaded.") !== -1,
    "a current failure explained itself on the cards", gridText(env));
  check(tableText(env).indexOf("Objectives could not be loaded.") !== -1,
    "a current failure explained itself in the table", tableText(env));
  check(retryButtons(env) === 3, "each failed surface offered one retry", String(retryButtons(env)));

  const callsBefore = env.calls.length;
  env.document.querySelector("[data-goals-load-retry]").click();
  check(env.calls.length === callsBefore + 1, "Retry issued one read", String(env.calls.length - callsBefore));
  check(env.calls[env.calls.length - 1].url === currentUrl,
    "Retry kept period, level and status together", env.calls[env.calls.length - 1].url);
  await release(env, env.calls.length - 1, ok([objective("q3", "Third quarter")]));
  check(listText(env).indexOf("Third quarter") !== -1, "Retry replaced the failure with the answer", listText(env));
  check(retryButtons(env) === 0, "a successful retry removed the failure controls", String(retryButtons(env)));
  check(env.events.loaded === eventsBefore + 1, "only the retried answer fired a loaded event", String(env.events.loaded));
}

async function rapidFiltersSearchAndStaleSelection() {
  const env = boot();

  // Six selections in a row; only the sixth (All periods, every level, every
  // status) may render. The URL of each intermediate one is asserted too.
  setSelect(env, "period-select", "q1-2026");
  env.app.state.filters.status = "at_risk";
  setSelect(env, "goals-level-filter", "team");
  setSelect(env, "period-select", "q2-2026");
  setSelect(env, "goals-level-filter", "company");
  env.app.state.filters.status = "all";
  setSelect(env, "period-select", "all");
  setSelect(env, "goals-level-filter", "all");
  check(env.calls.length === 6, "every rapid selection issued its read", String(env.calls.length));
  check(env.calls[1].url.indexOf("level=team") !== -1 &&
    env.calls[1].url.indexOf("period=q1-2026") !== -1 &&
    env.calls[1].url.indexOf("status=at_risk") !== -1,
    "a combined read carried level, period and status", env.calls[1].url);
  check(env.calls[5].url === "/api/goals/objectives",
    "All periods dropped the period and every other filter", env.calls[5].url);

  const titles = ["Q1 team risk", "Q1 level change", "Q2 company", "Company result", "Status all", "All periods quarter"];
  await release(env, 5, ok([objective("all", titles[5])]));
  for (let index = 4; index >= 0; index -= 1) {
    await release(env, index, ok([objective("stale-" + index, titles[index])]));
  }
  check(env.app.state.objectives.length === 1 && env.app.state.objectives[0].id === "all",
    "only the newest of the rapid selections rendered", JSON.stringify(env.app.state.objectives));
  check(listText(env).indexOf("All periods quarter") !== -1, "the sidebar kept the newest selection", listText(env));
  for (let index = 0; index < 5; index += 1) {
    check(listText(env).indexOf(titles[index]) === -1,
      "obsolete selection '" + titles[index] + "' never rendered", listText(env));
  }
  check(env.events.loaded === 1, "the rapid burst fired one loaded event", String(env.events.loaded));

  // Client-side search filters what is loaded and never reaches the network.
  const callsBefore = env.calls.length;
  env.app.state.search = "absent";
  env.app.renderObjectives();
  check(listText(env).indexOf("No objective matches that search.") !== -1,
    "search narrowed the loaded list", listText(env));
  check(env.app.state.objectives.length === 1, "search never changed the loaded payload");
  check(env.calls.length === callsBefore, "search issued no request", String(env.calls.length - callsBefore));
  env.app.state.search = "";

  // A detail selection from an older payload cannot survive the new list.
  env.document.getElementById("objective-details").innerHTML = "<h2>First quarter</h2>";
  env.app.state.selectedObjective = { id: "q1", title: "First quarter" };
  setSelect(env, "period-select", "q4-2026");
  await release(env, env.calls.length - 1, ok([objective("all", "All periods quarter")]));
  check(env.app.state.selectedObjective === null, "a stale detail selection was reset",
    JSON.stringify(env.app.state.selectedObjective));
  check(env.document.getElementById("objective-details").textContent.indexOf("Select an objective first.") !== -1,
    "the details panel returned to its placeholder",
    env.document.getElementById("objective-details").textContent);
  check(env.document.getElementById("details-panel").classList.contains("collapsed"),
    "the details panel was collapsed with the reset selection");
  check(env.document.querySelectorAll(".objective-card.selected").length === 0,
    "no card stayed marked as selected");
}

async function main() {
  await reversedResponsesKeepTheLatestPeriod().catch((error) => {
    check(false, "reversing the Q1 and Q2 responses", error && (error.message || String(error)));
  });
  await failuresRespectTheSequenceAndRetryTheSameFilters().catch((error) => {
    check(false, "list failures respect the sequence", error && (error.message || String(error)));
  });
  await rapidFiltersSearchAndStaleSelection().catch((error) => {
    check(false, "rapid filters, search and stale selection", error && (error.message || String(error)));
  });

  console.log("");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  if (failures.length) console.log("FAILURES: " + failures.join("; "));
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FATAL " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
