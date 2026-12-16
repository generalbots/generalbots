#!/usr/bin/env node
"use strict";

/*
 * #4176 — meeting-link login fails with "Proxy error: error sending request
 * for url (http://localhost:5858/api/cloud/auth/login)" and the error shows
 * twice.
 *
 * Offline regression:
 *   1. the login form posts same-origin to /api/cloud/auth/login;
 *   2. the proxy hides the internal loopback target and returns a structured
 *      502 JSON error;
 *   3. the login page turns that proxy failure into one localized, actionable
 *      message (no raw localhost URL, no duplicate live-region copy);
 *   4. backend loopback aliases are canonicalized so localhost never resolves
 *      to IPv6 against an IPv4-only BotServer;
 *   5. auth pages do not inject a hard-coded localhost cloud origin.
 *
 * Run: node botui/ui/suite/tests/issue_4176_login_proxy_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CLOUD_HTML = "botui/ui/login/index.html";
const CLOUD_AUTH = "botui/ui/login/js/cloud-auth.js";
const SSO = "botui/ui/login/js/sso-handoff.js";
const PROXY = "botui/src/ui_server/proxy.rs";
const STATE = "botui/src/shared/state.rs";
const LOGIN_RS = "botui/src/ui_server/login.rs";
const CATALOGS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function productionSource(text) { return String(text).split("#[cfg(test)]")[0]; }

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
}

function storage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => { map.set(key, String(value)); },
    removeItem: (key) => { map.delete(key); },
    clear: () => { map.clear(); },
  };
}
function submitEvent() {
  return {
    type: "submit",
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
  };
}
function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    text: () => Promise.resolve(typeof body === "string" ? body : JSON.stringify(body)),
  };
}

function buildPage(fetchImpl) {
  const document = createDocument();
  const body = /<body[^>]*>([\s\S]*)<\/body>/i.exec(read(CLOUD_HTML))[1];
  document.body.innerHTML = body;
  const requests = [];
  const keys = [];
  const listeners = {};
  const sandbox = {
    console,
    document,
    navigator: { language: "en" },
    localStorage: storage(),
    sessionStorage: storage(),
    URL,
    URLSearchParams,
    AbortController,
    location: {
      origin: "https://login.generalbots.org",
      hostname: "login.generalbots.org",
      protocol: "https:",
      search: "",
      pathname: "/login",
      assign() {},
      replace() {},
    },
    matchMedia() { return { matches: false }; },
    addEventListener(type, listener) { (listeners[type] || (listeners[type] = [])).push(listener); },
    fetch(url, init) {
      requests.push({ url, init });
      return Promise.resolve(fetchImpl(url, init));
    },
    setTimeout() { return 0; },
    clearTimeout() {},
  };
  vm.createContext(sandbox);
  vm.runInContext("window = globalThis; window.self = window; window.top = window;", sandbox);
  sandbox.gbT = (key, fallback) => { keys.push(key); return fallback; };
  vm.runInContext(read(SSO), sandbox);
  vm.runInContext(read(CLOUD_AUTH), sandbox);
  return { document, sandbox, requests, keys };
}

function fill(page, email, password) {
  page.document.getElementById("login-email").value = email || "rodriguez@example.org";
  page.document.getElementById("login-password").value = password || "secret";
}

const html = read(CLOUD_HTML);
const auth = read(CLOUD_AUTH);
const proxy = read(PROXY);
const state = read(STATE);
const loginRs = read(LOGIN_RS);

check(auth.indexOf("const API_BASE = '/api/cloud';") !== -1, "login API base is same-origin /api/cloud");
check(html.indexOf("fetch('/api/cloud/auth/login'") !== -1, "login page posts to same-origin /api/cloud/auth/login");
check(auth.indexOf("credentials: 'same-origin'") !== -1, "login fetch keeps the same-origin cookie");
check(html.indexOf("http://localhost:4000") === -1, "login page has no hard-coded localhost cloud origin");
check(html.indexOf("http://localhost:5858") === -1 && auth.indexOf("http://localhost:5858") === -1,
  "login frontend never hard-codes the loopback backend port");
check(proxy.indexOf("proxy_error") !== -1 && proxy.indexOf("backend_unavailable") !== -1,
  "proxy returns a stable structured backend-unavailable code");
check(proxy.indexOf("format!(\"Proxy error: {e}\")") === -1,
  "proxy no longer exposes the raw reqwest target as plain text");
check(productionSource(state).indexOf('127.0.0.1') !== -1 &&
  productionSource(state).indexOf('localhost') !== -1,
  "backend URL resolution canonicalizes loopback aliases");
check(productionSource(loginRs).indexOf("http://localhost:4000") === -1,
  "login server does not inject localhost:4000 into deployed auth pages");

CATALOGS.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/login.ftl");
  check(/^login-error-service-unavailable = .+/m.test(catalog),
    "catalog " + locale + " localizes login-error-service-unavailable");
  check(/^signup-error-service-unavailable = .+/m.test(catalog),
    "catalog " + locale + " localizes signup-error-service-unavailable");
});

(async function run() {
  const rawProxy = "Proxy error: error sending request for url (http://localhost:5858/api/cloud/auth/login)";

  let page = buildPage(() => response(502, rawProxy));
  fill(page);
  await page.sandbox.handleLogin(submitEvent());
  const login = page.requests[0];
  check(login && login.url === "/api/cloud/auth/login", "form posts to same-origin /api/cloud/auth/login", login && login.url);
  check(login && login.init && login.init.credentials === "same-origin", "request carries same-origin credentials");
  check(page.keys.indexOf("login-error-service-unavailable") !== -1,
    "proxy failure names the localized unavailable key", page.keys.join(","));
  let errEl = page.document.getElementById("login-error");
  let errText = errEl.textContent;
  check(errEl.style.display === "block" && errText.length > 0, "proxy failure is visible");
  check(errText.indexOf("localhost:5858") === -1 && errText.indexOf("Proxy error") === -1,
    "proxy failure does not leak the internal target", errText);
  const unavailableCount = errText.split("temporarily unavailable").length - 1;
  check(unavailableCount === 1, "proxy failure appears once in the error box", errText);
  check(page.document.getElementById("login-live").textContent === "",
    "error is not duplicated into the live region");
  check(page.document.getElementById("login-btn").disabled === false, "button is re-enabled after failure");

  page = buildPage(() => response(502, {
    error: "proxy_error",
    error_code: "backend_unavailable",
    detail: "The service is temporarily unavailable. Try again in a moment.",
  }));
  fill(page);
  await page.sandbox.handleLogin(submitEvent());
  check(page.keys.indexOf("login-error-service-unavailable") !== -1,
    "structured proxy error shows the localized unavailable key");
  errEl = page.document.getElementById("login-error");
  check(errEl.textContent.indexOf("localhost") === -1 && errEl.textContent.indexOf("Proxy error") === -1,
    "structured proxy error is mapped to the friendly message", errEl.textContent);

  page = buildPage(() => response(401, { detail: "Invalid email or password" }));
  fill(page, "demo@example.org", "wrong");
  await page.sandbox.handleLogin(submitEvent());
  errEl = page.document.getElementById("login-error");
  check(errEl.textContent === "Invalid email or password", "normal credential errors still surface the backend detail", errEl.textContent);
  check(page.keys.indexOf("login-error-service-unavailable") === -1,
    "credential errors are not mislabeled as service outages");

  console.log("\n#4176 login proxy offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
  console.error("FAIL harness: " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
