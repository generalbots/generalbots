#!/usr/bin/env node
"use strict";
/*
 * #3374 — offline regression for the weekly review actions and filters.
 * Runs the shipped Goals modules (01_state_utils.js + 17_weekly_review.js)
 * in a Node vm. The existing goals test owns rendering; this one owns the
 * interactive surface: filter binding, action routing, keyboard, saved scroll,
 * reload persistence and the retry action.
 *
 * Run: node botui/ui/suite/tests/issue_3374_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("assert");

const MODULES = path.resolve(__dirname, "..", "goals", "modules");
const STATE_SRC = fs.readFileSync(path.join(MODULES, "01_state_utils.js"), "utf8");
const REVIEW_SRC = fs.readFileSync(path.join(MODULES, "17_weekly_review.js"), "utf8");
const VIEW_SRC = fs.readFileSync(path.join(MODULES, "17a_review_view.js"), "utf8");
const GOALS_HTML = fs.readFileSync(path.resolve(__dirname, "..", "goals", "goals.html"), "utf8");

function item(id, title, objective, extra) {
  return Object.assign({
    objective_id: "obj-" + id, objective_title: objective, key_result_id: id,
    key_result_title: title, period: "q4-2026", level: "team",
    owner_id: "owner-1", owner_name: "Ada", unit: "x",
    department_id: null, team_id: "team-1", team_name: "Growth", department_name: null,
    baseline: 1, current: 3, target: 5, trend: 2,
    last_evidence_at: "2026-12-09T08:00:00Z", last_evidence_source: "auto",
    due_date: "2026-12-01", days_overdue: 12, has_data: true,
    categories: ["overdue_check_in"], next_action: "check_in",
    run_id: null, task_id: null, run_status: null, run_reason: null,
  }, extra || {});
}

const ITEMS = [
  item("kr-101", "Pipeline coverage", "Win enterprise", {
    categories: ["overdue_check_in", "pending_approval"], next_action: "review_outcome",
    run_id: "run-101", run_status: "running",
  }),
  item("kr-102", "Escalations", "Keep customers", {
    owner_id: "owner-2", owner_name: "Grace", team_id: null, team_name: null,
    department_id: "dept-9", department_name: "Support", unit: "cases",
    categories: ["pending_task"], next_action: "check_in", task_id: "task-102",
  }),
  item("kr-103", "Build time", "Ship faster", {
    period: "q1-2027", unit: "min", categories: ["off_track", "failed_automation"],
    next_action: "fix_run", run_id: "run-103", run_status: "failed",
    last_evidence_at: null, has_data: false,
  }),
  item("kr-104", "Handoff", "Win enterprise", {
    categories: ["pending_task"], next_action: "open_task", task_id: "task-104",
  }),
  item("kr-105", "Retention", "Keep customers", {
    owner_id: "owner-2", owner_name: "Grace", team_id: null, team_name: null,
    department_id: "dept-9", department_name: "Support",
    categories: ["off_track"], next_action: "review",
  }),
];

function parseRows(html) {
  return html.split("<article ").slice(1).map((block) => {
    const id = /data-review-item="([^"]*)"/.exec(block);
    const action = /data-review-action="([^"]*)"/.exec(block);
    const tab = /tabindex="(-?\d+)"/.exec(block);
    const row = {
      tabIndex: tab ? Number(tab[1]) : -1,
      focused: false,
      _attrs: { "data-review-item": id ? id[1] : "", "data-review-action": action ? action[1] : "" },
      getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(row._attrs, name) ? row._attrs[name] : null;
      },
      closest(selector) { return selector === "[data-review-item]" ? row : null; },
      focus() { row.focused = true; },
    };
    return row;
  });
}

function element(id, tag) {
  const node = {
    id: id || "", tagName: (tag || "div").toUpperCase(),
    _html: "", _text: "", _children: [], _listeners: {}, _attrs: {}, rows: [],
    value: "", scrollTop: 0, dataset: {}, tabIndex: -1, focused: false,
    classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
    addEventListener(type, handler) {
      (node._listeners[type] = node._listeners[type] || []).push(handler);
    },
    removeEventListener() {},
    emit(type, event) { (node._listeners[type] || []).forEach((fn) => fn(event || {})); },
    appendChild(child) { node._children.push(child); return child; },
    setAttribute(name, value) { node._attrs[name] = String(value); },
    getAttribute(name) {
      return Object.prototype.hasOwnProperty.call(node._attrs, name) ? node._attrs[name] : null;
    },
    focus() { node.focused = true; },
    closest() { return null; },
    querySelector() { return null; },
    querySelectorAll() { return []; },
    contains() { return false; },
  };
  Object.defineProperty(node, "textContent", {
    get() { return node._text; },
    set(value) { node._text = value == null ? "" : String(value); node._children = []; },
  });
  Object.defineProperty(node, "innerHTML", {
    get() { return node._html; },
    set(value) {
      node._html = value == null ? "" : String(value);
      if (node.id === "goals-review-list") {
        node.rows = parseRows(node._html);
      } else {
        const selected = /<option value="([^"]*)" selected/.exec(node._html);
        node.value = selected ? selected[1] : "";
      }
    },
  });
  return node;
}

function gbT(key, fallback) {
  return fallback === undefined ? key : String(fallback);
}

function makeEnv(fetchImpl) {
  const ids = ["goals-review-list", "goals-review-status", "goals-review-period",
    "goals-review-owner", "goals-review-team"];
  const registry = {};
  ids.forEach((id) => { registry[id] = element(id); });
  const scrollHost = element("goals-main");
  const body = element("body");
  const listeners = {};
  const document = {
    readyState: "complete", body, activeElement: null,
    getElementById(id) { return registry[id] || null; },
    createElement(tag) { return element("", tag); },
    createTextNode(text) { return { textContent: String(text) }; },
    querySelector(selector) { return selector === ".goals-app .goals-main" ? scrollHost : null; },
    querySelectorAll(selector) {
      return selector === "#goals-review-list [data-review-item]"
        ? registry["goals-review-list"].rows : [];
    },
    addEventListener(type, handler) { (listeners[type] = listeners[type] || []).push(handler); },
    removeEventListener() {},
    emit(type, event) { (listeners[type] || []).forEach((fn) => fn(event || {})); },
  };
  const window = {
    gbT, __gbGoals: {}, setTimeout(fn) { fn(); return 0; },
    addEventListener() {}, removeEventListener() {},
  };
  const sandbox = {
    window, document, fetch: fetchImpl,
    console: { log() {}, debug() {}, warn() {}, error() {} },
    Promise, JSON, Date, Object, Array, String, Number, RegExp, Math, isFinite,
  };
  vm.createContext(sandbox);
  vm.runInContext(STATE_SRC, sandbox, { filename: "01_state_utils.js" });
  vm.runInContext(REVIEW_SRC, sandbox, { filename: "17_weekly_review.js" });
  document.emit("DOMContentLoaded", {});
  return {
    app: window.__gbGoals, window, document, body, scrollHost,
    list: registry["goals-review-list"], status: registry["goals-review-status"],
    period: registry["goals-review-period"], owner: registry["goals-review-owner"],
    team: registry["goals-review-team"],
    open: { outcome: null, run: null, checkIn: null, link: null },
  };
}

function response(status, payload) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    json() { return Promise.resolve(payload); },
  });
}

function scenario(fetchImpl) {
  return makeEnv(fetchImpl || (() => response(200, {
    items: ITEMS.map((entry) => Object.assign({}, entry)), counts: {},
  })));
}

function stubActions(env) {
  env.window.openAutotaskOutcome = (id) => { env.open.outcome = id; };
  env.window.checkIn = (id) => { env.open.checkIn = id; };
  env.window.openDeepLink = (app, params) => { env.open.link = { app, params }; };
  env.app.openRunsForKeyResult = (id, title) => { env.open.run = { id, title }; };
  return env;
}

function click(env, attribute, value) {
  env.document.emit("click", { target: { closest(selector) {
    if (selector !== "[" + attribute + "]") return null;
    return { getAttribute(name) { return name === attribute ? value : null; } };
  } } });
}

function keydown(env, target, key) {
  const event = { key, target, prevented: false, preventDefault() { event.prevented = true; } };
  env.document.emit("keydown", event);
  return event;
}

function setFilter(env, select, value) {
  select.value = value;
  select.emit("change", {});
}

function tick() { return new Promise((resolve) => setImmediate(resolve)); }

let passed = 0;
let failed = 0;
async function test(name, fn) {
  try { await fn(); passed += 1; console.log("[PASS] " + name); }
  catch (error) { failed += 1; console.log("[FAIL] " + name + " :: " + (error && error.message)); }
}

(async () => {
  await test("each row names its own primary action and only its own run/task button", async () => {
    const env = scenario();
    await env.app.loadWeeklyReview();
    const html = env.list.innerHTML;
    ["review_outcome", "fix_run", "check_in", "open_task", "review"].forEach((action) => {
      assert.ok(html.includes('data-review-do="' + action + '"'), action + " row missing");
    });
    assert.ok(html.includes(">Review outcome<"), "review_outcome label missing");
    assert.ok(html.includes(">Fix run<"), "fix_run label missing");
    assert.ok(html.includes(">Open task<"), "open_task label missing");
    assert.ok(html.includes(">Open result<"), "review label missing");
    assert.strictEqual((html.match(/data-review-run=/g) || []).length, 2, "run buttons follow run_id");
    assert.strictEqual((html.match(/data-review-task=/g) || []).length, 1, "open_task does not duplicate its task button");
  });

  await test("period, owner and team select filters narrow in place and clear back", async () => {
    const env = scenario();
    await env.app.loadWeeklyReview();
    assert.strictEqual(env.period.dataset.bound, "1", "the period select is bound");
    assert.ok(env.team.innerHTML.includes("Growth"), "the team filter names the unit");
    assert.ok(env.team.innerHTML.includes("Support"), "the department filter names the unit");
    assert.ok(!env.team.innerHTML.includes(">dept-9<"), "the raw unit id stays out of the labels");

    setFilter(env, env.period, "q1-2027");
    assert.ok(env.list.innerHTML.includes("Build time"), "the period keeps its own row");
    assert.ok(!env.list.innerHTML.includes("Pipeline coverage"), "another period is filtered out");

    setFilter(env, env.period, "");
    setFilter(env, env.owner, "owner-2");
    assert.ok(env.list.innerHTML.includes("Escalations"), "the owner keeps her rows");
    assert.ok(!env.list.innerHTML.includes("Pipeline coverage"), "another owner is filtered out");

    setFilter(env, env.owner, "");
    setFilter(env, env.team, "team-1");
    assert.ok(env.list.innerHTML.includes("Handoff"), "team-1 keeps its rows");
    assert.ok(!env.list.innerHTML.includes("Retention"), "another team is filtered out");

    setFilter(env, env.team, "dept-9");
    assert.ok(env.list.innerHTML.includes("Retention"), "a department answers the team filter");
    assert.ok(!env.list.innerHTML.includes("Build time"), "a department does not match team-1");

    setFilter(env, env.team, "");
    setFilter(env, env.owner, "owner-1");
    setFilter(env, env.period, "q4-2026");
    assert.ok(env.list.innerHTML.includes("Pipeline coverage"), "the combined filters keep the row");
    assert.ok(!env.list.innerHTML.includes("Build time"), "the combined filters drop q1-2027");
    assert.ok(!env.list.innerHTML.includes("Retention"), "the combined filters drop owner-2");

    setFilter(env, env.owner, "");
    setFilter(env, env.period, "");
    assert.strictEqual(env.list.rows.length, 5, "cleared filters restore every row");
  });

  await test("an over-narrow filter and an empty payload say different things", async () => {
    const env = scenario();
    await env.app.loadWeeklyReview();
    setFilter(env, env.owner, "owner-2");
    setFilter(env, env.period, "q1-2027");
    assert.ok(env.list.innerHTML.includes("No item matches these filters."), "a filtered empty list says so");

    const empty = makeEnv(() => response(200, { items: [], counts: {} }));
    await empty.app.loadWeeklyReview();
    assert.ok(empty.list.innerHTML.includes("Nothing needs review this week."), "an empty week says so");
    assert.ok(!empty.list.innerHTML.includes("No item matches these filters."), "an empty week is not a filter result");
  });

  await test("a filter survives the reload that follows a save and the update is announced", async () => {
    const env = scenario();
    await env.app.loadWeeklyReview();
    setFilter(env, env.period, "q1-2027");
    await env.app.loadWeeklyReview({ announce: true });
    assert.strictEqual(env.app.reviewState().filters.period, "q1-2027", "the period survives the reload");
    assert.strictEqual(env.period.value, "q1-2027", "the select still shows the chosen period");
    assert.strictEqual(env.list.rows.length, 1, "the reloaded list stays filtered");
    assert.ok(env.status.textContent.includes("Weekly review updated."), "the reload announces the update");
  });

  await test("a row routes review_outcome, fix_run, check_in, open_task and review", async () => {
    const env = stubActions(scenario());
    await env.app.loadWeeklyReview();
    click(env, "data-review-open", "kr-101");
    assert.strictEqual(env.open.outcome, "kr-101", "review_outcome opens the AutoTask outcome");
    assert.strictEqual(env.open.checkIn, null, "review_outcome does not fall through");
    click(env, "data-review-open", "kr-103");
    assert.deepStrictEqual(env.open.run, { id: "kr-103", title: "Build time" }, "fix_run opens the runs view");
    click(env, "data-review-open", "kr-102");
    assert.strictEqual(env.open.checkIn, "kr-102", "check_in opens the check-in");
    click(env, "data-review-open", "kr-104");
    assert.strictEqual(env.open.link.app, "tasks", "open_task opens Tasks");
    assert.strictEqual(env.open.link.params.task_id, "task-104", "open_task carries the task id");
    env.open.checkIn = null;
    click(env, "data-review-open", "kr-105");
    assert.strictEqual(env.open.checkIn, "kr-105", "review opens the result as a check-in");
    const before = JSON.stringify(env.open);
    click(env, "data-review-open", "kr-404");
    assert.strictEqual(JSON.stringify(env.open), before, "an unknown row is ignored");
  });

  await test("the run and task buttons deep-link with the row identifiers", async () => {
    const env = stubActions(scenario());
    await env.app.loadWeeklyReview();
    click(env, "data-review-run", "run-101");
    assert.deepStrictEqual(env.open.run, { id: "kr-101", title: "Pipeline coverage" }, "the run button opens its key result");
    click(env, "data-review-task", "task-102");
    assert.strictEqual(env.open.link.app, "tasks", "the task button opens Tasks");
    assert.strictEqual(env.open.link.params.task_id, "task-102", "the task button carries the task id");
    click(env, "data-review-run", "run-404");
    assert.deepStrictEqual(env.open.run, { id: "kr-101", title: "Pipeline coverage" }, "an unknown run is ignored");
  });

  await test("without an outcome or runs handler the review falls back to a check-in", async () => {
    const env = scenario();
    await env.app.loadWeeklyReview();
    env.window.checkIn = (id) => { env.open.checkIn = id; };
    click(env, "data-review-open", "kr-101");
    assert.strictEqual(env.open.checkIn, "kr-101", "review_outcome degrades to a check-in");
    click(env, "data-review-open", "kr-103");
    assert.strictEqual(env.open.checkIn, "kr-103", "fix_run degrades to a check-in");
    env.open.checkIn = null;
    click(env, "data-review-run", "run-101");
    assert.strictEqual(env.open.checkIn, null, "a run button with no runs handler is inert");
  });

  await test("arrows move the roving tab stop; Enter/Space run the row, buttons keep theirs", async () => {
    const env = stubActions(scenario());
    await env.app.loadWeeklyReview();
    const rows = env.list.rows;
    assert.strictEqual(rows[0].tabIndex, 0, "the first row is the tab stop");
    assert.deepStrictEqual(rows.slice(1).map((row) => row.tabIndex), [-1, -1, -1, -1], "the rest are out of order");

    assert.ok(keydown(env, rows[0], "ArrowDown").prevented, "the arrow key is consumed");
    assert.strictEqual(rows[1].tabIndex, 0, "ArrowDown moves the tab stop");
    assert.ok(rows[1].focused, "ArrowDown focuses the next row");
    assert.strictEqual(rows[0].tabIndex, -1, "the previous tab stop is released");
    keydown(env, rows[1], "ArrowUp");
    assert.ok(rows[0].focused, "ArrowUp focuses the previous row");

    assert.ok(keydown(env, rows[1], "Enter").prevented, "Enter is consumed on the row");
    assert.strictEqual(env.open.checkIn, "kr-102", "Enter runs the row's check-in");
    assert.ok(keydown(env, rows[2], " ").prevented, "Space is consumed on the row");
    assert.deepStrictEqual(env.open.run, { id: "kr-103", title: "Build time" }, "Space runs the row's fix_run");

    env.open.checkIn = null;
    const button = { closest(selector) {
      if (selector === "[data-review-item]") return rows[1];
      if (selector === "button, a, input, select, textarea") return { tag: "button" };
      return null;
    } };
    const enter = keydown(env, button, "Enter");
    assert.ok(!enter.prevented, "Enter on a row button is left to the button");
    assert.strictEqual(env.open.checkIn, null, "a row button does not trigger the primary action");
  });

  await test("the scroll position is saved before an action and restored on the next render", async () => {
    const env = stubActions(scenario());
    await env.app.loadWeeklyReview();
    env.scrollHost.scrollTop = 88;
    click(env, "data-review-open", "kr-102");
    assert.strictEqual(env.app.reviewState().scroll, 88, "the action saves the reading position");
    env.scrollHost.scrollTop = 0;
    env.app.renderWeeklyReview();
    assert.strictEqual(env.scrollHost.scrollTop, 88, "the next render restores the reading position");
  });

  await test("a saved check-in reloads only while the review view is current", async () => {
    let fetches = 0;
    const env = makeEnv(() => {
      fetches += 1;
      return response(200, { items: ITEMS.map((entry) => Object.assign({}, entry)), counts: {} });
    });
    await env.app.loadWeeklyReview();
    assert.strictEqual(fetches, 1, "the initial load fetches once");
    env.app.state.currentView = "dashboard";
    env.body.emit("objectiveCreated", {});
    await tick();
    assert.strictEqual(fetches, 1, "another view does not reload the review");
    env.app.state.currentView = "review";
    env.body.emit("objectiveUpdated", {});
    await tick();
    assert.strictEqual(fetches, 2, "a saved check-in reloads the review");
    env.document.emit("goals:autotask-updated", {});
    await tick();
    assert.strictEqual(fetches, 3, "an AutoTask outcome also reloads the review");
  });

  await test("a failed load offers a retry action that reloads the list", async () => {
    let mode = "fail";
    const env = makeEnv(() => (mode === "fail" ? response(503, { error: "down" })
      : response(200, { items: ITEMS.map((entry) => Object.assign({}, entry)), counts: {} })));
    await env.app.loadWeeklyReview();
    assert.strictEqual(env.app.reviewState().failed, true, "the failure is recorded");
    assert.ok(env.status.textContent.includes("The review could not be loaded."), "the failure is announced");
    const retry = env.status._children.find((child) => child.tagName === "BUTTON");
    assert.ok(retry, "the status region exposes a retry button");
    assert.strictEqual(retry.textContent, "Retry", "the retry says what it does");
    mode = "ok";
    retry.emit("click", {});
    await tick();
    await tick();
    assert.strictEqual(env.app.reviewState().loaded, true, "the retry loads the review");
    assert.ok(env.list.innerHTML.includes("Pipeline coverage"), "the retry renders the list");
    assert.strictEqual(env.status.textContent, "", "the retry clears the error status");
  });

  await test("the review panel exposes labelled filters and a polite live status", async () => {
    ["goals-review-period", "goals-review-owner", "goals-review-team"].forEach((id) => {
      assert.ok(VIEW_SRC.includes('id="' + id + '"'), id + " is built by the panel");
    });
    assert.ok(VIEW_SRC.includes('role="status"'), "the status region has a role");
    assert.ok(VIEW_SRC.includes('aria-live="polite"'), "the status region is polite");
    assert.ok(VIEW_SRC.includes('aria-atomic="true"'), "the status region is atomic");
    assert.ok(VIEW_SRC.includes('data-i18n="goals-review-period"'), "the period label is catalogued");
    assert.ok(VIEW_SRC.includes('switchGoalsView("review")'), "the tab opens the review view");
    assert.ok(GOALS_HTML.includes("17_weekly_review.js"), "the review module is loaded");
    assert.ok(GOALS_HTML.includes("goals-review.css"), "the review styles are loaded");
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed > 0) process.exit(1);
})().catch((error) => {
  console.error("3374 offline review: FAIL", error);
  process.exit(1);
});
