#!/usr/bin/env node
"use strict";

/*
 * #4145 — "Login button does nothing on mobile".
 *
 * Both shipped auth surfaces are covered:
 *   - cloud login  botui/ui/login/index.html + login/js/cloud-auth.js
 *   - suite login  botui/ui/suite/login.html + suite/login-page.js
 *
 * A tap on a phone can die in four places, and each one is asserted here:
 *   1. native `type="email"` validation (keyboard trailing space) blocks the
 *      submit event before the handler runs — the form is `novalidate` and the
 *      handler reports empty fields instead of staying silent;
 *   2. the on-load `focus()` opens the keyboard, which hides the button — the
 *      suite page only autofocuses on a fine pointer;
 *   3. a suspended request leaves the button disabled forever — a deadline
 *      aborts it, shows the timeout copy and re-enables the button;
 *   4. a double tap submits twice / a bfcache restore keeps the busy state.
 *
 * Run: node botui/ui/suite/tests/issue_4145_login_mobile_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const CLOUD_HTML = "botui/ui/login/index.html";
const CLOUD_AUTH = "botui/ui/login/js/cloud-auth.js";
const SSO = "botui/ui/login/js/sso-handoff.js";
const SUITE_HTML = "botui/ui/suite/login.html";
const SUITE_JS = "botui/ui/suite/login-page.js";
const SUITE_CSS = "botui/ui/suite/login-page.css";
const CATALOGS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) { passed += 1; return; }
  failed += 1;
  console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
}

/* ── CSS helpers ─────────────────────────────────────────────────────── */
function blockAfter(css, needle) {
  const start = css.indexOf(needle);
  if (start === -1) return "";
  const open = css.indexOf("{", start);
  if (open === -1) return "";
  let depth = 0;
  for (let i = open; i < css.length; i += 1) {
    if (css[i] === "{") depth += 1;
    else if (css[i] === "}") {
      depth -= 1;
      if (depth === 0) return css.slice(open + 1, i);
    }
  }
  return "";
}
function ruleBody(css, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = new RegExp(escaped + "\\s*\\{([^}]*)\\}").exec(css);
  return match ? match[1] : "";
}
function tagWith(html, marker) {
  const index = html.indexOf(marker);
  if (index === -1) return "";
  const open = html.lastIndexOf("<", index);
  const close = html.indexOf(">", index);
  return html.slice(open, close + 1);
}

/* ── 1. shipped markup / CSS ─────────────────────────────────────────── */
const cloudHtml = read(CLOUD_HTML);
const suiteHtml = read(SUITE_HTML);
const suiteCss = read(SUITE_CSS);

const cloudForm = tagWith(cloudHtml, 'id="login-form"');
check(/novalidate/.test(cloudForm), "cloud login form carries novalidate (no silent native block)", cloudForm);
check(/onsubmit="onLoginSubmit\(event\)"/.test(cloudForm), "cloud form still submits through onLoginSubmit", cloudForm);
check(/handleLogin\(e\)/.test(cloudHtml), "cloud inline wrapper still reaches handleLogin");

const cloudEmail = tagWith(cloudHtml, 'id="login-email"');
check(/autocapitalize="none"/.test(cloudEmail), "cloud email input disables capitalisation", cloudEmail);
check(/autocorrect="off"/.test(cloudEmail), "cloud email input disables autocorrect", cloudEmail);
check(/spellcheck="false"/.test(cloudEmail), "cloud email input disables spellcheck", cloudEmail);
check(/enterkeyhint="next"/.test(cloudEmail), "cloud email input exposes enterkeyhint", cloudEmail);
check(/enterkeyhint="go"/.test(tagWith(cloudHtml, 'id="login-password"')), "cloud password submits with the Go key");

check(/touch-action:\s*manipulation/.test(ruleBody(cloudHtml, ".btn")),
  "cloud submit button uses touch-action: manipulation", ruleBody(cloudHtml, ".btn"));
check(/align-items:\s*flex-start/.test(blockAfter(cloudHtml, "@media (max-width: 560px)")),
  "cloud card is top-anchored at phone width");

const suiteEmail = tagWith(suiteHtml, 'id="login-email"');
check(/autocapitalize="none"/.test(suiteEmail), "suite email input disables capitalisation", suiteEmail);
check(/autocorrect="off"/.test(suiteEmail), "suite email input disables autocorrect", suiteEmail);
check(/spellcheck="false"/.test(suiteEmail), "suite email input disables spellcheck", suiteEmail);
check(/enterkeyhint="next"/.test(suiteEmail), "suite email input exposes enterkeyhint", suiteEmail);
check(/enterkeyhint="go"/.test(tagWith(suiteHtml, 'id="login-password"')), "suite password submits with the Go key");
check(/novalidate/.test(tagWith(suiteHtml, 'id="login-form"')), "suite login form carries novalidate");

check(/overflow-y:\s*auto/.test(ruleBody(suiteCss, "body")), "suite page scrolls instead of clipping");
check(!/overflow:\s*hidden/.test(ruleBody(suiteCss, "html, body")), "suite page is no longer unscrollable");
check(/min-height:\s*44px/.test(ruleBody(suiteCss, ".gb-login-submit")), "suite submit button is a 44px target");
check(/touch-action:\s*manipulation/.test(ruleBody(suiteCss, ".gb-login-submit")), "suite submit ignores double-tap zoom");
check(/width:\s*44px/.test(ruleBody(suiteCss, ".gb-login-pw-toggle")), "suite password toggle is a 44px target");
check(/align-items:\s*flex-start/.test(blockAfter(suiteCss, "@media (max-width: 480px), (pointer: coarse)")),
  "suite card is top-anchored for touch input");

CATALOGS.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/login.ftl");
  check(/^login-error-timeout = .+/m.test(catalog), "catalog " + locale + " has login-error-timeout");
});

/* ── 2. harness ──────────────────────────────────────────────────────── */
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
function jsonResponse(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status,
    text: () => Promise.resolve(JSON.stringify(body)),
  };
}
/* A request a phone suspends: it only settles on abort. The real-browser
 * fetch would also reject when the tab is discarded, so the harness adds a
 * watchdog: a handler that never settles fails the run instead of hanging it. */
function hangingRequest(init) {
  return new Promise((resolve, reject) => {
    const signal = init && init.signal;
    let done = false;
    const watchdog = setTimeout(() => {
      if (done) return;
      done = true;
      reject(new Error("harness: the request never settled (stuck Sign In button)"));
    }, 800);
    function abort() {
      if (done) return;
      done = true;
      clearTimeout(watchdog);
      const error = new Error("The user aborted a request.");
      error.name = "AbortError";
      reject(error);
    }
    if (!signal) return;
    if (signal.aborted) { abort(); return; }
    if (typeof signal.addEventListener === "function") signal.addEventListener("abort", abort);
  });
}

function buildPage(options) {
  const opts = options || {};
  const document = createDocument();
  const body = /<body[^>]*>([\s\S]*)<\/body>/i.exec(read(opts.html))[1];
  document.body.innerHTML = body;
  const requests = [];
  const keys = [];
  const navigations = [];
  const listeners = {};
  const timers = [];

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
      assign(value) { navigations.push(value); },
      replace(value) { navigations.push(value); },
    },
    matchMedia(query) {
      return { matches: opts.coarse !== false && query === "(pointer: coarse)", media: query };
    },
    addEventListener(type, listener) { (listeners[type] || (listeners[type] = [])).push(listener); },
    fetch(url, init) {
      const request = { url, init };
      requests.push(request);
      if (opts.loginFetch && String(url).indexOf("/auth/login") !== -1) return opts.loginFetch(init, request);
      if (opts.fetch) return opts.fetch(init, request);
      return Promise.resolve({ ok: false, status: 404, text: () => Promise.resolve("") });
    },
    setTimeout(callback) {
      timers.push(callback);
      if (opts.runTimersNow) callback();
      return timers.length;
    },
    clearTimeout() {},
  };

  vm.createContext(sandbox);
  vm.runInContext("window = globalThis; window.self = window; window.top = window;", sandbox);
  sandbox.gbT = (key, fallback) => { keys.push(key); return fallback; };
  if (opts.sso) vm.runInContext(read(SSO), sandbox);
  vm.runInContext(read(opts.script), sandbox);
  return {
    document, sandbox, requests, keys, navigations, timers,
    emit(type) { (listeners[type] || []).forEach((listener) => listener()); },
  };
}

async function cloudScenario(options) {
  return buildPage(Object.assign({
    html: CLOUD_HTML, script: CLOUD_AUTH, sso: true,
  }, options));
}

/* ── 3. cloud login behaviour ────────────────────────────────────────── */
/* A stuck handler must fail the run, never let node exit 0 with work pending. */
const watchdog = setTimeout(() => {
  console.error("FAIL harness: the offline run did not finish in 30s (a handler is stuck)");
  process.exit(1);
}, 30000);

(async function cloud() {
  /* An empty tap must be reported, never silent (this is why novalidate and
   * the handler-side check exist). */
  let page = await cloudScenario();
  page.document.getElementById("login-email").value = "";
  page.document.getElementById("login-password").value = "";
  await page.sandbox.handleLogin(submitEvent());
  check(page.requests.length === 0, "cloud: empty form does not call the API");
  check(page.keys.indexOf("login-error-failed") !== -1, "cloud: empty form names the failure key", page.keys.join(","));
  check(page.document.getElementById("login-error").style.display === "block",
    "cloud: empty form shows the error box");

  /* A real tap with credentials must POST and navigate. */
  page = await cloudScenario({
    loginFetch: () => Promise.resolve(jsonResponse(200, {
      redirect: "https://demo.generalbots.org/suite/desktop.html",
    })),
  });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  await page.sandbox.handleLogin(submitEvent());
  const login = page.requests.find((request) => String(request.url).indexOf("/auth/login") !== -1);
  check(!!login, "cloud: tap reaches POST /auth/login");
  check(JSON.parse(login.init.body).email === "demo.user@example.org", "cloud: tap sends the typed email");
  check(page.navigations[0] === "https://demo.generalbots.org/suite/desktop.html",
    "cloud: a successful tap navigates to the workspace", page.navigations.join(","));

  /* A suspended request must time out, say so, and give the button back. */
  page = await cloudScenario({ loginFetch: (init) => hangingRequest(init), runTimersNow: true });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  const button = page.document.getElementById("login-btn");
  await page.sandbox.handleLogin(submitEvent());
  check(page.keys.indexOf("login-error-timeout") !== -1, "cloud: a hung request reports the timeout key", page.keys.join(","));
  check(page.document.getElementById("login-error").style.display === "block", "cloud: timeout is visible");
  check(button.disabled === false, "cloud: timeout re-enables the Sign In button");
  check(button.textContent !== "" && page.document.getElementById("login-error").textContent !== "",
    "cloud: timeout keeps both the label and the message");
  /* The next tap must work again. */
  await page.sandbox.handleLogin(submitEvent());
  check(page.requests.filter((request) => String(request.url).indexOf("/auth/login") !== -1).length === 2,
    "cloud: the tap after a timeout sends a new request");

  /* A double tap while the first request is pending must not duplicate it. */
  page = await cloudScenario({ loginFetch: (init) => hangingRequest(init) });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  const first = page.sandbox.handleLogin(submitEvent());
  const second = page.sandbox.handleLogin(submitEvent());
  check(page.requests.filter((request) => String(request.url).indexOf("/auth/login") !== -1).length === 1,
    "cloud: a double tap is coalesced into one request");
  page.emit("pageshow");
  check(page.document.getElementById("login-btn").disabled === false, "cloud: pageshow clears a stuck busy button");
  void first; void second;

  /* ── 4. suite login behaviour ─────────────────────────────────────── */
  /* The on-load autofocus is what raises the phone keyboard over the button. */
  page = await buildPage({ html: SUITE_HTML, script: SUITE_JS, coarse: true });
  check(page.document.activeElement !== page.document.getElementById("login-email"),
    "suite: a coarse pointer is not autofocused into the keyboard");
  page = await buildPage({ html: SUITE_HTML, script: SUITE_JS, coarse: false });
  check(page.document.activeElement === page.document.getElementById("login-email"),
    "suite: desktop keeps the email autofocus");

  /* Empty password is flagged, not silently dropped. */
  page = await buildPage({ html: SUITE_HTML, script: SUITE_JS });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "";
  page.document.getElementById("login-form").dispatchEvent(submitEvent());
  check(page.document.getElementById("login-password").classList.contains("gb-login-input-error"),
    "suite: an empty password is marked on the field");
  check(page.requests.filter((request) => String(request.url).indexOf("/auth/login") !== -1).length === 0,
    "suite: an empty password sends nothing");

  /* A real tap logs in and leaves for the target. */
  page = await buildPage({
    html: SUITE_HTML, script: SUITE_JS,
    loginFetch: () => Promise.resolve(jsonResponse(200, { access_token: "token", email: "demo.user@example.org" })),
  });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  page.document.getElementById("login-form").dispatchEvent(submitEvent());
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  check(page.navigations.indexOf("/suite/desktop.html") !== -1,
    "suite: a successful tap navigates to the workspace", page.navigations.join(","));

  /* A suspended request times out, shows the retry message, restores the button. */
  page = await buildPage({
    html: SUITE_HTML, script: SUITE_JS, runTimersNow: true,
    loginFetch: (init) => hangingRequest(init),
  });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  page.document.getElementById("login-form").dispatchEvent(submitEvent());
  await new Promise((resolve) => setImmediate(resolve));
  await new Promise((resolve) => setImmediate(resolve));
  const suiteButton = page.document.getElementById("login-btn");
  check(page.document.getElementById("login-error").style.display === "block",
    "suite: a hung request shows the server error");
  check(page.document.getElementById("login-error").textContent.length > 0,
    "suite: the hung request message is not empty");
  check(suiteButton.disabled === false, "suite: timeout re-enables the Sign In button");
  check(String(page.document.getElementById("loginBtnText").textContent).length > 0,
    "suite: timeout restores the button label");

  /* Double tap and bfcache restore. */
  page = await buildPage({ html: SUITE_HTML, script: SUITE_JS, loginFetch: (init) => hangingRequest(init) });
  page.document.getElementById("login-email").value = "demo.user@example.org";
  page.document.getElementById("login-password").value = "secret";
  const form = page.document.getElementById("login-form");
  form.dispatchEvent(submitEvent());
  form.dispatchEvent(submitEvent());
  check(page.requests.filter((request) => String(request.url).indexOf("/auth/login") !== -1).length === 1,
    "suite: a double tap is coalesced into one request");
  page.emit("pageshow");
  check(page.document.getElementById("login-btn").disabled === false, "suite: pageshow clears a stuck busy button");

  console.log("\n#4145 login mobile: " + passed + " passed, " + failed + " failed");
  clearTimeout(watchdog);
  process.exit(failed === 0 ? 0 : 1);
})().catch((error) => {
  console.error("FAIL harness: " + (error && error.stack ? error.stack : error));
  clearTimeout(watchdog);
  process.exit(1);
});
