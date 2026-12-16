#!/usr/bin/env node
"use strict";

/*
 * #4124 — a collaborator read belongs to the item that requested it.
 *
 * Open Alpha, switch to Beta before Alpha answers, then deliver Alpha's list.
 * The dialog title is Beta, so Beta's reviewers must stay on screen; Alpha's
 * late list, links, error and empty hint may not replace them. The same guard
 * covers Alpha -> Beta -> Alpha and closing the dialog while a read is in
 * flight.
 *
 * This offline Node/VM regression loads the shipped collab-share.js with the
 * deterministic mini DOM and controlled fetch deferreds. No server, browser,
 * database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4124_collab_share_stale_read_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/js/collab-share.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function tick() {
  return new Promise((resolve) => setImmediate(resolve));
}

function boot() {
  const document = createDocument();
  const calls = [];
  function controlledFetch(url) {
    let resolve;
    let reject;
    const promise = new Promise((res, rej) => {
      resolve = res;
      reject = rej;
    });
    calls.push({ url: String(url), resolve, reject, done: false });
    return promise;
  }
  const window = {
    document,
    fetch: controlledFetch,
    location: { origin: "http://localhost:3000", hostname: "localhost", href: "" },
    localStorage: { getItem: () => null },
    sessionStorage: { getItem: () => null },
    productConfig: {},
    gbT: (key, fallback) => fallback || key,
  };
  const context = {
    window,
    document,
    fetch: controlledFetch,
    console,
    localStorage: window.localStorage,
    sessionStorage: window.sessionStorage,
    navigator: { clipboard: { writeText() {} } },
    setTimeout,
    clearTimeout,
  };
  vm.runInNewContext(fs.readFileSync(path.join(ROOT, MODULE), "utf8"), context, {
    filename: MODULE,
  });
  return { document, calls, share: window.GBCollabShare };
}

function response(body) {
  return {
    ok: true,
    status: 200,
    statusText: "OK",
    json: () => Promise.resolve(body),
  };
}

function pending(calls, needle) {
  return calls.filter((call) => call.url.indexOf(needle) !== -1 && !call.done);
}

async function answer(calls, needle, body) {
  const call = pending(calls, needle)[0];
  check(!!call, "requested " + needle);
  if (!call) return null;
  call.done = true;
  call.resolve(response(body));
  await tick();
  await tick();
  return call;
}

async function reject(calls, needle, message) {
  const call = pending(calls, needle)[0];
  check(!!call, "requested " + needle);
  if (!call) return null;
  call.done = true;
  call.reject(new Error(message));
  await tick();
  await tick();
  return call;
}

function listText(document) {
  return document.getElementById("gbs-list").textContent;
}

function titleText(document) {
  return document.querySelector(".gbs-title").textContent;
}

function errorState(document) {
  const element = document.getElementById("gbs-error");
  return { text: element.textContent, display: element.style.display };
}

const BETA = [{ grantee_id: "beta@example.com", grantee_type: "user", role: "viewer" }];
const ALPHA = [{ grantee_id: "alpha@example.com", grantee_type: "user", role: "editor" }];

async function alphaToBeta() {
  const app = boot();
  app.share.open({ resourceType: "docs", resourceId: "alpha", title: "Share Alpha" });
  check(listText(app.document) === "", "A new item clears the previous rows synchronously");

  app.share.open({ resourceType: "docs", resourceId: "beta", title: "Share Beta" });
  await answer(app.calls, "resource_id=beta", BETA);
  await answer(app.calls, "/api/collab/links?resource_type=docs&resource_id=beta", []);
  check(titleText(app.document) === "Share Beta", "the open dialog belongs to Beta");
  check(listText(app.document).indexOf("beta@example.com") !== -1,
    "Beta renders its own reviewer list");

  await answer(app.calls, "resource_id=alpha", ALPHA);
  check(listText(app.document).indexOf("alpha@example.com") === -1,
    "Alpha's late reviewers never replace Beta's list");
  check(listText(app.document).indexOf("beta@example.com") !== -1,
    "Beta's reviewers survive Alpha's late response");
  check(pending(app.calls, "/api/collab/links?resource_type=docs&resource_id=alpha").length === 0,
    "a stale list stops before requesting Alpha's links");
}

async function alphaBetaAlpha() {
  const app = boot();
  app.share.open({ resourceType: "docs", resourceId: "alpha", title: "Share Alpha" });
  app.share.open({ resourceType: "docs", resourceId: "beta", title: "Share Beta" });
  app.share.open({ resourceType: "docs", resourceId: "alpha", title: "Share Alpha again" });

  const alphaReads = pending(app.calls, "resource_id=alpha");
  check(alphaReads.length === 2, "two reads were requested for Alpha");
  alphaReads[1].done = true;
  alphaReads[1].resolve(response([{ grantee_id: "alpha-new@example.com", grantee_type: "user", role: "editor" }]));
  await tick();
  await tick();
  alphaReads[0].done = true;
  alphaReads[0].resolve(response([{ grantee_id: "alpha-old@example.com", grantee_type: "user", role: "viewer" }]));
  await tick();
  await tick();

  check(listText(app.document).indexOf("alpha-new@example.com") !== -1,
    "the newest Alpha read renders after a Beta stop");
  check(listText(app.document).indexOf("alpha-old@example.com") === -1,
    "the first Alpha read cannot overwrite the newer Alpha read");
}

async function closeDuringRead() {
  const app = boot();
  app.share.open({ resourceType: "slides", resourceId: "deck-a", title: "Share Deck A" });
  app.share.close();
  await answer(app.calls, "resource_id=deck-a",
    [{ grantee_id: "late@example.com", grantee_type: "user", role: "viewer" }]);
  check(listText(app.document).indexOf("late@example.com") === -1,
    "a list delivered after close is discarded");
}

async function lateRejection() {
  const app = boot();
  app.share.open({ resourceType: "task", resourceId: "task-a", title: "Share Task A" });
  app.share.open({ resourceType: "task", resourceId: "task-b", title: "Share Task B" });
  await answer(app.calls, "resource_id=task-b", BETA);
  await answer(app.calls, "/api/collab/links?resource_type=task&resource_id=task-b", []);
  await reject(app.calls, "resource_id=task-a", "Alpha read failed");
  const state = errorState(app.document);
  check(state.text === "", "Alpha's late rejection never writes Beta's status line");
  check(state.display === "none", "the status line stays hidden for Beta");
  check(listText(app.document).indexOf("beta@example.com") !== -1,
    "a late rejection leaves Beta's list intact");
}

async function emptyResult() {
  const app = boot();
  app.share.open({ resourceType: "note", resourceId: "note-1", title: "Share Note" });
  await answer(app.calls, "resource_id=note-1", []);
  await answer(app.calls, "/api/collab/links?resource_type=note&resource_id=note-1", []);
  check(listText(app.document).indexOf("No people added yet.") !== -1,
    "an empty result renders the empty hint for the current item");
}

async function main() {
  await alphaToBeta();
  await alphaBetaAlpha();
  await closeDuringRead();
  await lateRejection();
  await emptyResult();

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exit(1);
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
