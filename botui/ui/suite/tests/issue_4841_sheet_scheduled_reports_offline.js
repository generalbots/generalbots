#!/usr/bin/env node
"use strict";
/*
 * #4841 — offline regression for scheduled workbook PDF reports.
 * Covers duplicate policy protection, recipient deduplication, permission
 * checks, deterministic occurrence/idempotency keys and the server PDF run
 * request built from a stored policy.
 * Run: node botui/ui/suite/tests/issue_4841_sheet_scheduled_reports_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const source = read("botui/ui/suite/sheet/js/modules-sheet-advanced/57_reporting_schedule.js");
assert.ok(!/\bfetch\s*\(/.test(source), "scheduled module uses the shared cookie transport");
assert.ok(!/XMLHttpRequest|new\s+WebSocket/.test(source), "no legacy transports");

const state = { schedules: [], pageSetup: { orientation: "portrait", paper: "A4", scaleMode: "fit", fitToWidth: 1, percent: 100, repeatedRows: "", gridlines: false } };
const calls = [];
const downloads = [];
let rejectPrintReport = false;
let browserPrints = 0;
const sandbox = {
  console, Date, Math, JSON, String, Object, Array, RegExp, Number, Promise, Boolean, isNaN,
  setTimeout(fn) { fn(); return 1; },
  URL: { createObjectURL() { return "blob:test"; }, revokeObjectURL() {} },
  document: {
    createElement() { return { style: {}, click() { downloads.push(this.download); } }; },
    body: { appendChild() {}, removeChild() {} },
  },
  window: {
    print() { browserPrints += 1; },
    SheetReportingCore: {
      t: (key, fallback, params) => {
        if (!params) return fallback;
        return Object.keys(params).reduce((text, name) => text.replace("{" + name + "}", String(params[name])), fallback);
      },
      parseRange: (range) => range === "A1:B2" || range === "a1:b2",
      sheetId: () => "sheet-1",
      state: () => state,
      mutate: (fn) => fn(state),
      pageSetup: null,
      element(tag, className, text) {
        return {
          tag, className, textContent: text, children: [], attributes: {}, value: "", disabled: false,
          setAttribute(k, v) { this.attributes[k] = v; },
          addEventListener() {},
          appendChild(node) { this.children.push(node); },
        };
      },
    },
  },
};
// #4841 UAT found the live page only defines GBSession.fetchCookie; the
// scheduled Export PDF button must use that transport (not GBSecurity alone).
sandbox.window.GBSession = {
  fetchCookie(endpoint, init) {
    calls.push({ endpoint, init });
    return Promise.resolve({
      ok: !rejectPrintReport,
      status: rejectPrintReport ? 503 : 200,
      blob: () => Promise.resolve({ size: 12 }),
    });
  },
};
vm.createContext(sandbox);
vm.runInContext(source, sandbox, { filename: "57_reporting_schedule.js" });
const S = sandbox.window.SheetReportingSchedule;
assert.ok(S && typeof S.addPolicy === "function");

const fields = {
  name: "Orders", sourceRange: "a1:b2", format: "PDF", frequency: "weekly",
  dayOfWeek: "1", dayOfMonth: "1", enabled: true, ownerId: "u-owner",
  acl: { "u-editor": "editor", "u-viewer": "viewer" },
  recipientList: " Team@Example.com , team@example.com, manager@example.com ",
};
const added = S.addPolicy(fields);
assert.ok(added.ok);
assert.strictEqual(added.policy.sourceRange, "A1:B2");
assert.strictEqual(added.policy.recipientList, "Team@Example.com, manager@example.com");
const firstId = added.policy.id;

const duplicate = S.addPolicy(Object.assign({}, fields, {
  name: " orders ", sourceRange: "a1:b2", recipientList: "manager@example.com",
}));
assert.ok(duplicate.ok);
assert.strictEqual(state.schedules.length, 1, "same report name updates instead of duplicating");
assert.strictEqual(duplicate.policy.id, firstId, "duplicate save preserves the policy identity");
assert.strictEqual(duplicate.policy.recipientList, "manager@example.com");
assert.strictEqual(S.validatePolicy(Object.assign({}, fields, { name: "" })).errors[0].key, "sheet-rpt-policy-name-missing");

const when = new Date("2026-12-27T09:00:10Z");
const key = S.occurrenceKey(duplicate.policy, when, "t1");
assert.strictEqual(key, S.occurrenceKey(duplicate.policy, new Date("2026-12-27T09:00:59Z"), "t1"));
assert.notStrictEqual(key, S.occurrenceKey(duplicate.policy, new Date("2026-12-27T09:01:00Z"), "t1"));
assert.match(key, /^sheet-report:t1:policy-[a-z0-9]+-[a-z0-9]+:\d+$/);

assert.strictEqual(S.canRun(duplicate.policy, { id: "u-owner", name: "Owner" }), true);
assert.strictEqual(S.canRun(duplicate.policy, { id: "u-editor", name: "Editor" }), true);
assert.strictEqual(S.canRun(duplicate.policy, { id: "u-viewer", name: "Viewer" }), false);
assert.strictEqual(S.canRun(duplicate.policy, { id: "u-stranger", name: "Stranger" }), false);
assert.strictEqual(S.canRun(duplicate.policy, { id: "", name: "" }), false);
assert.strictEqual(S.jobPayload(duplicate.policy, when, { id: "u-viewer" }, "t1"), null);

const job = S.jobPayload(duplicate.policy, when, { id: "u-owner", name: "Owner" }, "t1");
assert.ok(job);
assert.strictEqual(job.kind, "sheet_report");
assert.strictEqual(job.policy_id, firstId);
assert.strictEqual(job.sheet_id, "sheet-1");
assert.strictEqual(job.format, "pdf");
assert.strictEqual(job.occurrence_key, job.idempotency_key);
assert.strictEqual(job.scheduled_for_ms, when.getTime());
assert.deepStrictEqual(JSON.parse(JSON.stringify(job.recipients)), ["manager@example.com"]);
assert.strictEqual(S.jobPayload(Object.assign({}, duplicate.policy, { enabled: false }), when, { id: "u-owner" }, "t1"), null);

const printBody = S.reportPayload(duplicate.policy);
assert.strictEqual(printBody.id, "sheet-1");
assert.strictEqual(printBody.range, "A1:B2");
assert.strictEqual(printBody.title, "orders");

const statuses = [];
const ctx = { setStatus(message, error) { statuses.push([message, error]); } };
Promise.resolve(S.runPolicy(duplicate.policy, ctx)).then((ran) => {
  assert.strictEqual(ran, true);
  assert.strictEqual(calls.length, 1);
  assert.strictEqual(calls[0].endpoint, "/api/sheet/print-report");
  assert.strictEqual(calls[0].init.method, "POST");
  assert.strictEqual(JSON.parse(calls[0].init.body).range, "A1:B2");
  assert.deepStrictEqual(downloads, ["orders.pdf"]);
  assert.strictEqual(statuses[0][1], false);
  assert.strictEqual(statuses[1][1], false);
  rejectPrintReport = true;
  return S.runPolicy(duplicate.policy, ctx).then((failed) => {
    assert.strictEqual(failed, false);
    assert.strictEqual(browserPrints, 0, "a failed scoped PDF export must not print the full workbook page");
    assert.strictEqual(downloads.length, 1, "a failed PDF export must not create a fallback download");
    assert.strictEqual(statuses[3][1], true);
    assert.ok(statuses[3][0].includes("Check the server and retry."));
    console.log("issue 4841 sheet scheduled reports offline: PASS");
  });
}).catch((error) => {
  console.error(error);
  process.exit(1);
});
