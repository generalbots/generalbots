#!/usr/bin/env node
"use strict";

/*
 * #3693 — the standalone analytics route must load htmx itself.
 *
 * `/suite/analytics/analytics.html` is a fragment full of `hx-get` panels. The
 * desktop shell supplies htmx, but opening the route directly left
 * `window.htmx` undefined, so no panel fired: the four "Loading chart data…"
 * placeholders stayed forever and the metric cards stayed at "--".
 *
 * The fix is an idempotent loader (analytics-bootstrap.js) that loads htmx,
 * the credential transports (security bootstrap + htmx-auth) and then calls
 * htmx.process() on the placeholders. This guard pins the source-order
 * contract and exercises the loader in the shared MiniNode DOM.
 *
 * Run: node botui/ui/suite/tests/issue_3693_analytics_htmx_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const REPO = path.resolve(SUITE, "../../..");

const PAGE = path.join(SUITE, "analytics/analytics.html");
const BOOTSTRAP = path.join(SUITE, "analytics/analytics-bootstrap.js");
const HTMX_AUTH = path.join(SUITE, "js/htmx-auth.js");

let passed = 0;
const failures = [];

function check(condition, label, extra) {
  if (condition) {
    passed += 1;
    console.log("ok   " + label);
    return;
  }
  failures.push(label);
  console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

const page = read(PAGE);
const bootstrap = read(BOOTSTRAP);
const htmxAuth = read(HTMX_AUTH);

const PANELS =
  '<div id="analytics-app" data-gb-app="analytics">' +
  '<div id="messagesChart" hx-get="/api/ui/analytics/timeseries/messages" ' +
  'hx-trigger="load, every 60s" hx-swap="innerHTML">Loading chart data...</div>' +
  '<div id="activityFeed" hx-get="/api/ui/analytics/activity/recent" ' +
  'hx-trigger="load, every 15s" hx-swap="innerHTML">Loading activity...</div>' +
  "</div>";

/* ------------------------------------------------------------------ source */

const bootstrapTag = page.indexOf('analytics-bootstrap.js');
const firstPanel = page.indexOf("hx-get=");

check(bootstrapTag !== -1, "#3693 the page ships the analytics bootstrap script");
check(firstPanel !== -1, "#3693 the page still declares hx-get panels");
check(bootstrapTag !== -1 && firstPanel !== -1 && bootstrapTag < firstPanel,
  "#3693 the bootstrap is included before the first hx-get placeholder (source order)");

check(/\/suite\/js\/vendor\/htmx\.min\.js/.test(bootstrap),
  "#3693 the bootstrap declares the local htmx loader");
check(/\/suite\/js\/htmx-auth\.js/.test(bootstrap),
  "#3693 the bootstrap includes htmx-auth");
check(bootstrap.indexOf("htmx.min.js") < bootstrap.indexOf("htmx-auth.js"),
  "#3693 htmx is requested before htmx-auth");
check(/!window\.htmx/.test(bootstrap),
  "#3693 the loader is skipped when htmx already exists");
check(/htmx\.process\s*\(/.test(bootstrap),
  "#3693 the loader processes the placeholders after loading");
check(/security-bootstrap\/01_tokens\.js/.test(bootstrap) &&
  /security-bootstrap\/02_interceptors\.js/.test(bootstrap),
  "#3693 the standalone route loads the shared credential transports");
check(/document\.readyState === "loading"/.test(bootstrap),
  "#3693 a second pass runs when the document was still parsing");
check(/window\.__GB_HTMX_AUTH__/.test(htmxAuth) &&
  /htmx:configRequest/.test(htmxAuth),
  "#3693 htmx-auth installs the configRequest header transport");
check(/detail\.headers\.Authorization = "Bearer "/.test(htmxAuth),
  "#3693 htmx-auth adds the Authorization header");

/* --------------------------------------------------------------- harnesses */

function makeEnv(options) {
  const opts = options || {};
  const document = createDocument();
  document.body.innerHTML = opts.body || PANELS;
  document.readyState = opts.readyState || "complete";

  const appended = [];
  const realAppend = document.head.appendChild.bind(document.head);
  document.head.appendChild = function (node) {
    appended.push(node);
    return realAppend(node);
  };

  const quiet = { log() {}, info() {}, warn() {}, error() {} };
  const sandbox = {
    document,
    console: opts.console || quiet,
    URL,
    location: { href: "http://localhost:3000/suite/analytics/analytics.html" },
  };
  sandbox.window = sandbox;
  sandbox.addEventListener = function () {};
  if (opts.htmx) sandbox.htmx = opts.htmx;
  if (opts.security) sandbox.GBSecurity = opts.security;
  if (opts.htmxAuthInstalled) sandbox.__GB_HTMX_AUTH__ = true;

  const context = vm.createContext(sandbox);
  return {
    document,
    sandbox,
    appended,
    run(file) {
      vm.runInContext(read(file), context, { filename: path.basename(file) });
    },
  };
}

function htmxStub() {
  const calls = [];
  return {
    calls,
    process(target) { calls.push(target); },
  };
}

function runToEnd(env) {
  let index = 0;
  while (index < env.appended.length) {
    const script = env.appended[index];
    index += 1;
    if (typeof script.onload === "function") script.onload();
  }
}

/* ---------------------------------------------------------- standalone boot */

function testStandaloneBoot() {
  const htmx = htmxStub();
  const env = makeEnv({
    security: { getToken() { return "head.body.signature"; } },
  });
  env.run(BOOTSTRAP);

  check(env.appended.length === 1, "standalone boot starts with the htmx request",
    env.appended.map((s) => s.src).join(", "));
  check(env.appended[0] && /htmx\.min\.js$/.test(env.appended[0].src),
    "the first script is the local htmx build");
  check(env.appended.every((s) => s.async === false),
    "the loader preserves execution order with async=false");

  env.sandbox.htmx = htmx;
  env.appended[0].onload();
  check(htmx.calls.length === 0,
    "placeholders are not processed before the auth transport settled");
  check(env.appended.length === 2, "the auth transport is requested after htmx loads");
  check(/htmx-auth\.js/.test(env.appended[1].src),
    "the second script is htmx-auth");

  env.run(HTMX_AUTH); // load the auth module the way the script onload would
  env.appended[1].onload();

  check(htmx.calls.length === 1, "the placeholders are processed exactly once after load");
  check(htmx.calls[0] && htmx.calls[0].getAttribute("id") === "analytics-app",
    "htmx.process receives the analytics root that holds the panels");
  check(env.sandbox.__GBAnalyticsBootstrap.processed === true,
    "the bootstrap records that processing happened");

  /* Header transport: a readable token becomes an Authorization header. */
  const detail = {
    path: "/api/ui/analytics/timeseries/messages",
    headers: {},
  };
  env.document.dispatchEvent({ type: "htmx:configRequest", detail });
  check(detail.headers.Authorization === "Bearer head.body.signature",
    "htmx:configRequest carries the bearer token", JSON.stringify(detail.headers));

  const outsideApi = { path: "/favicon.ico", headers: {} };
  env.document.dispatchEvent({ type: "htmx:configRequest", detail: outsideApi });
  check(!outsideApi.headers.Authorization,
    "the transport leaves paths outside /api and /suite unauthenticated");

  const before = env.appended.length;
  env.run(BOOTSTRAP);
  check(env.appended.length === before,
    "re-running the bootstrap does not load a second htmx copy");
}

/* ------------------------------------------- credential bootstrap when absent */

function testSecurityBootstrapRequested() {
  const htmx = htmxStub();
  const env = makeEnv({});
  env.sandbox.htmx = htmx; // htmx present, the credential stack is not
  env.run(BOOTSTRAP);

  check(env.appended.length === 1,
    "a credential-less page starts by requesting the credential stack");
  runToEnd(env);

  const sources = env.appended.map((s) => s.src);
  check(sources.length === 5, "the loader requests the credential stack plus htmx-auth",
    sources.join(", "));
  check(/htmx-auth\.js/.test(sources[sources.length - 1] || ""),
    "htmx-auth loads after the credential transports");
  check(sources.filter((src) => /security-bootstrap\//.test(src)).length === 4,
    "all four shared credential modules are requested");

  check(htmx.calls.length === 1,
    "placeholders are processed only after the whole credential stack settles");
}

/* ------------------------------------------------------- desktop-shell path */

function testDesktopShellPath() {
  const htmx = htmxStub();
  const env = makeEnv({
    htmx,
    security: { getToken() { return "head.body.signature"; } },
    htmxAuthInstalled: true,
  });
  env.run(BOOTSTRAP);

  check(env.appended.length === 0,
    "the desktop shell path loads no scripts: htmx and htmx-auth already exist");
  check(htmx.calls.length === 1,
    "the desktop shell path still processes the injected panels");
  check(htmx.calls[0] && htmx.calls[0].getAttribute("id") === "analytics-app",
    "the desktop shell path processes the analytics root");
}

/* ------------------------------------------------------ parsing-document path */

function testParsingDocument() {
  const htmx = htmxStub();
  const env = makeEnv({
    security: { getToken() { return "head.body.signature"; } },
    readyState: "loading",
    body: '<div id="analytics-app"></div>',
  });
  env.sandbox.htmx = htmx;
  env.run(BOOTSTRAP);
  runToEnd(env);
  check(htmx.calls.length === 1, "a document still parsing is processed once the loader settles");

  /* The document content now exists; the deferred DOMContentLoaded pass picks
   * up the placeholders that were parsed after the loader settled. */
  env.document.body.innerHTML = PANELS;
  env.document.dispatchEvent({ type: "DOMContentLoaded" });
  check(htmx.calls.length === 2,
    "DOMContentLoaded re-processes the placeholders that appeared later");
}

const tests = [
  ["standalone boot", testStandaloneBoot],
  ["credential bootstrap when absent", testSecurityBootstrapRequested],
  ["desktop shell path", testDesktopShellPath],
  ["parsing document", testParsingDocument],
];

tests.forEach(function (entry) {
  try {
    entry[1]();
  } catch (error) {
    failures.push(entry[0] + " threw");
    console.error("FAIL " + entry[0] + " threw\n  " +
      (error && error.stack ? error.stack : error));
  }
});

console.log(passed + " passed, " + failures.length + " failed");
if (failures.length > 0) process.exit(1);
console.log("all issue 3693 analytics htmx guards passed");
