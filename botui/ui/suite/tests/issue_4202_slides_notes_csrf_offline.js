#!/usr/bin/env node
"use strict";

/*
 * #4202 — offline regression for Slides delivery auth headers.
 *
 * Cookie-only sessions need the double-submit CSRF token on
 * POST /api/slides/slide/notes, otherwise production answers 403 and the
 * console falls back to "Speaker notes saved locally". Run with no server,
 * browser or cargo:
 *   node botui/ui/suite/tests/issue_4202_slides_notes_csrf_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const STATE = path.join(SUITE, "slides", "modules", "51_delivery_state.js");
const REHEARSAL = path.join(SUITE, "slides", "modules", "56_delivery_rehearsal.js");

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

function loadState(options) {
  const opts = options || {};
  const cookie = opts.cookie || "";
  const sandbox = {
    console: console,
    decodeURIComponent: decodeURIComponent,
    document: { cookie: cookie },
    window: {}
  };
  sandbox.window.window = sandbox.window;
  sandbox.window.document = sandbox.document;
  if (opts.shared) sandbox.window.GBShared = opts.shared;
  if (opts.sidebar) sandbox.window.GBSidebarConvos = opts.sidebar;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(STATE, "utf8"), sandbox, { filename: "51_delivery_state.js" });
  return sandbox.window.GBSlidesDelivery;
}

// 1. Cookie-only session: no auth helper, token comes from the cookie.
let D = loadState({ cookie: "theme=dark; csrf_token=tok%2B123; other=1" });
let headers = D.authHeaders(true);
check(headers["Content-Type"] === "application/json", "JSON content type is retained");
check(headers["X-CSRF-Token"] === "tok+123", "cookie CSRF token is decoded into X-CSRF-Token");

// 2. A helper that returns headers without CSRF must not hide the cookie token.
D = loadState({
  cookie: "csrf_token=cookie-token",
  shared: { auth: { headers: function (base) { return Object.assign({}, base, { Authorization: "Bearer x" }); } } }
});
headers = D.authHeaders(true);
check(headers.Authorization === "Bearer x", "shared auth headers are preserved");
check(headers["X-CSRF-Token"] === "cookie-token", "CSRF fallback works when shared auth omits it");

// 3. An explicit CSRF header supplied by a helper is never overwritten.
D = loadState({
  cookie: "csrf_token=cookie-token",
  shared: { auth: { headers: function (base) { return Object.assign({}, base, { "X-CSRF-Token": "helper-token" }); } } }
});
headers = D.authHeaders(true);
check(headers["X-CSRF-Token"] === "helper-token", "explicit helper CSRF token wins over cookie");

// 4. Sidebar helper path also gets the cookie fallback.
D = loadState({
  cookie: "csrf_token=sidebar-cookie",
  sidebar: { authHeaders: function () { return { "X-GB-User": "rodriguez" }; } }
});
headers = D.authHeaders(false);
check(headers["X-GB-User"] === "rodriguez", "sidebar auth headers are preserved");
check(headers["X-CSRF-Token"] === "sidebar-cookie", "sidebar path gets cookie CSRF fallback");
check(headers["Content-Type"] === undefined, "non-JSON request does not gain Content-Type");

// 5. No cookie, no helper: headers remain empty rather than throwing.
D = loadState({});
headers = D.authHeaders(true);
check(headers["Content-Type"] === "application/json", "json header still works without a cookie");
check(headers["X-CSRF-Token"] === undefined, "absent cookie adds no CSRF header");

// 6. Static contract: notes save uses the shared delivery headers.
const rehearsal = fs.readFileSync(REHEARSAL, "utf8");
check(
  rehearsal.indexOf('fetchFn("/api/slides/slide/notes"') !== -1 &&
    rehearsal.indexOf("D.authHeaders ? D.authHeaders(true)") !== -1,
  "speaker-notes POST uses GBSlidesDelivery.authHeaders(true)",
);

if (failures.length) {
  console.error("#4202 offline checks failed: " + failures.length + " (passed " + passed + ")");
  process.exit(1);
}
console.log("#4202 offline checks passed: " + passed);
