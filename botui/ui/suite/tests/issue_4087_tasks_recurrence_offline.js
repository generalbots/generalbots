#!/usr/bin/env node
"use strict";

/*
 * #4087 — manual recurring tasks: occurrence preview, DST, monthly gaps,
 * per-date exceptions, idempotent materialization and scoped edits.
 *
 * Offline only: loads the shipped recurrence engine and store in a vm with
 * deterministic storage/fetch. No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4087_tasks_recurrence_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const ENGINE = path.join(SUITE, "tasks/tasks-recurrence.js");
const STORE = path.join(SUITE, "tasks/tasks-recurrence-store.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "tasks-repeat", "tasks-repeat-none", "tasks-repeat-daily", "tasks-repeat-weekly",
  "tasks-repeat-monthly", "tasks-repeat-start", "tasks-repeat-time", "tasks-repeat-weekday",
  "tasks-repeat-monthday", "tasks-repeat-timezone", "tasks-repeat-end", "tasks-repeat-end-never",
  "tasks-repeat-end-until", "tasks-repeat-end-count", "tasks-repeat-count-label",
  "tasks-repeat-rule-weekly", "tasks-repeat-rule-monthly", "tasks-repeat-rule-daily",
  "tasks-repeat-rule-end-until", "tasks-repeat-rule-end-count", "tasks-repeat-rule-end-never",
  "tasks-repeat-skip", "tasks-repeat-move", "tasks-repeat-moved", "tasks-repeat-empty",
  "tasks-repeat-required", "tasks-repeat-created", "tasks-repeat-partial", "tasks-repeat-series",
  "tasks-repeat-scope", "tasks-repeat-scope-this", "tasks-repeat-scope-following",
  "tasks-repeat-cancel-future", "tasks-repeat-cancelled", "tasks-repeat-conflict",
  "tasks-repeat-completed-preserved", "tasks-repeat-saved", "tasks-repeat-save-failed",
];
let passed = 0;

function check(condition, label, detail) {
  assert.ok(condition, label + (detail === undefined ? "" : " — " + detail));
  passed += 1;
}

function makeStore() {
  const data = Object.create(null);
  return {
    getItem(key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem(key, value) { data[key] = String(value); },
    removeItem(key) { delete data[key]; },
  };
}

function makeWorld(options) {
  const opts = options || {};
  const calls = [];
  const queue = [];
  let id = 0;
  const sandbox = {
    console,
    localStorage: makeStore(),
    crypto: { randomUUID: () => "uuid-" + (++id) },
    gbT: (key, fallback, params) => {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    fetch: (url, request) => {
      const call = { url, request, body: request && request.body ? JSON.parse(request.body) : null };
      calls.push(call);
      const next = queue.shift();
      if (next && next.reject) return Promise.reject(new Error(next.reject));
      return Promise.resolve({
        ok: true,
        status: 201,
        json: () => Promise.resolve({ task: { id: (next && next.id) || "task-" + calls.length } }),
      });
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(ENGINE, "utf8"), sandbox, { filename: ENGINE });
  vm.runInContext(fs.readFileSync(STORE, "utf8"), sandbox, { filename: STORE });
  return { R: sandbox.TasksRecurrence, sandbox, calls, queue };
}

const WEEKLY = {
  repeat: "weekly",
  startDate: "2026-03-02",
  time: "09:00",
  timezone: "America/New_York",
  weekday: 1,
  end: "count",
  count: 3,
};

async function main() {
  // 1. Weekly series across the spring-forward transition: same wall clock,
  //    different UTC offset, and no missing or duplicated Monday.
  {
    const { R } = makeWorld();
    const slots = R.generate(WEEKLY, 3, { horizonDays: 60 });
    check(slots.length === 3, "weekly preview returns three occurrences");
    check(slots[0].originalStartUtc === "2026-03-02T14:00:00.000Z",
      "first Monday is 09:00 EST", slots[0].originalStartUtc);
    check(slots[1].originalStartUtc === "2026-03-09T13:00:00.000Z",
      "the Monday after spring-forward is 09:00 EDT", slots[1].originalStartUtc);
    check(slots[2].originalStartUtc === "2026-03-16T13:00:00.000Z",
      "the following Monday keeps 09:00 EDT", slots[2].originalStartUtc);
    check(slots.every((slot) => slot.localTime === "09:00"),
      "every occurrence keeps the 09:00 wall time");
  }

  // 2. Fall-back also keeps the wall clock.
  {
    const { R } = makeWorld();
    const slots = R.generate({
      repeat: "weekly", startDate: "2026-10-26", time: "09:00",
      timezone: "America/New_York", weekday: 1, end: "count", count: 2,
    }, 2, { horizonDays: 30 });
    check(slots[0].originalStartUtc === "2026-10-26T13:00:00.000Z", "pre-transition Monday is EDT");
    check(slots[1].originalStartUtc === "2026-11-02T14:00:00.000Z", "post-transition Monday is EST");
  }

  // 3. Monthly day 31 skips months without that day.
  {
    const { R } = makeWorld();
    const slots = R.generate({
      repeat: "monthly", startDate: "2026-01-31", time: "09:00",
      timezone: "UTC", monthday: 31, end: "count", count: 4,
    }, 4, { horizonDays: 400 });
    check(slots.map((slot) => slot.localDate).join(",") ===
      "2026-01-31,2026-03-31,2026-05-31,2026-07-31",
      "February, April and June are skipped for day 31",
      slots.map((slot) => slot.localDate).join(","));
  }

  // 4. An end date is inclusive and the ending rule is readable before saving.
  {
    const { R } = makeWorld();
    const schedule = {
      repeat: "weekly", startDate: "2026-12-07", time: "09:00",
      timezone: "UTC", weekday: 1, end: "until", endDate: "2026-12-21",
    };
    const slots = R.generate(schedule, 10, { horizonDays: 90 });
    check(slots.length === 3, "the inclusive end date stops the weekly series");
    check(R.describeSchedule(schedule).includes("2026-12-21"), "the rule names the end date");
    check(R.describeSchedule(WEEKLY).includes("3"), "the rule names the occurrence count");
  }

  // 5. Exceptions: skip a holiday, move one occurrence, keep the original key.
  {
    const { R } = makeWorld();
    const schedule = {
      repeat: "daily", startDate: "2026-12-14", time: "09:00",
      timezone: "UTC", end: "count", count: 6,
    };
    const all = R.generate(schedule, 6, { horizonDays: 30 });
    const exceptions = {
      [all[1].originalStartUtc]: { skipped: true },
      [all[2].originalStartUtc]: { movedToUtc: "2026-12-16T16:00:00.000Z" },
    };
    const preview = R.preview(schedule, exceptions, 3, Date.UTC(2026, 11, 1), 30);
    check(preview[0].localDate === "2026-12-14", "the first occurrence survives");
    check(preview[1].localDate === "2026-12-16" && preview[1].moved,
      "the moved occurrence keeps its identity but changes its slot");
    check(preview[1].originalStartUtc === all[2].originalStartUtc,
      "the key remains the original slot after a move");
    check(preview[2].localDate === "2026-12-17", "the skipped day does not fill the preview");
    check(R.occurrenceKey("series-1", all[2].originalStartUtc) ===
      "series-1/" + all[2].originalStartUtc, "the occurrence key is series id plus original slot");
  }

  // 6. Manual materialization stops at the planning horizon and never sends a
  //    scheduler payload (a manual series must not start an automated run).
  {
    const { R, calls } = makeWorld();
    const series = {
      id: "series-horizon", revision: 1,
      schedule: { repeat: "weekly", startDate: "2026-12-14", time: "09:00", timezone: "UTC", weekday: 1, end: "never" },
      exceptions: {}, occurrences: {},
    };
    const slots = R.planMaterialization(series, {
      fromUtc: Date.UTC(2026, 11, 14), horizonDays: 28, max: 20,
    });
    check(slots.length >= 4 && slots.length <= 5, "materialization is bounded by the horizon",
      String(slots.length));
    const payload = R.buildTaskPayload("Close the week", "user-1", series, slots[0]);
    check(payload.series_id === "series-horizon" && payload.occurrence_start === slots[0].originalStartUtc,
      "the payload carries the series and original slot");
    check(!("schedule" in payload) && !("enabled" in payload),
      "a manual occurrence has no automated schedule");
    check(calls.length === 0, "building a payload does not make a request");
  }

  // 7. A network retry keys by the original slot: the failed attempt is not
  //    recorded, the retry creates one task, and a third submit duplicates none.
  {
    const { R, calls, queue } = makeWorld();
    queue.push({ reject: "network down" });
    const schedule = {
      repeat: "daily", startDate: "2026-12-14", time: "09:00",
      timezone: "UTC", end: "count", count: 1,
    };
    let failed = null;
    try {
      await R.submitCreate({
        title: "Close", schedule, fromUtc: Date.UTC(2026, 11, 14), horizonDays: 1, seriesId: "series-retry",
      });
    } catch (error) {
      failed = error;
    }
    check(failed !== null && failed.created === 0, "the failed attempt reports no created occurrence");
    const retry = await R.submitCreate({
      title: "Close", schedule, fromUtc: Date.UTC(2026, 11, 14), horizonDays: 1, seriesId: "series-retry",
    });
    check(retry.created === 1, "the retry materializes the occurrence");
    const third = await R.submitCreate({
      title: "Close", schedule, fromUtc: Date.UTC(2026, 11, 14), horizonDays: 1, seriesId: "series-retry",
    });
    check(third.created === 0, "a third submit creates no duplicate");
    check(calls.length === 2, "exactly one successful POST for the occurrence", String(calls.length));
    check(calls[1].request.headers["Idempotency-Key"].includes("2026-12-14"),
      "the retry request carries the original-slot idempotency key");
  }

  // 8. Two simultaneous submits share one in-flight occurrence.
  {
    const { R, calls } = makeWorld();
    const schedule = {
      repeat: "daily", startDate: "2026-12-14", time: "09:00",
      timezone: "UTC", end: "count", count: 1,
    };
    const options = {
      title: "Close", schedule, fromUtc: Date.UTC(2026, 11, 14), horizonDays: 1, seriesId: "series-race",
    };
    const results = await Promise.all([R.submitCreate(options), R.submitCreate(options)]);
    check(calls.length === 1, "simultaneous submits create one occurrence", String(calls.length));
    check(results.reduce((sum, result) => sum + result.created, 0) === 1,
      "only one simultaneous caller reports the creation");
  }

  // 9. A stale series revision is refused; completed occurrences are never
  //    included in a "this and following" edit.
  {
    const { R } = makeWorld();
    const series = {
      id: "series-edit", revision: 1,
      schedule: { repeat: "daily", startDate: "2026-12-14", time: "09:00", timezone: "UTC" },
      exceptions: {},
      occurrences: {
        "0": { taskId: "a", originalStartUtc: "2026-12-14T09:00:00.000Z", status: "materialized" },
        "1": { taskId: "b", originalStartUtc: "2026-12-15T09:00:00.000Z", status: "completed" },
        "2": { taskId: "c", originalStartUtc: "2026-12-16T09:00:00.000Z", status: "materialized" },
      },
    };
    R.saveSeries(series);
    const plan = R.planEdit(series, "0", "following", { title: "New title" });
    check(plan.updates.map((entry) => entry.key).join(",") === "0,2",
      "the completed occurrence is filtered out of the edit", plan.updates.map((entry) => entry.key).join(","));
    check(plan.completed.join(",") === "1", "the completed occurrence is reported as preserved");
    R.commitSeriesEdit("series-edit", 1, () => {});
    check(R.getSeries("series-edit").revision === 2, "the first edit advances the revision");
    let conflict = null;
    try {
      R.commitSeriesEdit("series-edit", 1, () => {});
    } catch (error) {
      conflict = error;
    }
    check(conflict !== null && /changed/.test(conflict.message), "a simultaneous edit is rejected as stale");
    check(R.getSeries("series-edit").revision === 2, "the stale edit did not advance the revision");
  }

  // 9b. Two editor windows start at the same revision: the claim happens
  //     before the first PATCH, so the second window is refused without a write.
  {
    const { R, calls } = makeWorld();
    R.saveSeries({
      id: "series-race-edit", revision: 1,
      schedule: { repeat: "daily", startDate: "2026-12-14", time: "09:00", timezone: "UTC" },
      exceptions: {},
      occurrences: {
        "0": { taskId: "a", originalStartUtc: "2026-12-14T09:00:00.000Z", status: "materialized" },
      },
    });
    const settled = await Promise.allSettled([
      R.applyEdit("series-race-edit", 1, "0", "this", { title: "First" }, {}),
      R.applyEdit("series-race-edit", 1, "0", "this", { title: "Second" }, {}),
    ]);
    check(settled.filter((result) => result.status === "fulfilled").length === 1,
      "one simultaneous edit wins");
    check(settled.some((result) => result.status === "rejected" && /changed/.test(result.reason.message)),
      "the other simultaneous edit is refused as stale");
    check(calls.length === 1, "the refused edit sends no PATCH", String(calls.length));
  }

  // 10. All supported catalogs carry every new key; the dialog is mounted from
  //     the boot module so tasks.html stays inside the 450-line limit.
  {
    LOCALES.forEach((locale) => {
      const source = fs.readFileSync(path.join(ROOT, "botlib/locales", locale, "ui-productivity.ftl"), "utf8");
      KEYS.forEach((key) => {
        check(new RegExp("^" + key + "\\s*=", "m").test(source), "catalog " + locale + " carries " + key);
      });
    });
    const html = fs.readFileSync(path.join(SUITE, "tasks/tasks.html"), "utf8");
    const htmlLines = (html.match(/\n/g) || []).length;
    check(htmlLines <= 450, "tasks.html stays at or below 450 lines", String(htmlLines));
    check(html.includes("task-create-repeat-mount") && html.includes("task-edit-series-mount"),
      "tasks.html carries both recurrence mount points");
    check(html.includes("tasks-recurrence-boot.js"), "tasks.html loads the recurrence boot module");
    const boot = fs.readFileSync(path.join(SUITE, "tasks/tasks-recurrence-boot.js"), "utf8");
    ["task-create-repeat-timezone", "task-create-occurrences", "task-edit-series-scope"]
      .forEach((id) => check(boot.includes(id), "the boot markup carries " + id));
  }

  console.log("issue_4087_tasks_recurrence_offline: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
