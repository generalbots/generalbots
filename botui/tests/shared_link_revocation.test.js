"use strict";
// #3571 — revocation must reach every open shared view.
// Run: node botui/tests/shared_link_revocation.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..");
const GUARD = path.join(ROOT, "ui", "suite", "js", "shared-link-guard.js");
const DOCS_VIEWER = path.join(ROOT, "ui", "suite", "docs", "shared-viewer.js");
const SLIDES_VIEWER = path.join(ROOT, "ui", "suite", "slides", "slides-shared.js");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function loadGuard(fetchImpl) {
  const listeners = { document: {}, window: {} };
  const document = {
    visibilityState: "visible",
    addEventListener(type, fn) {
      listeners.document[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.document[type];
    },
  };
  const window = {
    fetch: fetchImpl,
    addEventListener(type, fn) {
      listeners.window[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.window[type];
    },
  };
  window.document = document;
  const sandbox = { console: console, window, document };
  sandbox.window.window = window;
  vm.runInNewContext(read(GUARD), sandbox, { filename: GUARD });
  check(!!sandbox.window.GBSharedLink, "guard exports GBSharedLink");
  return { guard: sandbox.window.GBSharedLink, listeners, document, window };
}

function node() {
  return {
    hidden: false,
    child: { id: "body" },
    get firstChild() {
      return this.child;
    },
    removeChild() {
      this.child = null;
    },
  };
}

function response(status, body) {
  return {
    status: status,
    ok: status >= 200 && status < 300,
    json() {
      return Promise.resolve(body || {});
    },
  };
}

async function run() {
  // Token extraction is bounded to the link parameter.
  {
    const { guard } = loadGuard(() => Promise.resolve(response(200, {})));
    check(
      guard.tokenFromSearch("?link=abc123&x=1") === "abc123",
      "link token is extracted",
    );
    check(guard.tokenFromSearch("?x=1") === "", "missing token yields empty");
    check(
      guard.tokenFromSearch("?link=a%20b") === "a b",
      "token is percent-decoded",
    );
  }

  // A revoked link (401/403/404/410) clears the rendered body and never renders.
  for (const status of [401, 403, 404, 410]) {
    const target = node();
    let rendered = false;
    let revoked = false;
    const { guard } = loadGuard(() => Promise.resolve(response(status)));
    const ok = await guard.check({
      endpoint: "/api/docs/shared/",
      token: "revoked-token",
      onDocument: () => {
        rendered = true;
      },
      onRevoked: () => {
        revoked = true;
        guard.clear(target);
      },
    });
    check(ok === false, "status " + status + " is not a live link");
    check(revoked === true, "status " + status + " reports revocation");
    check(rendered === false, "status " + status + " never renders content");
    check(target.hidden === true && target.firstChild === null,
      "status " + status + " clears the visible body");
  }

  // A successful revalidation can refresh the body.
  {
    let body = null;
    const { guard } = loadGuard(() =>
      Promise.resolve(response(200, { content: "<p>ok</p>" })),
    );
    const ok = await guard.check({
      endpoint: "/api/docs/shared/",
      token: "live",
      onDocument: (doc) => {
        body = doc;
      },
    });
    check(ok === true, "a live link revalidates");
    check(body && body.content === "<p>ok</p>", "fresh body is delivered");
  }

  // Watch revalidates on focus/visibility and de-duplicates in-flight checks.
  {
    let calls = 0;
    let revoke = null;
    const { guard, listeners, document } = loadGuard(() => {
      calls++;
      return Promise.resolve(response(404));
    });
    guard.watch({
      endpoint: "/api/slides/shared/",
      token: "tok",
      onRevoked: () => {
        revoke = "yes";
      },
    });
    listeners.window.focus();
    listeners.window.focus();
    check(calls === 1, "one in-flight revalidation per moment");
    await Promise.resolve();
    await Promise.resolve();
    check(revoke === "yes", "focus-triggered revocation is reported");
    document.visibilityState = "hidden";
    listeners.document.visibilitychange();
    await Promise.resolve();
    check(calls === 1, "hidden tab does not revalidate");
    document.visibilityState = "visible";
    listeners.document.visibilitychange();
    await Promise.resolve();
    await Promise.resolve();
    check(calls === 2, "visible tab revalidates again");
  }

  // Both reader pages use the shared guard and clear on error.
  const docs = read(DOCS_VIEWER);
  const slides = read(SLIDES_VIEWER);
  check(docs.indexOf("GBSharedLink.watch") !== -1, "docs viewer revalidates");
  check(slides.indexOf("GBSharedLink.watch") !== -1, "slides viewer revalidates");
  check(/function showError[\s\S]*?article\.innerHTML = ""/.test(docs),
    "docs error path clears the article");
  check(/function showError[\s\S]*?deck\.innerHTML = ""/.test(slides),
    "slides error path clears the deck");
  check(read(path.join(ROOT, "ui", "suite", "docs", "shared.html"))
    .indexOf("shared-link-guard.js") !== -1, "docs page loads the guard");
  check(read(path.join(ROOT, "ui", "suite", "slides", "shared.html"))
    .indexOf("shared-link-guard.js") !== -1, "slides page loads the guard");

  console.log(
    "shared_link_revocation: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
  );
  process.exit(failed === 0 ? 0 : 1);
}

run();
