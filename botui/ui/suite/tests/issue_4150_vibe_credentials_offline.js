#!/usr/bin/env node
"use strict";

/*
 * #4150 — Vibe must not own a credential resolver.
 *
 * Before, Vibe modules resolved bearer tokens themselves: vibe-helpers.js read
 * `token`/`id_token`/`gb-access-token`/`management_token` from Web Storage and
 * parsed a `?token=` deep link, and js/vibe-mcp.js rebuilt
 * `Authorization: Bearer <gb-access-token>` on its own. The suite keeps the
 * single shared resolver (#3670); Vibe requests must ride the HttpOnly session
 * cookie through GBSession.fetchCookie, which owns same-origin enforcement and
 * the CSRF header.
 *
 * This regression does two things offline:
 *   1. static scan — no Vibe file reads a credential key, resolves a URL token
 *      value or builds an Authorization header;
 *   2. runtime boot with a recording transport and sentinel secrets — the
 *      scrub removes the URL credential, Vibe never forwards the sentinel from
 *      storage, the MCP panel uses the cookie transport, and a 401 stays a
 *      typed error with exactly one attempt.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_4150_vibe_credentials_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const VIBE_DIR = path.join(SUITE, "vibe");
const HELPERS = path.join(VIBE_DIR, "vibe-helpers.js");
const MCP = path.join(SUITE, "js", "vibe-mcp.js");
const API_HELPERS = path.join(VIBE_DIR, "agents", "01_api_helpers.js");
const SENTINEL = "issue4150-sentinel-must-not-leave-the-page";

const AUTH_KEY =
  "(?:gb-access-token|gb-ws-token|gb-refresh-token|management_token|id_token|gb_token|access_token|token)";
const STORAGE_READ = new RegExp(
  "(?:local|session)Storage\\s*\\.\\s*getItem\\s*\\(\\s*[\"']" + AUTH_KEY + "[\"']",
);
const URL_VALUE_READ = new RegExp("\\.get\\(\\s*[\"']" + AUTH_KEY + "[\"']\\s*\\)");
const AUTH_HEADER = /["']Authorization["']\s*[:=]|Bearer\s+["'`]/;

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

function read(abs) {
  return fs.readFileSync(abs, "utf8");
}

/* Comments legitimately explain that no token is appended; only executable
 * code is scanned. */
function code(abs) {
  return read(abs)
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

function walk(dir, accept) {
  const found = [];
  fs.readdirSync(dir, { withFileTypes: true }).forEach(function (entry) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "vendor" || entry.name === "tests") return;
      walk(full, accept).forEach(function (child) {
        found.push(child);
      });
    } else if (accept(entry.name)) {
      found.push(full);
    }
  });
  return found;
}

// --- 1. static scan -------------------------------------------------------

const scanned = []
  .concat(walk(VIBE_DIR, (name) => name.endsWith(".js") || name.endsWith(".html")))
  .concat(walk(path.join(SUITE, "js"), (name) => /^vibe-.*\.js$/.test(name)))
  .concat(walk(path.join(SUITE, "partials"), (name) => /^vibe.*\.html$/.test(name)));

check(scanned.length >= 30, "#4150 the scan covers the Vibe app modules");
check(scanned.indexOf(HELPERS) !== -1, "#4150 vibe-helpers.js is scanned");
check(scanned.indexOf(MCP) !== -1, "#4150 js/vibe-mcp.js is scanned");

// The detector must catch the exact shape of a credential resolver, otherwise
// the scan below could pass vacuously.
check(
  STORAGE_READ.test('localStorage.getItem("gb-access-token")'),
  "#4150 the scan recognises a storage credential read",
);
check(
  URL_VALUE_READ.test('params.get("token")'),
  "#4150 the scan recognises a URL credential read",
);
check(
  AUTH_HEADER.test('headers["Authorization"] = "Bearer " + token'),
  "#4150 the scan recognises an Authorization header",
);

scanned.forEach(function (abs) {
  const rel = path.relative(SUITE, abs);
  const text = code(abs);
  check(!STORAGE_READ.test(text), "#4150 " + rel + " reads no credential key from storage");
  check(!URL_VALUE_READ.test(text), "#4150 " + rel + " resolves no URL credential value");
  check(!AUTH_HEADER.test(text), "#4150 " + rel + " builds no Authorization header");
  check(
    !/(?:document\.cookie)/.test(text),
    "#4150 " + rel + " reads no credential cookie from JavaScript",
  );
  check(!/[?&](?:token|access_token|id_token|management_token)=/.test(text), "#4150 " + rel + " appends no URL credential");
});

const helpersText = code(HELPERS);
check(/GBSession/.test(helpersText), "#4150 vibe-helpers delegates to the shared session facade");
check(/fetchCookie/.test(helpersText), "#4150 vibe-helpers uses the cookie transport");
check(!/(?:local|session)Storage|getToken\s*\(/.test(helpersText), "#4150 vibe-helpers touches no token store");

const mcpText = code(MCP);
check(/fetchCookie/.test(mcpText), "#4150 the MCP panel uses the cookie transport");
check(!/gb-access-token|management_token|id_token/.test(mcpText), "#4150 the MCP panel names no legacy key");

["token", "access_token", "id_token", "management_token", "gb_token", "gb-access-token"].forEach(
  function (name) {
    check(
      helpersText.indexOf('"' + name + '"') !== -1,
      "#4150 the URL scrub rejects the obsolete " + name + " parameter",
    );
  },
);

// --- 2. runtime boot ------------------------------------------------------

function memoryStorage(initial) {
  const map = new Map(Object.entries(initial || {}));
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key),
    key: (index) => Array.from(map.keys())[index] || null,
    get length() {
      return map.size;
    },
  };
}

function elementStub() {
  const el = { id: "mcpServerList", _html: "" };
  Object.defineProperty(el, "innerHTML", {
    get: () => el._html,
    set: (value) => {
      el._html = String(value);
    },
  });
  return el;
}

function jsonResponse(body, ok) {
  return {
    ok: ok !== false,
    status: ok === false ? 401 : 200,
    headers: { get: () => "application/json" },
    json: function () {
      return Promise.resolve(body);
    },
  };
}

function boot(options) {
  const opts = options || {};
  const calls = [];
  const rawCalls = [];
  const replaced = [];
  const responses = opts.responses || {};
  const session =
    opts.session === false
      ? null
      : {
          fetchCookie: function (requestPath, init) {
            calls.push({ path: String(requestPath), options: init || {} });
            const hit = responses[String(requestPath)];
            return Promise.resolve(hit || jsonResponse({ success: true, data: [] }));
          },
        };
  const sandbox = {
    console: { log() {}, error() {}, warn() {} },
    Promise: Promise,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    Date: Date,
    Math: Math,
    JSON: JSON,
    URL: URL,
    URLSearchParams: URLSearchParams,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    fetch: function (requestPath, init) {
      rawCalls.push({ path: String(requestPath), options: init || {} });
      return Promise.resolve(jsonResponse({ success: true, data: [] }));
    },
    history: {
      state: null,
      replaceState: function (state, title, href) {
        replaced.push(String(href));
      },
    },
    location: { href: opts.url || "https://suite.test/suite/desktop.html" },
    gbLog: { warn: function (message) { replaced.push("WARN:" + message); } },
    localStorage: memoryStorage(opts.local),
    sessionStorage: memoryStorage(opts.sessionStore),
    document: {
      readyState: "loading",
      getElementById: (id) => (id === "mcpServerList" ? elementStub() : null),
      createElement: () => ({ textContent: "", innerHTML: "" }),
      addEventListener: () => {},
    },
  };
  sandbox.window = sandbox;
  if (session) sandbox.GBSession = session;
  if (opts.csrf) sandbox.GBSecurity = { getCsrfToken: () => opts.csrf };
  vm.createContext(sandbox);
  vm.runInContext(read(HELPERS), sandbox, { filename: "vibe-helpers.js" });
  return { sandbox: sandbox, calls: calls, rawCalls: rawCalls, replaced: replaced };
}

function legacyStores() {
  const seeded = {
    "gb-access-token": SENTINEL,
    "gb-ws-token": SENTINEL,
    management_token: SENTINEL,
    token: SENTINEL,
    id_token: SENTINEL,
    gb_token: SENTINEL,
  };
  return { local: Object.assign({}, seeded), sessionStore: Object.assign({}, seeded) };
}

async function run() {
  const scrubbed = boot({
    url:
      "https://suite.test/suite/desktop.html?project=alpha&token=" +
      SENTINEL +
      "&management_token=" +
      SENTINEL,
  });
  check(scrubbed.replaced.length === 1, "#4150 a credential URL is replaced once at boot");
  check(
    scrubbed.replaced.join(" ").indexOf(SENTINEL) === -1,
    "#4150 the URL scrub never leaves the sentinel in history",
  );
  check(
    scrubbed.replaced[0] === "/suite/desktop.html?project=alpha",
    "#4150 the scrub keeps non-credential parameters",
  );
  check(scrubbed.calls.length === 0, "#4150 booting Vibe sends no request");

  const hashToken = boot({
    url: "https://suite.test/suite/agents.html#token=" + SENTINEL + "&project=beta",
  });
  check(
    !hashToken.replaced.join(" ").includes(SENTINEL),
    "#4150 a credential in the hash is removed too",
  );
  check(
    /project=beta/.test(hashToken.replaced.join(" ")),
    "#4150 the hash scrub keeps the project parameter",
  );

  const sentinels = legacyStores();
  const transport = boot({ local: sentinels.local, sessionStore: sentinels.sessionStore });
  const listed = await transport.sandbox.vibeAuthFetch("/api/vibe/projects", { method: "GET" });
  check(listed && listed.ok === true, "#4150 a cookie session can list projects");
  check(transport.calls.length === 1, "#4150 project listing uses exactly one transport call");
  check(transport.calls[0].path === "/api/vibe/projects", "#4150 the request path is unchanged");
  check(transport.rawCalls.length === 0, "#4150 Vibe never falls back to raw fetch");
  const forwarded = JSON.stringify(transport.calls[0].options || {});
  check(!forwarded.includes(SENTINEL), "#4150 no legacy storage sentinel is forwarded");
  check(!/Authorization|Bearer/.test(forwarded), "#4150 Vibe adds no Authorization header");

  const noTransport = boot({ session: false });
  let rejected = null;
  try {
    await noTransport.sandbox.vibeAuthFetch("/api/vibe/projects");
  } catch (error) {
    rejected = error;
  }
  check(
    rejected && /session transport is unavailable/.test(String(rejected.message)),
    "#4150 a missing cookie transport is a typed error",
  );
  check(noTransport.rawCalls.length === 0, "#4150 a missing transport never falls back to storage");

  const mcp = boot({
    local: sentinels.local,
    sessionStore: sentinels.sessionStore,
    responses: {
      "/api/sources/mcp": jsonResponse({ success: true, data: [] }),
      "/api/sources/mcp/alpha/disable": jsonResponse({ success: true }),
    },
  });
  vm.runInContext(read(MCP), mcp.sandbox, { filename: "vibe-mcp.js" });
  await mcp.sandbox.vibeMcp.refreshServers();
  check(mcp.calls.length === 1 && mcp.calls[0].path === "/api/sources/mcp", "#4150 the MCP list uses the transport");
  check(
    !JSON.stringify(mcp.calls[0].options || {}).includes(SENTINEL),
    "#4150 the MCP list forwards no legacy sentinel",
  );
  check(
    !/Authorization|Bearer/.test(JSON.stringify(mcp.calls[0].options || {})),
    "#4150 the MCP list builds no Authorization header",
  );
  await mcp.sandbox.vibeMcp.toggleServer("alpha", false);
  const toggle = mcp.calls.filter((call) => call.path.indexOf("/disable") !== -1)[0];
  check(!!toggle && toggle.options.method === "POST", "#4150 the MCP toggle is a POST through the transport");
  check(
    !JSON.stringify(toggle && toggle.options).includes(SENTINEL),
    "#4150 the MCP toggle forwards no legacy sentinel",
  );

  const fallback = boot({ session: false, csrf: "csrf-sentinel", local: sentinels.local });
  vm.runInContext(read(MCP), fallback.sandbox, { filename: "vibe-mcp.js" });
  await fallback.sandbox.vibeMcp.refreshServers();
  check(fallback.rawCalls.length === 1, "#4150 the MCP panel has one fallback transport");
  check(
    fallback.rawCalls[0].options.credentials === "same-origin",
    "#4150 the MCP fallback sends cookies same-origin",
  );
  check(
    fallback.rawCalls[0].options.headers["X-CSRF-Token"] === "csrf-sentinel",
    "#4150 the MCP fallback carries the CSRF header",
  );
  const rawForwarded = JSON.stringify(fallback.rawCalls[0].options);
  check(!rawForwarded.includes(SENTINEL), "#4150 the MCP fallback forwards no legacy sentinel");
  check(!/Authorization|Bearer/.test(rawForwarded), "#4150 the MCP fallback builds no Authorization header");

  const denied = boot({
    responses: { "/api/vibe/projects": jsonResponse({ error: "Sign in required" }, false) },
  });
  vm.runInContext(read(API_HELPERS), denied.sandbox, { filename: "01_api_helpers.js" });
  const failure = await denied.sandbox.vibeApi("/api/vibe/projects");
  check(failure.success === false, "#4150 a denied session is reported as a failure");
  check(failure.http_status === 401 && failure.auth_required === true, "#4150 a denied session keeps its 401 type");
  check(denied.calls.length === 1, "#4150 a denied session is attempted once, never retried");
  check(
    denied.sandbox.vibeProjectsResult(failure).state === "auth",
    "#4150 a denied project list renders the sign-in state",
  );
}

run()
  .then(function () {
    if (failures.length > 0) {
      console.error(failures.length + " issue 4150 Vibe guard(s) failed");
      process.exit(1);
    }
    console.log("all issue 4150 Vibe credential guards passed (" + passed + " checks)");
  })
  .catch(function (error) {
    console.error("issue 4150 harness failed: " + (error && error.stack ? error.stack : error));
    process.exit(1);
  });
