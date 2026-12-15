#!/usr/bin/env node
"use strict";

/*
 * #3916 — completing Alpha's bot pipeline promoted Beta after the user
 * switched the viewed project in Deploy.
 *
 * Boots the shipped dialog-deploy completion/actions modules with a recording
 * transport, deferred responses and a fake popup. No server, browser,
 * database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3916_vibe_deploy_run_destination_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const DIR = path.join(SUITE, "vibe", "dialog-deploy");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function boot() {
  const grid = { id: "vibeDeployMain", innerHTML: "", addEventListener: () => {} };
  const document = {
    getElementById: (id) => (id === "vibeDeployMain" ? grid : null),
    addEventListener: () => {},
    createElement: () => ({ addEventListener: () => {}, classList: { add() {}, remove() {} } }),
  };
  const requests = [];
  const timers = [];
  const openings = [];
  const popups = [];
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: (fn) => { timers.push(fn); return timers.length; },
    clearTimeout: () => {},
    localStorage: { getItem: () => null, setItem: () => {} },
    location: { hostname: "general.test", protocol: "https:" },
    currentProjectKind: "bot",
    openSharedApp: (app, opts) => openings.push({ app: app, opts: opts }),
    GBOpen: {
      popup: () => {
        const popup = {
          document: { body: { innerHTML: "" } },
          location: { href: "" },
          closed: false,
          close: function () { this.closed = true; },
        };
        popups.push(popup);
        return popup;
      },
    },
    gbLogError: () => {},
  };
  sandbox.window = sandbox;
  sandbox.VibeDialogs = {
    __deploy: {
      state: { projects: [], projectId: null, projectName: "", history: [], env: "production" },
    },
    esc: (value) => String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;"),
    el: (tag) => ({ tag: tag, appendChild: () => {}, addEventListener: () => {}, style: {} }),
    api: (endpoint, options) => {
      const rec = { url: endpoint, options: options || {}, consumed: false };
      rec.promise = new Promise((resolve, reject) => {
        rec.resolve = resolve;
        rec.reject = reject;
      });
      requests.push(rec);
      return rec.promise;
    },
  };
  vm.createContext(sandbox);
  ["04_completion.js", "03_actions.js"].forEach((name) => {
    vm.runInContext(fs.readFileSync(path.join(DIR, name), "utf8"), sandbox, { filename: name });
  });
  return {
    sandbox, grid, requests, openings, popups,
    M: sandbox.VibeDialogs.__deploy,
    take: (part, method) => {
      const rec = requests.find((item) => !item.consumed && item.url.indexOf(part) !== -1 &&
        (!method || (item.options && item.options.method === method)));
      if (rec) rec.consumed = true;
      return rec;
    },
  };
}

function setup(ctx, projects, currentId, kind) {
  ctx.M.state.projects = projects;
  ctx.M.state.projectId = currentId;
  ctx.M.state.projectName = "";
  ctx.sandbox.currentProjectKind = kind;
}

async function startRun(ctx, expectedId, runId) {
  ctx.M.deployPipeline();
  const start = ctx.take("/api/vibe/run", "POST");
  check(!!start, "deploy starts a pipeline request");
  check(start.options.body.project_id === expectedId, "pipeline starts for the viewed project " + expectedId);
  start.resolve({ success: true, run_id: runId, release: "rel-" + runId });
  await flush();
  const poll = ctx.take("/api/vibe/run/" + runId);
  check(!!poll, "the run is polled by its run id");
  return poll;
}

async function main() {
  // Alpha bot, switch viewed project to Beta app, finish Alpha -> only Alpha promoted.
  let ctx = boot();
  setup(ctx, [{ id: "A", name: "Alpha" }, { id: "B", name: "Beta" }], "A", "bot");
  const pollA = await startRun(ctx, "A", "rA");
  ctx.M.state.projectId = "B";
  ctx.M.state.projectName = "Beta";
  ctx.sandbox.currentProjectKind = "app";
  pollA.resolve({ state: "completed" });
  await flush();
  const promoteA = ctx.take("/api/vibe/projects/A/bot/deploy-prod", "POST");
  check(!!promoteA, "Alpha's completion promotes Alpha, not the viewed Beta");
  check(!ctx.requests.some((req) => req.url.indexOf("/projects/B/") !== -1),
    "no request touches Beta during Alpha's completion");
  promoteA.resolve({ success: true });
  await flush();
  check(ctx.openings.length === 1 && ctx.openings[0].opts.bot === "alpha" &&
    ctx.openings[0].opts.botEnv === "production", "the bot chat opens for Alpha's production bot");
  check(!ctx.openings.some((entry) => entry.opts && entry.opts.bot === "beta"),
    "no navigation opens Beta");
  check(ctx.grid.innerHTML.indexOf("Promotion complete for") !== -1 && ctx.grid.innerHTML.indexOf("Alpha") !== -1,
    "the success state names Alpha's promotion");

  // App completion uses the run's original project id and opens only its URL.
  ctx = boot();
  setup(ctx, [{ id: "A", name: "Alpha" }], "A", "app");
  let poll = await startRun(ctx, "A", "rApp");
  ctx.M.state.projectId = "B";
  ctx.M.state.projectName = "Beta";
  poll.resolve({ state: "completed" });
  await flush();
  const previewA = ctx.take("/api/vibe/projects/A/preview?env=production");
  check(!!previewA, "App completion reads Alpha's preview endpoint");
  check(!ctx.requests.some((req) => req.url.indexOf("/projects/B/") !== -1),
    "no app action targets the newly viewed project");
  previewA.resolve({ preview_url: "https://alpha.general.test/" });
  await flush();
  check(ctx.popups.length === 1 && ctx.popups[0].location.href === "https://alpha.general.test/",
    "the deployed app opens its own live URL");
  check(ctx.grid.innerHTML.indexOf("Alpha") !== -1, "the app completion status names Alpha");

  // Two runs finishing in reverse order keep their own destinations.
  ctx = boot();
  setup(ctx, [{ id: "A", name: "Alpha" }, { id: "B", name: "Beta" }], "A", "bot");
  const alphaPoll = await startRun(ctx, "A", "rA");
  ctx.M.state.projectId = "B";
  ctx.M.state.projectName = "Beta";
  ctx.sandbox.currentProjectKind = "app";
  const betaPoll = await startRun(ctx, "B", "rB");
  betaPoll.resolve({ state: "completed" });
  await flush();
  const betaPreview = ctx.take("/api/vibe/projects/B/preview?env=production");
  check(!!betaPreview, "Beta's completion targets Beta's app preview");
  betaPreview.resolve({ preview_url: "https://beta.general.test/" });
  await flush();
  alphaPoll.resolve({ state: "completed" });
  await flush();
  const alphaPromote = ctx.take("/api/vibe/projects/A/bot/deploy-prod", "POST");
  check(!!alphaPromote, "Alpha's later completion still targets Alpha's bot promotion");
  alphaPromote.resolve({ success: true });
  await flush();
  check(ctx.popups.length === 1 && ctx.popups[0].location.href === "https://beta.general.test/",
    "Beta's app opens Beta's URL");
  check(ctx.openings.some((entry) => entry.opts && entry.opts.bot === "alpha"),
    "Alpha's bot chat opens Alpha's bot");
  check(!ctx.openings.some((entry) => entry.opts && entry.opts.bot === "beta"),
    "Alpha's completion never opens Beta's bot chat");

  // Failed promotion keeps the run reference and retries only the promotion.
  ctx = boot();
  setup(ctx, [{ id: "A", name: "Alpha" }], "A", "bot");
  const failedPoll = await startRun(ctx, "A", "rFail");
  failedPoll.resolve({ state: "completed" });
  await flush();
  const failedPromote = ctx.take("/api/vibe/projects/A/bot/deploy-prod", "POST");
  failedPromote.resolve({ success: false, error: "denied" });
  await flush();
  check(ctx.grid.innerHTML.indexOf("run #rFail") !== -1 && ctx.grid.innerHTML.indexOf("promotion failed") !== -1,
    "a failed promotion keeps the run reference and names the failure");
  check(ctx.openings.length === 0, "a failed promotion does not open a chat");
  const runStartsBefore = ctx.requests.filter((req) => req.url === "/api/vibe/run" && req.options.method === "POST").length;
  ctx.M.retryPromotion();
  await flush();
  const retryPromote = ctx.take("/api/vibe/projects/A/bot/deploy-prod", "POST");
  check(!!retryPromote, "retry promotion targets the same project again");
  const runStartsAfter = ctx.requests.filter((req) => req.url === "/api/vibe/run" && req.options.method === "POST").length;
  check(runStartsBefore === 1 && runStartsAfter === 1, "retrying promotion does not repeat the completed pipeline");
  retryPromote.resolve({ success: true });
  await flush();
  check(ctx.grid.innerHTML.indexOf("Promotion complete") !== -1, "the retried promotion succeeds");

  // Monitoring timeout keeps the run reference and resumes the same run.
  ctx = boot();
  ctx.M.waitDeployFinished("rSlow", 121, { projectId: "A", projectName: "Alpha", kind: "bot", env: "production" });
  check(ctx.requests.length === 0, "a monitoring timeout does not restart the pipeline");
  check(ctx.grid.innerHTML.indexOf("rSlow") !== -1 && ctx.grid.innerHTML.indexOf("still running") !== -1,
    "the timeout keeps the run reference");
  ctx.M.resumeDeployment();
  const resumePoll = ctx.take("/api/vibe/run/rSlow");
  check(!!resumePoll, "resume monitoring polls the original run id");
  resumePoll.resolve({ state: "completed" });
  await flush();
  check(!!ctx.take("/api/vibe/projects/A/bot/deploy-prod", "POST"),
    "finishing the resumed run promotes its stored destination");

  // A missing destination stops at a reviewable status with no action.
  ctx = boot();
  ctx.M.waitDeployFinished("rUnknown", 0, null);
  check(ctx.requests.length === 0 && ctx.openings.length === 0, "no action runs without a stored destination");
  check(ctx.grid.innerHTML.indexOf("rUnknown") !== -1 && ctx.grid.innerHTML.indexOf("review") !== -1,
    "the missing destination stops at a reviewable status");

  console.log("issue_3916_vibe_deploy_run_destination: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
