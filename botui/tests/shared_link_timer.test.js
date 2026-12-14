"use strict";
// #3571 — an idle but visible shared view must revalidate on a bounded timer.
// Run: node botui/tests/shared_link_timer.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..");
const GUARD = path.join(ROOT, "ui", "suite", "js", "shared-link-guard.js");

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

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

function loadGuard(fetchImpl) {
  const listeners = { document: {}, window: {} };
  const timers = { next: 1, intervals: [], cleared: [] };
  const document = {
    visibilityState: "visible",
    hidden: false,
    addEventListener(type, fn) {
      listeners.document[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.document[type];
    },
  };
  const window = {
    fetch: fetchImpl,
    setInterval(fn, ms) {
      const id = timers.next++;
      timers.intervals.push({ id, fn, ms });
      return id;
    },
    clearInterval(id) {
      timers.cleared.push(id);
      timers.intervals = timers.intervals.filter((entry) => entry.id !== id);
    },
    addEventListener(type, fn) {
      listeners.window[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.window[type];
    },
  };
  window.document = document;
  const sandbox = { console: console, window, document };
  vm.runInNewContext(fs.readFileSync(GUARD, "utf8"), sandbox, { filename: GUARD });
  check(!!sandbox.window.GBSharedLink, "guard exports GBSharedLink");
  return { guard: sandbox.window.GBSharedLink, listeners, document, window, timers };
}

function tick(timers) {
  timers.intervals.slice().forEach((entry) => entry.fn());
}

function cachedNode() {
  return {
    hidden: false,
    child: { id: "cached-body" },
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
  // A visible idle tab is revalidated by the bounded interval.
  {
    let calls = 0;
    const { guard, timers } = loadGuard(() => {
      calls++;
      return Promise.resolve(response(200, {}));
    });
    check(
      guard.REVALIDATE_INTERVAL_MS === 60000,
      "default propagation interval is bounded at 60s",
    );
    guard.watch({ endpoint: "/api/docs/shared/", token: "tok" });
    check(timers.intervals.length === 1, "watch starts one interval while visible");
    check(
      timers.intervals[0].ms === guard.REVALIDATE_INTERVAL_MS,
      "the interval uses the bounded constant",
    );
    tick(timers);
    await flush();
    check(calls === 1, "an idle visible tab revalidates on the interval");
    tick(timers);
    await flush();
    check(calls === 2, "the interval keeps revalidating while idle");
  }

  // A per-view override is honoured without changing the default.
  {
    const { guard, timers } = loadGuard(() => Promise.resolve(response(200, {})));
    guard.watch({ endpoint: "/api/slides/shared/", token: "tok", intervalMs: 5000 });
    check(
      timers.intervals.length === 1 && timers.intervals[0].ms === 5000,
      "watch accepts a per-view interval",
    );
  }

  // Hidden tabs suspend the timer; visibility resumes it.
  {
    let calls = 0;
    const { guard, listeners, document, timers } = loadGuard(() => {
      calls++;
      return Promise.resolve(response(200, {}));
    });
    guard.watch({ endpoint: "/api/docs/shared/", token: "tok", intervalMs: 5000 });
    document.visibilityState = "hidden";
    document.hidden = true;
    listeners.document.visibilitychange();
    check(timers.intervals.length === 0, "hidden tab stops the interval");
    const hiddenCalls = calls;
    tick(timers);
    await flush();
    check(calls === hiddenCalls, "hidden idle tab does not revalidate");
    document.visibilityState = "visible";
    document.hidden = false;
    listeners.document.visibilitychange();
    check(timers.intervals.length === 1, "visible tab restarts the interval");
    await flush();
    check(calls === hiddenCalls + 1, "visible tab revalidates immediately on return");
    tick(timers);
    await flush();
    check(calls === hiddenCalls + 2, "restored interval revalidates again");
  }

  // Unload clears the timer; pageshow restores it; unwatch removes everything.
  {
    const { guard, listeners, timers } = loadGuard(() =>
      Promise.resolve(response(200, {})),
    );
    const unwatch = guard.watch({ endpoint: "/api/docs/shared/", token: "tok" });
    check(timers.intervals.length === 1, "timer starts for a visible view");
    listeners.window.pagehide();
    check(timers.intervals.length === 0, "pagehide/unload clears the interval");
    listeners.window.pageshow();
    check(timers.intervals.length === 1, "pageshow resumes the interval");
    unwatch();
    check(timers.intervals.length === 0, "unwatch clears the interval");
    check(!listeners.document.visibilitychange, "unwatch removes visibilitychange");
    check(!listeners.window.focus, "unwatch removes focus");
    check(!listeners.window.pageshow, "unwatch removes pageshow");
    check(!listeners.window.pagehide, "unwatch removes pagehide");
    if (listeners.window.focus) listeners.window.focus();
    check(timers.intervals.length === 0, "no timer restarts after unwatch");
  }

  // The timer's own revalidation clears cached content on 401/403/410.
  for (const status of [401, 403, 410]) {
    const cached = cachedNode();
    let revokeStatus = 0;
    let calls = 0;
    const { guard, timers } = loadGuard(() => {
      calls++;
      return Promise.resolve(response(revokeStatus === 0 ? 200 : revokeStatus, {}));
    });
    guard.watch({
      endpoint: "/api/docs/shared/",
      token: "tok",
      intervalMs: 5000,
      onRevoked: function () {
        guard.clear(cached);
      },
    });
    tick(timers);
    await flush();
    check(calls === 1, "status " + status + " timer tick performs a live check");
    check(cached.firstChild !== null, "status " + status + " live check keeps content");
    revokeStatus = status;
    tick(timers);
    await flush();
    check(calls === 2, "status " + status + " timer tick revalidates the idle tab");
    check(
      cached.hidden === true && cached.firstChild === null,
      "status " + status + " revocation clears the cached body",
    );
  }

  // A live response leaves the rendered content in place.
  {
    const cached = cachedNode();
    let revoked = false;
    const { guard } = loadGuard(() =>
      Promise.resolve(response(200, { content: "still live" })),
    );
    const ok = await guard.check({
      endpoint: "/api/docs/shared/",
      token: "tok",
      onRevoked: function () {
        revoked = true;
        guard.clear(cached);
      },
    });
    check(ok === true, "a live link still revalidates");
    check(revoked === false, "a live link is not reported as revoked");
    check(cached.firstChild !== null, "a live link keeps the cached body");
  }

  console.log(
    "shared_link_timer: " + (failed === 0 ? "ALL PASS" : failed + " FAILED"),
  );
  process.exit(failed === 0 ? 0 : 1);
}

run();
