#!/usr/bin/env node
"use strict";

/*
 * #3055 — offline regression for Slides CSRF on title save and collab panels.
 *
 * Direct navigation to /suite/slides/slides.html skips desktop.html and its
 * security bootstrap, and htmx can load after the bootstrap initialises. The
 * real UI then sent POST /api/slides/save, POST /api/activity and
 * POST /api/collab/versions without X-CSRF-Token and production answered 403
 * csrf_validation_failed. Run with no server, browser or cargo:
 *   node botui/ui/suite/tests/issue_3055_slides_csrf_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const SLIDES_HTML = path.join(SUITE, "slides", "slides.html");
const LOADER = path.join(SUITE, "slides", "slides-htmx-loader.js");
const ACTIVITY = path.join(SUITE, "js", "collab-activity.js");
const VERSIONS = path.join(SUITE, "js", "collab-versions.js");
const SLIDES_COLLAB = path.join(SUITE, "slides", "slides-collab.js");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

// 1. Standalone Slides must boot the shared security bootstrap before its
// htmx loader so GBSession/GBSecurity exist on direct navigation.
const slidesHtml = read(SLIDES_HTML);
const bootstrapAt = slidesHtml.indexOf("/suite/js/standalone-security-bootstrap.js");
const loaderAt = slidesHtml.indexOf("/suite/slides/slides-htmx-loader.js");
check(bootstrapAt !== -1, "slides.html loads standalone-security-bootstrap.js");
check(loaderAt !== -1, "slides.html loads slides-htmx-loader.js");
check(bootstrapAt !== -1 && loaderAt !== -1 && bootstrapAt < loaderAt,
  "standalone security bootstrap loads before slides-htmx-loader.js");
check(slidesHtml.includes('id="presTitle"') &&
  slidesHtml.includes('hx-post="/api/slides/save"'),
  "slides.html title input posts to /api/slides/save");

// 2. Loader CSRF listener: newest rotated cookie token, decoded, refreshed on
// each request; GBSecurity token wins; explicit headers are never overwritten;
// cross-origin paths are ignored.
function loadLoader() {
  const listeners = [];
  const document = {
    cookie: "",
    baseURI: "https://app.test/suite/slides/slides.html",
    addEventListener: function (type, fn) {
      if (type === "htmx:configRequest") listeners.push(fn);
    },
    createElement: function () { return {}; },
    body: { appendChild: function () {} }
  };
  const sandbox = {
    console: console,
    URL: URL,
    decodeURIComponent: decodeURIComponent,
    document: document,
    htmx: {},
    location: { origin: "https://app.test", href: document.baseURI }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(LOADER), sandbox, { filename: "slides-htmx-loader.js" });
  return {
    sandbox: sandbox,
    document: document,
    fire: function (detail) {
      listeners.forEach(function (fn) { fn({ detail: detail }); });
      return detail;
    }
  };
}

const loaderHarness = loadLoader();
loaderHarness.document.cookie = "csrf_token=old.token.111; other=1; csrf_token=new%2Btoken.222";
let detail = loaderHarness.fire({ path: "/api/slides/save", headers: {} });
check(detail.headers["X-CSRF-Token"] === "new+token.222",
  "title save htmx request gets the newest decoded X-CSRF-Token cookie");

loaderHarness.document.cookie = "csrf_token=rotated%2Btoken.333";
detail = loaderHarness.fire({ path: "/api/slides/save", headers: {} });
check(detail.headers["X-CSRF-Token"] === "rotated+token.333",
  "title save reads a refreshed CSRF cookie on the next request");

loaderHarness.sandbox.GBSecurity = { getCsrfToken: function () { return "security-token"; } };
detail = loaderHarness.fire({ path: "/api/slides/save", headers: {} });
check(detail.headers["X-CSRF-Token"] === "security-token",
  "GBSecurity token is preferred when present");

detail = loaderHarness.fire({
  path: "/api/slides/save",
  headers: { "x-csrf-token": "explicit-token" }
});
check(detail.headers["x-csrf-token"] === "explicit-token" &&
  detail.headers["X-CSRF-Token"] === undefined,
  "existing CSRF header is preserved case-insensitively");

detail = loaderHarness.fire({ path: "https://evil.example/api/slides/save", headers: {} });
check(detail.headers["X-CSRF-Token"] === undefined,
  "cross-origin htmx requests do not receive the CSRF token");

// 3. Activity writes send a live CSRF token through both the direct fetch and
// shared-session paths.
function loadPanel(file, filename, expose) {
  const calls = [];
  const document = { cookie: "csrf_token=panel%2Bold.111" };
  const sandbox = {
    console: console,
    Promise: Promise,
    decodeURIComponent: decodeURIComponent,
    document: document,
    fetch: function (url, options) {
      calls.push({ url: url, options: options || {} });
      return Promise.resolve({
        ok: true,
        json: function () { return Promise.resolve(Array.isArray(expose) ? [] : {}); }
      });
    },
    gbT: function (key, fallback) { return fallback || key; }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(file), sandbox, { filename: filename });
  return { sandbox: sandbox, document: document, calls: calls };
}

(async function runAsyncChecks() {
  const activity = loadPanel(ACTIVITY, "collab-activity.js", "activity");
  await activity.sandbox.GBCollabActivity.record({
    resourceType: "slides",
    resourceId: "deck-1",
    action: "edit"
  });
  let call = activity.calls[0];
  check(call && call.url === "/api/activity", "activity record posts to /api/activity");
  check(call && call.options.method === "POST", "activity record uses POST");
  check(call && call.options.headers["X-CSRF-Token"] === "panel+old.111",
    "activity POST carries decoded X-CSRF-Token");
  check(call && call.options.headers["Content-Type"] === "application/json",
    "activity POST keeps JSON content type");

  activity.document.cookie = "csrf_token=panel%2Bnew.222";
  await activity.sandbox.GBCollabActivity.record({
    resourceType: "slides",
    resourceId: "deck-1",
    action: "edit"
  });
  call = activity.calls[1];
  check(call && call.options.headers["X-CSRF-Token"] === "panel+new.222",
    "activity POST refreshes the CSRF token from the cookie");

  activity.sandbox.GBSession = {
    fetch: function (url, options) {
      activity.calls.push({ url: url, options: options || {} });
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } });
    }
  };
  await activity.sandbox.GBCollabActivity.record({
    resourceType: "slides",
    resourceId: "deck-1",
    action: "edit"
  });
  call = activity.calls[2];
  check(call && call.options.headers["X-CSRF-Token"] === "panel+new.222",
    "activity shared-session requests carry X-CSRF-Token");

  const versions = loadPanel(VERSIONS, "collab-versions.js", "versions");
  await versions.sandbox.GBCollabVersions.snapshot({
    resourceType: "slides",
    resourceId: "deck-1",
    content: "<div>snapshot</div>"
  });
  call = versions.calls[0];
  check(call && call.url === "/api/collab/versions", "version snapshot posts to /api/collab/versions");
  check(call && call.options.method === "POST", "version snapshot uses POST");
  check(call && call.options.headers["X-CSRF-Token"] === "panel+old.111",
    "version snapshot POST carries decoded X-CSRF-Token");
  check(call && call.options.headers["Content-Type"] === "application/json",
    "version snapshot POST keeps JSON content type");

  versions.document.cookie = "csrf_token=panel%2Bnew.222";
  await versions.sandbox.GBCollabVersions.snapshot({
    resourceType: "slides",
    resourceId: "deck-1",
    content: "<div>snapshot 2</div>"
  });
  call = versions.calls[1];
  check(call && call.options.headers["X-CSRF-Token"] === "panel+new.222",
    "version snapshot refreshes the CSRF token from the cookie");

  versions.sandbox.GBSession = {
    fetch: function (url, options) {
      versions.calls.push({ url: url, options: options || {} });
      return Promise.resolve({ ok: true, json: function () { return Promise.resolve({}); } });
    }
  };
  await versions.sandbox.GBCollabVersions.snapshot({
    resourceType: "slides",
    resourceId: "deck-1",
    content: "<div>snapshot 3</div>"
  });
  call = versions.calls[2];
  check(call && call.options.headers["X-CSRF-Token"] === "panel+new.222",
    "version snapshot shared-session requests carry X-CSRF-Token");

  // 4. Static contracts: the panel transports keep using the shared api path,
  // and the restore save path applies slidesCsrfHeaders.
  const activitySrc = read(ACTIVITY);
  const versionsSrc = read(VERSIONS);
  check(activitySrc.includes('api("/api/activity",') &&
    activitySrc.includes("X-CSRF-Token"),
    "collab-activity.js keeps its shared api transport and CSRF fallback");
  check(versionsSrc.includes('api("/api/collab/versions",') &&
    versionsSrc.includes("X-CSRF-Token"),
    "collab-versions.js keeps its shared api transport and CSRF fallback");
  const slidesCollabSrc = read(SLIDES_COLLAB);
  check(/slidesCsrfHeaders\(headers\)[\s\S]{0,120}fetch\("\/api\/slides\/save"/.test(slidesCollabSrc),
    "slides-collab restore save applies slidesCsrfHeaders before fetch");

  if (failures.length) {
    console.error("#3055 Slides CSRF offline checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#3055 Slides CSRF offline checks passed: " + passed);
})().catch(function (error) {
  console.error("#3055 Slides CSRF offline checks crashed:", error);
  process.exit(1);
});
