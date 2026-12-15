#!/usr/bin/env node
"use strict";

/*
 * #3994 — Plan day offsets are calendar days, not 86 400 000 ms.
 *
 * Freezing the local clock on 2026-12-15 must give a new task a 2026-12-22
 * deadline in the editor and in the intercepted create payload. The demo
 * tasks and the timeline horizon must span the intended civil days across a
 * daylight-saving transition and a month boundary. Runs the shipped Plan
 * modules in a Node vm with a tiny DOM: no server, no browser, no cargo.
 *
 * 02_render is deliberately not loaded — the Gantt renderer exception is a
 * different issue (#3992); this regression exercises the date calculation on
 * its own.
 */

process.env.TZ = "America/New_York";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SERVER_PLAN_ID = "12345678-1234-1234-1234-123456789012";

function civil(timestamp) {
  const date = new Date(timestamp);
  return [date.getFullYear(), date.getMonth() + 1, date.getDate()]
    .map(function (value) { return String(value).padStart(2, "0"); }).join("-");
}

function boot(frozenTime) {
  let now = frozenTime;
  class FrozenDate extends Date {
    constructor(...args) {
      if (args.length) super(...args);
      else super(now);
    }
    static now() { return now; }
  }

  const document = createDocument();
  for (const [id, tag] of [["plan-modal-container", "div"], ["saveStatus", "p"]]) {
    const node = document.createElement(tag);
    node.id = id;
    document.body.appendChild(node);
  }

  const calls = [];
  const cache = new Map();
  const sandbox = {
    Date: FrozenDate,
    document,
    console,
    localStorage: {
      getItem(key) { return cache.has(key) ? cache.get(key) : null; },
      setItem(key, value) { cache.set(key, value); }
    },
    sessionStorage: { getItem() { return null; } },
    gbFormatDate() { return "date"; },
    GBModal: { prompt() { return "add QA steps"; }, alert() {} },
    fetch(url, options) {
      const body = options && options.body ? JSON.parse(options.body) : null;
      calls.push({ url, body });
      if (url === "/api/plan/ai/assist") {
        return Promise.resolve({ ok: true, json: async () => ({ ok: true, suggestions: [{ title: "QA" }] }) });
      }
      return Promise.resolve({ ok: true, json: async () => ({ ok: true }) });
    }
  };
  sandbox.window = sandbox;
  const context = vm.createContext(sandbox);
  for (const name of ["01_state_helpers", "03_editor_actions"]) {
    const filename = path.join(__dirname, "../plan/modules", name + ".js");
    vm.runInContext(fs.readFileSync(filename, "utf8"), context, { filename });
  }
  return {
    app: sandbox.__gbPlan,
    calls,
    document,
    freeze(time) { now = time; }
  };
}

async function main() {
  const { app, calls, document, freeze } = boot(new Date(2026, 11, 15, 16, 0, 0, 0).getTime());

  assert.equal(civil(app.today()), "2026-12-15", "today() is the frozen civil day");
  assert.equal(new Date(app.today()).getHours(), 0, "today() starts at local midnight");

  // A new task opens with a seven-calendar-day deadline: the reported bug
  // rendered both date inputs as the same day because 7 ms is one day of
  // civil time only after multiplying by 86 400 000.
  app.Store.load();
  app.Store.data.id = SERVER_PLAN_ID;
  calls.length = 0;
  app.promptNewTask("todo");
  assert.equal(document.getElementById("f-start").getAttribute("value"), "2026-12-15");
  assert.equal(document.getElementById("f-end").getAttribute("value"), "2026-12-22");

  const create = calls.find(function (call) { return call.url === "/api/plan/task"; });
  // #3993 may defer creation to Save; when a create is issued unmodified, its
  // payload must carry the same civil deadline.
  if (create) {
    assert.equal(civil(create.body.start), "2026-12-15");
    assert.equal(civil(create.body.end), "2026-12-22");
    assert.equal(app.daysBetween(create.body.start, create.body.end), 7);
  }
  const draft = app.Store.data.tasks.find(function (task) { return task.title === "Nova tarefa"; });
  if (draft) {
    assert.equal(civil(draft.start), "2026-12-15");
    assert.equal(civil(draft.end), "2026-12-22");
    assert.equal(app.daysBetween(draft.start, draft.end), 7);
  }

  // The AI-suggested defaults share the same seven-day window.
  calls.length = 0;
  await app.onAiAssist();
  const suggested = app.Store.data.tasks.filter(function (task) { return task.title === "QA"; });
  assert.equal(suggested.length, 1, "AI suggestion became one task");
  assert.equal(civil(suggested[0].start), "2026-12-15");
  assert.equal(civil(suggested[0].end), "2026-12-22");

  // Demo tasks cross a month boundary and the spring DST transition
  // (2026-03-08): a five-day span is 119 hours, not 120.
  freeze(new Date(2026, 2, 14, 16, 0, 0, 0).getTime());
  app.Store.data.tasks = [];
  app.Store.seed();
  const seeded = app.Store.data.tasks;
  assert.equal(seeded.length, 7, "seed builds the seven demo tasks");
  assert.equal(civil(seeded[0].start), "2026-02-28");
  assert.equal(civil(seeded[0].end), "2026-03-07");
  assert.equal(app.daysBetween(seeded[0].start, seeded[0].end), 7);
  assert.equal(app.daysBetween(seeded[1].start, seeded[1].end), 5);
  assert.equal((seeded[1].end - seeded[1].start) / 3600000, 119, "DST week is 119 hours");
  assert.equal(civil(seeded[6].start), "2026-03-30");
  assert.equal(civil(seeded[6].end), "2026-04-03");
  assert.equal(app.daysBetween(seeded[6].start, seeded[6].end), 4);
  const bounds = app.timelineBounds(seeded);
  assert.equal(civil(bounds.start), "2026-02-28");
  assert.equal(bounds.totalDays, 48, "last day + 30 days + 4 padding");

  // Saved timestamps may sit at noon; comparing civil dates must not round a
  // 25-hour local day into the next date.
  const noonMonday = new Date(2026, 11, 1, 12, 0, 0, 0).getTime();
  const noonNextMonday = new Date(2026, 11, 8, 12, 0, 0, 0).getTime();
  assert.equal(app.daysBetween(noonMonday, noonNextMonday), 7);
  assert.equal(app.daysBetween(noonMonday, new Date(2026, 11, 1, 23, 59, 0, 0).getTime()), 0);

  // Calendar arithmetic over a DST end and a year boundary keeps the local
  // hour and lands on the next civil date.
  const saturday = new Date(2026, 9, 31, 9, 0, 0, 0).getTime();
  const sunday = app.addDays(saturday, 1);
  assert.equal(civil(sunday), "2026-11-01");
  assert.equal(new Date(sunday).getHours(), 9);
  assert.equal((sunday - saturday) / 3600000, 25, "DST day is 25 hours");
  assert.equal(civil(app.addDays(new Date(2026, 11, 31, 12).getTime(), 1)), "2027-01-01");

  // An intentional same-day task keeps start === end: no guessed duration.
  const sameDay = new Date(2026, 11, 15, 12, 0, 0, 0).getTime();
  assert.equal(app.addDays(sameDay, 0), sameDay);
  assert.equal(app.daysBetween(sameDay, sameDay), 0);
  const sameDayBounds = app.timelineBounds([{ start: sameDay, end: sameDay }], sameDay);
  assert.equal(civil(sameDayBounds.start), "2026-12-15");
  assert.equal(sameDayBounds.totalDays, 34, "horizon never shrinks below current day + 30");
  assert.equal(app.timelineBounds([], sameDay).totalDays, 34);

  console.log("issue 3994 plan calendar-day offsets: ok");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
