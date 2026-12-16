#!/usr/bin/env node
"use strict";

/*
 * #4095 — completing Resume for job A swapped job B's open details. Loads the
 * shipped integrations jobs modules (state, detail, actions) with synthetic
 * jobs and holds the control/audit replies past a selection change.
 *
 * No browser, server, database or network.
 * Run: node botui/ui/suite/tests/issue_4095_integrations_job_selection_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const MODULES = [
  "../integrations/modules/11_jobs_state.js",
  "../integrations/modules/11c_jobs_detail.js",
  "../integrations/modules/11d_jobs_actions.js",
];

let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function boot() {
  const state = {
    status: "ready",
    notice: "",
    noticeError: false,
    actionBusy: false,
    items: [],
    selectedId: "",
    detail: null,
    detailStatus: "idle",
    detailError: "",
    deadLetterOnly: false,
  };
  const calls = { loadList: 0, loadDetail: [], renderDetail: 0, renderNotice: 0, audit: [] };
  const pending = [];
  const app = { jobs: state };
  const namespace = {
    getState() { return app; },
    filesFetch(url, options) {
      return new Promise((resolve) => {
        pending.push({ url: String(url), options, resolve: (body) => resolve(body) });
      });
    },
    filesT(key, fallback) { return fallback == null ? key : fallback; },
    titleCase(value, fallback) {
      var text = value == null || value === "" ? (fallback == null ? "" : fallback) : String(value);
      return text ? text.charAt(0).toUpperCase() + text.slice(1) : text;
    },
    filesErrorMessage(error) { return String(error && error.message || error); },
    text(value, fallback) { return value == null || value === "" ? (fallback == null ? "" : fallback) : String(value); },
    jobsRenderList() {},
    jobsRenderDetail() { calls.renderDetail += 1; },
    jobsRenderNotice() { calls.renderNotice += 1; },
    jobsDetailRegion() { return null; },
    jobsLoadList() { calls.loadList += 1; return Promise.resolve(); },
  };
  const window = { GBIntegrationsCatalog: namespace, gbT(key, fallback) { return fallback == null ? key : fallback; } };
  const sandbox = { window, console, setTimeout, clearTimeout, Promise, String, Object, Array, JSON, encodeURIComponent };
  vm.createContext(sandbox);
  for (const relative of MODULES) {
    const file = path.resolve(__dirname, relative);
    vm.runInContext(fs.readFileSync(file, "utf8"), sandbox, { filename: file });
  }
  // Keep the renderer and detail-region lookup inert; track detail loads.
  namespace.jobsRenderDetail = function () { calls.renderDetail += 1; };
  namespace.jobsRenderNotice = function () { calls.renderNotice += 1; };
  namespace.jobsRenderList = function () {};
  namespace.jobsDetailRegion = function () { return null; };
  namespace.jobsLoadDetail = function (root, id) {
    calls.loadDetail.push(String(id));
    return Promise.resolve();
  };
  return { namespace, state, calls, pending };
}

function job(id, status) {
  return { id, provider: "gdrive", direction: "import", status: status || "running", progress: 40 };
}

(async () => {
  let run = boot();
  run.state.items = [job("job-a"), job("job-b", "paused")];
  run.state.selectedId = "job-a";
  run.state.selectionGeneration = 1;
  run.state.detail = job("job-a");

  // Resume job A, hold the reply, then the user opens job B.
  const resume = run.namespace.jobsControl({}, "resume");
  await new Promise((resolve) => setTimeout(resolve, 10));
  check(run.pending.length === 1, "the resume request is in flight");
  check(run.pending[0].url.includes("/transfers/job-a/resume"), "it targets job A");

  run.namespace.jobsOpenDetail({}, "job-b");
  run.state.detail = job("job-b", "paused");

  run.pending[0].resolve(job("job-a", "resumed"));
  await resume;
  await new Promise((resolve) => setTimeout(resolve, 10));

  check(run.state.detail && run.state.detail.id === "job-b",
    "job B stays open after job A's resume completes (got " + (run.state.detail && run.state.detail.id) + ")");
  check(run.calls.loadDetail.indexOf("job-a") === -1,
    "job A's detail is not reloaded over job B");
  const listA = run.state.items.find((item) => item.id === "job-a");
  check(listA.status === "resumed", "job A's list row still records its new status");

  // A late audit reply for job A must not replace job B's audit trail.
  run = boot();
  run.state.items = [job("job-a"), job("job-b", "paused")];
  run.state.selectedId = "job-a";
  run.state.selectionGeneration = 1;
  run.state.detail = job("job-a");

  const audit = run.namespace.jobsLoadAudit({});
  await new Promise((resolve) => setTimeout(resolve, 10));
  check(run.pending.length === 1, "the audit request is in flight");
  check(run.pending[0].url.includes("/transfers/job-a/audit"), "it targets job A");

  run.namespace.jobsOpenDetail({}, "job-b");
  run.state.detail = job("job-b", "paused");
  run.pending[0].resolve({ events: [{ id: "event-a" }] });
  await audit;
  await new Promise((resolve) => setTimeout(resolve, 10));

  check(run.state.detail && run.state.detail.id === "job-b", "job B stays open after job A's audit reply");
  check(!Array.isArray(run.state.audit) || run.state.audit.length === 0,
    "job A's audit events are not shown under job B (got " + JSON.stringify(run.state.audit) + ")");
  check(run.state.auditStatus === "idle", "job B's audit stays idle, not job A's ready/error state");

  console.log("issue_4095_integrations_job_selection: " + passed + " checks passed");
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
