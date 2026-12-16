"use strict";
/*
 * #4001 — offline regression: reopen a multi-page scan by job ID.
 *
 * Loads the Vision scan job model and controller in a vm sandbox with a fake
 * transport, storage and timer. Verifies:
 *   - one accepted submission across duplicate clicks, reopen and Refresh;
 *   - a reopened job is read with GET only, never re-submitted;
 *   - an intent without a job id adopts the recent list instead of POSTing;
 *   - a missing job and a failed read offer Retry status and never resubmit;
 *   - the first job answering last cannot replace the selected job;
 *   - polling stops while the page is hidden and at a terminal status;
 *   - page numbers, failed pages and returned outputs are reported honestly.
 *
 * Run: node botui/ui/suite/tests/issue_4001_scan_job_reopen_offline.js
 */
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var ROOT = path.resolve(__dirname, "..");
var MODEL = path.join(ROOT, "vision/modules/23_scan_job_model.js");
var CONTROLLER = path.join(ROOT, "vision/modules/24_scan_job_controller.js");
var UI = path.join(ROOT, "vision/modules/25_scan_jobs_ui.js");

var JOB_A = "11111111-1111-4111-8111-111111111111";
var JOB_B = "22222222-2222-4222-8222-222222222222";
var failures = [];

function check(condition, message) {
  console.log((condition ? "PASS" : "FAIL") + ": " + message);
  if (!condition) failures.push(message);
}

function load() {
  var sandbox = {
    console: console,
    Promise: Promise,
    JSON: JSON,
    Object: Object,
    Array: Array,
    Number: Number,
    String: String,
    Math: Math,
    Error: Error,
    Date: Date,
    encodeURIComponent: encodeURIComponent,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout
  };
  sandbox.window = sandbox;
  sandbox.gbT = function (key, fallback) { return fallback || key; };
  vm.runInNewContext(fs.readFileSync(MODEL, "utf8"), sandbox, { filename: "23_scan_job_model.js" });
  vm.runInNewContext(fs.readFileSync(CONTROLLER, "utf8"), sandbox, { filename: "24_scan_job_controller.js" });
  vm.runInNewContext(fs.readFileSync(UI, "utf8"), sandbox, { filename: "25_scan_jobs_ui.js" });
  return sandbox;
}

function makeStorage(record) {
  var values = {};
  if (record) values.gbVisionScanJob = JSON.stringify(record);
  return {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(values, key) ? values[key] : null;
    },
    setItem: function (key, value) { values[key] = String(value); },
    removeItem: function (key) { delete values[key]; },
    raw: function (key) { return values[key] ? JSON.parse(values[key]) : null; }
  };
}

function makeTimer() {
  var handles = [];
  return {
    set: function (fn, delay) {
      handles.push({ id: handles.length + 1, fn: fn, delay: delay });
      return handles.length;
    },
    clear: function (id) {
      handles = handles.filter(function (handle) { return handle.id !== id; });
    },
    pending: function () { return handles.slice(); }
  };
}

function reply(status, data) {
  return Promise.resolve({ ok: status >= 200 && status < 300, status: status, data: data || {} });
}

function deferred() {
  var resolve;
  var promise = new Promise(function (done) { resolve = done; });
  return { promise: promise, resolve: resolve };
}

function job(id, overrides) {
  var base = {
    id: id,
    branch_id: "00000000-0000-0000-0000-000000000000",
    document_id: "scan-" + id,
    file_name: "scan.pdf",
    status: "running",
    page_count: 3,
    pages: [{ page: 1, status: "completed", blocks: 4, error: null }],
    error: null,
    created_at: "2026-12-15T12:00:00Z",
    updated_at: "2026-12-15T12:00:01Z"
  };
  Object.keys(overrides || {}).forEach(function (key) { base[key] = overrides[key]; });
  return base;
}

function model() {
  var sandbox = load();
  return sandbox.GBVisionScanJobModel;
}

async function testPartialJobIsNotComplete() {
  var m = model();
  var parsed = m.normalizeJob(job(JOB_A, {
    status: "completed",
    page_count: 3,
    pages: [
      { page: 3, status: "completed", blocks: 2, error: null },
      { page: 1, status: "completed", blocks: 4, error: null },
      { page: 2, status: "failed", blocks: 0, error: "page 2 is encrypted" }
    ],
    outputs: { searchable_text: "text", markdown: "md", json: { pages: [] } }
  }));
  check(parsed.pages.map(function (page) { return page.page; }).join(",") === "1,2,3",
    "pages are reported in page order");
  check(parsed.failedPages === 1 && parsed.failedPageNumbers[0] === 2,
    "the failed middle page is counted and named");
  check(parsed.complete === false && parsed.partial === true,
    "a job with a failed page is never marked complete");
  check(m.summaryStatus(parsed) === "completed_with_failures",
    "summary status says completed with failures");
  check(parsed.availableOutputs.join(",") === "text,markdown,json",
    "text, Markdown and JSON are offered when returned");
  check(m.normalizeJob({ status: "completed", outputs: { markdown: "" } }).availableOutputs.length === 0,
    "empty outputs are not advertised");
  check(m.progress(parsed).total === 3 && m.progress(parsed).reported === 3,
    "progress counts the reported pages");
  var summary = m.normalizeJob({
    id: JOB_B, file_name: "scan.pdf", status: "completed", page_count: 4, failed_pages: 1
  });
  check(summary.failedPages === 1 && m.summaryStatus(summary) === "completed_with_failures",
    "a history summary keeps the failed-page count");
}

async function testOneSubmissionAcrossDuplicateClicks() {
  var sandbox = load();
  var storage = makeStorage(null);
  var timer = makeTimer();
  var posts = 0;
  var gets = 0;
  var request = function (method, url) {
    if (method === "POST") {
      posts += 1;
      return reply(202, { job_id: JOB_A, status: "queued" });
    }
    gets += 1;
    return reply(200, job(JOB_A, { status: "queued", page_count: 0, pages: [] }));
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: timer, request: request, now: function () { return 1000; },
    random: function () { return 0.5; }
  });
  var prepared = { file_name: "scan.pdf", mime_type: "application/pdf", data_base64: "AAAA" };
  var first = controller.submit(prepared);
  var second = controller.submit(prepared);
  await Promise.all([first, second]);
  check(posts === 1, "two quick clicks send exactly one POST");
  check(storage.raw("gbVisionScanJob").job_id === JOB_A,
    "the accepted job id is persisted for a reopen");
  var state = controller.state();
  check(state.activeJobId === JOB_A, "the accepted job becomes the active job");
  check(state.job && state.job.status === "queued", "the first status read is queued");
  var getsBefore = gets;
  await controller.resume();
  check(posts === 1 && gets > getsBefore,
    "reopening and Refresh after acceptance read with GET only");
}

async function testReopenUsesGetOnly() {
  var sandbox = load();
  var storage = makeStorage({
    document_id: "scan-reopen",
    job_id: JOB_A,
    file_name: "scan.pdf",
    submitted_at: 1000
  });
  var posts = 0;
  var gets = 0;
  var request = function (method) {
    if (method === "POST") { posts += 1; return reply(202, { job_id: JOB_B }); }
    gets += 1;
    return reply(200, job(JOB_A, { status: "completed", pages: [
      { page: 1, status: "completed", blocks: 1, error: null }
    ] }));
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(), request: request, now: function () { return 2000; }
  });
  await controller.resume();
  check(posts === 0 && gets === 1, "reopening a stored job reads it with GET only");
  check(controller.state().job && controller.state().job.id === JOB_A,
    "the reopened job is the selected job");
  await controller.refresh();
  check(posts === 0 && gets === 2, "Refresh rereads the same job without resubmitting");
  await controller.resume();
  check(posts === 0, "reopening the app again never resubmits");
}

async function testIntentAdoptsRecentJob() {
  var sandbox = load();
  var storage = makeStorage({
    document_id: "scan-abc",
    file_name: "scan.pdf",
    submitted_at: 1000
  });
  var posts = 0;
  var lists = 0;
  var request = function (method, url) {
    if (method === "POST") { posts += 1; return reply(202, { job_id: JOB_A }); }
    if (url === "/api/vision/layout/jobs") {
      lists += 1;
      return reply(200, { items: [job(JOB_B, {
        document_id: "scan-abc", status: "running", page_count: 3
      })] });
    }
    return reply(200, job(JOB_B, { document_id: "scan-abc", status: "running" }));
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(), request: request, now: function () { return 2000; }
  });
  await controller.resume();
  check(posts === 0, "an unconfirmed intent never POSTs on reopen");
  check(lists >= 1, "the intent is matched against the recent job list");
  check(controller.state().activeJobId === JOB_B,
    "the matching job is adopted by document id");
  var postsBefore = posts;
  await controller.resume();
  check(posts === postsBefore, "resuming again still never POSTs");
}

async function testChoosingAFileIsOneNewSubmission() {
  var sandbox = load();
  var storage = makeStorage({ job_id: JOB_A, document_id: "scan-a", submitted_at: 1 });
  var posts = 0;
  var request = function (method) {
    if (method === "POST") {
      posts += 1;
      return reply(202, { job_id: JOB_B, status: "queued" });
    }
    return reply(200, job(JOB_B, { status: "queued", page_count: 0, pages: [] }));
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(), request: request, now: function () { return 2000; }
  });
  await controller.submit({ file_name: "scan.pdf", data_base64: "AAAA" });
  check(posts === 1, "choosing a file is the one deliberate submission path");
  check(storage.raw("gbVisionScanJob").job_id === JOB_B,
    "the deliberate scan replaces the stored job id");
}

async function testMissingJobOffersRetryOnly() {
  var sandbox = load();
  var storage = makeStorage({ job_id: JOB_A, document_id: "scan-a", submitted_at: 1 });
  var posts = 0;
  var gets = 0;
  var request = function (method) {
    if (method === "POST") { posts += 1; return reply(202, { job_id: JOB_B }); }
    gets += 1;
    return reply(404, { error: "not found" });
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(), request: request, now: function () { return 2000; }
  });
  await controller.resume();
  check(controller.state().status === "expired", "a missing job becomes expired");
  check(controller.state().job === null, "no page data is invented for a missing job");
  await controller.retryStatus();
  check(gets === 2, "Retry status rereads the job");
  check(posts === 0, "a missing job never triggers an automatic resubmit");
  check(storage.raw("gbVisionScanJob").job_id === JOB_A,
    "the expired job id is kept for an explicit retry");
}

async function testFailedReadStopsPolling() {
  var sandbox = load();
  var storage = makeStorage({ job_id: JOB_A, document_id: "scan-a", submitted_at: 1 });
  var posts = 0;
  var gets = 0;
  var request = function (method) {
    if (method === "POST") { posts += 1; return reply(202, { job_id: JOB_B }); }
    gets += 1;
    return reply(503, { error: "unavailable" });
  };
  var timer = makeTimer();
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: timer, request: request, now: function () { return 2000; }
  });
  await controller.resume();
  check(controller.state().status === "read_failed", "a failed read is its own state");
  check(timer.pending().length === 0, "a failed read stops automatic polling");
  await controller.retryStatus();
  check(gets === 2 && posts === 0, "Retry status is the only follow-up and never POSTs");
}

async function testStaleAnswerLosesToSelectedJob() {
  var sandbox = load();
  var storage = makeStorage(null);
  var slow = deferred();
  var fast = deferred();
  var request = function (method, url) {
    if (url.indexOf(JOB_A) !== -1) return slow.promise;
    return fast.promise;
  };
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(), request: request, now: function () { return 2000; }
  });
  var readA = controller.reattach(JOB_A);
  var readB = controller.reattach(JOB_B);
  fast.resolve(reply(200, job(JOB_B, { file_name: "same-name.pdf", page_count: 5 })));
  await readB;
  slow.resolve(reply(200, job(JOB_A, { file_name: "same-name.pdf", page_count: 1 })));
  await readA;
  var state = controller.state();
  check(state.activeJobId === JOB_B, "the selected job survives a late answer for job A");
  check(state.job && state.job.id === JOB_B && state.job.pageCount === 5,
    "the first response arriving last does not replace the selected job");
}

async function testHiddenPageAndTerminalStopPolling() {
  var sandbox = load();
  var storage = makeStorage({ job_id: JOB_A, document_id: "scan-a", submitted_at: 1 });
  var doc = { hidden: true };
  var gets = 0;
  var request = function () {
    gets += 1;
    return reply(200, job(JOB_A, { status: "running", page_count: 3 }));
  };
  var timer = makeTimer();
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: timer, request: request, document: doc, now: function () { return 2000; }
  });
  await controller.resume();
  check(gets === 1 && timer.pending().length === 0,
    "a hidden page reads once and schedules no poll");
  doc.hidden = false;
  controller.onVisible();
  await Promise.resolve();
  check(gets === 2, "returning to the page resumes by GET");

  var completed = sandbox.GBVisionScanJob.createController({
    storage: makeStorage({ job_id: JOB_B, document_id: "scan-b", submitted_at: 1 }),
    timer: makeTimer(),
    request: function () { return reply(200, job(JOB_B, { status: "completed" })); },
    document: { hidden: false },
    now: function () { return 2000; }
  });
  await completed.resume();
  check(completed.state().status === "completed", "a completed job is terminal");
  var terminalJob = job(JOB_B, { status: "completed", outputs: { searchable_text: "done" } });
  check(sandbox.GBVisionScanJobModel.normalizeJob(terminalJob).complete === true,
    "a completed job without failed pages is complete");
}

async function testNewScanClearsIntent() {
  var sandbox = load();
  var storage = makeStorage({ job_id: JOB_A, document_id: "scan-a", submitted_at: 1 });
  var controller = sandbox.GBVisionScanJob.createController({
    storage: storage, timer: makeTimer(),
    request: function () { return reply(200, job(JOB_A)); }, now: function () { return 2000; }
  });
  await controller.resume();
  controller.newScan();
  check(storage.raw("gbVisionScanJob") === null, "New scan clears the stored intent");
  check(controller.state().activeJobId === "" && controller.state().status === "idle",
    "New scan returns to the deliberate upload state");
}

async function testRenderedCopy() {
  var sandbox = load();
  var ui = sandbox.GBVisionScanJobs;
  var m = sandbox.GBVisionScanJobModel;
  check(Boolean(ui && ui.renderJob && ui.renderEntries), "the UI module exports renderers");
  var partial = m.normalizeJob(job(JOB_A, {
    status: "completed",
    file_name: "scan.pdf",
    page_count: 3,
    pages: [
      { page: 1, status: "completed", blocks: 4, error: null },
      { page: 2, status: "failed", blocks: 0, error: "page 2 is encrypted" },
      { page: 3, status: "ocr_completed", blocks: 2, error: null }
    ],
    outputs: { searchable_text: "text", markdown: "md" }
  }));
  var html = ui.renderJob({ job: partial, status: "completed", activeJobId: partial.id });
  check(html.indexOf("Failed pages: 2") !== -1, "the failed page number is visible");
  check(html.indexOf("Page 2") !== -1, "every reported page has its number");
  check(html.indexOf("Completed with failed pages") !== -1,
    "the status pill never claims a plain completion");
  check(html.indexOf("this document is not complete") !== -1,
    "a partial document carries an explicit warning");
  check(html.indexOf('data-output="markdown"') !== -1 &&
    html.indexOf('data-output="json"') === -1,
    "only outputs the server returned get a tab");
  var expired = ui.renderJob({ job: null, status: "expired", activeJobId: JOB_A });
  check(expired.indexOf("no longer available") !== -1,
    "a missing job says it is unavailable");
  check(expired.indexOf("Nothing was reprocessed automatically") !== -1,
    "a missing job explains recovery without reprocessing");
  var empty = m.normalizeJob(job(JOB_B, { status: "running", page_count: 0, pages: [] }));
  var running = ui.renderJob({ job: empty, status: "running", activeJobId: JOB_B });
  check(running.indexOf("data-output") === -1, "a running job offers no outputs");
}

(async function main() {
  await testPartialJobIsNotComplete();
  await testOneSubmissionAcrossDuplicateClicks();
  await testReopenUsesGetOnly();
  await testIntentAdoptsRecentJob();
  await testMissingJobOffersRetryOnly();
  await testFailedReadStopsPolling();
  await testStaleAnswerLosesToSelectedJob();
  await testHiddenPageAndTerminalStopPolling();
  await testNewScanClearsIntent();
  await testChoosingAFileIsOneNewSubmission();
  await testRenderedCopy();
  if (failures.length) {
    console.error("\n" + failures.length + " failure(s)");
    process.exit(1);
  }
  console.log("\nAll #4001 scan-job checks passed.");
})().catch(function (error) {
  console.error("UNCAUGHT", error && error.stack ? error.stack : error);
  process.exit(1);
});
