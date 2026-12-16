#!/usr/bin/env node
"use strict";
/*
 * #3655 — app-owned credential plumbing is replaced by the shared suite
 * session components.
 *
 * The window-manager registry joins each app by canonical ID; every app that
 * still owned a token reader was diverging from the shared GBSecurity /
 * GBSession contract. Docs, XRM, Slides, Calendar, Sheet, Mail, Drive and
 * Tasks moved first. This guard pins the next family (Automations, Canvas,
 * Integrations, Lists, Memory, Sticky Notes, Photos, Terminal, Translation and
 * the related-links surface) and fails when a new app-local token reader
 * appears.
 *
 * Offline only: source inspection. No server, browser, network or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3655_shared_session_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const REGISTRY = path.join(SUITE, "js/window-manager/01_registry.js");
const INFRASTRUCTURE = path.join(ROOT, "scripts/check_suite_infrastructure.py");

const TOKEN_KEYS =
  "(?:gb-access-token|gb-ws-token|management_token|token|id_token|gb_token)";
const LOCAL_TOKEN_READ = new RegExp(
  "(?:localStorage|sessionStorage)\\s*\\.\\s*getItem\\s*\\(\\s*['\"]" +
    TOKEN_KEYS +
    "['\"]",
  "g"
);

/* Independent copy of the shared components every migrated app must call.
 * A silent edit to one app file must fail here, not agree with itself. */
const APPS = {
  approvals: {
    files: ["approvals/modules/02_api.js"],
    shared: ["buildAuthHeaders"]
  },
  assistant: {
    files: ["assistant/modules/01_state.js"],
    shared: ["GBSecurity.getToken"]
  },
  banking: {
    files: ["banking/modules/01_core.js"],
    shared: ["GBSecurity.getToken"]
  },
  automations: {
    files: [
      "automations/automations-state.js",
      "automations/automations-render.js"
    ],
    shared: ["buildAuthHeaders", "GBSession.fetch", "GBSecurity.getToken"]
  },
  browser: {
    files: [
      "browser/browser-nav.js",
      "browser/vm-tabs.js"
    ],
    shared: ["buildAuthHeaders", "GBSecurity.getToken"]
  },
  canvas: {
    files: [
      "canvas/modules/02_canvas_render.js",
      "canvas/modules/04_canvas_export_api.js",
      "canvas/modules/05_project_draw.js",
      "canvas/modules/06_drive_draw.js"
    ],
    shared: ["buildAuthHeaders"]
  },
  events: {
    files: ["events/00_api.js"],
    shared: ["buildAuthHeaders", "GBSecurity.getToken"]
  },
  goals: {
    files: [
      "goals/goals-inline.js",
      "goals/modules/10_goal_picker_model.js",
      "goals/modules/15_autotask_wizard.js"
    ],
    shared: ["buildAuthHeaders", "GBShared.auth.headers"]
  },
  hr: {
    files: ["hr/modules/01_state_utils.js"],
    shared: ["GBSecurity.buildAuthHeaders", "GBSecurity.getToken"]
  },
  integrations: {
    files: [
      "integrations/modules/01_state.js",
      "integrations/modules/05b_runner_execute.js"
    ],
    shared: ["buildAuthHeaders", "GBSecurity.getToken", "authHeaders"]
  },
  links: {
    files: ["links/links.js"],
    shared: ["buildAuthHeaders"]
  },
  lists: {
    files: ["lists/modules/04_preview.js"],
    shared: ["buildAuthHeaders"]
  },
  memory: {
    files: ["memory/memory-state.js"],
    shared: ["buildAuthHeaders", "GBSession.fetch"]
  },
  migration: {
    files: [
      "migration/modules/02_api.js",
      "migration/modules/07c_exec_stream.js"
    ],
    shared: ["buildAuthHeaders"]
  },
  notes: {
    files: ["notes/notes.js"],
    shared: ["buildAuthHeaders"]
  },
  people: {
    files: [
      "people/modules/people-state/01_state_helpers.js",
      "people/modules/people-state/02b_contact_profile.js"
    ],
    shared: ["GBSecurity.buildAuthHeaders", "GBSession.isAuthenticated"]
  },
  photos: {
    files: ["photos/photos.js", "photos/modules/03_email.js"],
    shared: ["buildAuthHeaders"]
  },
  plan: {
    files: ["plan/modules/01_state_helpers.js"],
    shared: ["GBSecurity.buildAuthHeaders", "GBSecurity.getToken"]
  },
  pos: {
    files: ["pos/pos.js"],
    shared: ["GBSecurity.getToken"]
  },
  settings: {
    files: [
      "settings/settings-on-device-ai.js",
      "settings/settings-memory.js",
      "settings/settings-shared-links.js",
      "settings/settings-ledger.js",
      "settings/settings-vibe-slots.js",
      "settings/settings-ai-accounts.js",
      "settings/nav-registry.js",
      "settings/settings-preferences.js",
      "settings/settings-model.js",
      "settings/main/01_state.js",
      "settings/index-standalone-bootstrap.js",
      "settings/settings-instructions.js",
      "settings/settings-mcp.js",
      "settings/settings-ai-agent-models.js",
      "settings/settings-actions.js",
      "settings/settings-os.js",
      "settings/settings-limits.js",
      "settings/settings-vibe-limits.js",
      "settings/settings-sandbox-backends.js",
      "settings/settings-workspace-card.js",
      "settings/settings-network.js",
      "settings/settings-local-engine.js",
      "settings/settings-model-tuning.js",
      "settings/settings-skills.js",
      "js/display-controls.js",
      "js/os-update.js",
      "js/peripherals.js",
      "js/power-firmware.js",
      "js/session-status.js",
      "js/sound-controls.js",
      "js/time-controls.js",
      "js/weba-builder.js",
      "js/wifi-controls.js"
    ],
    shared: ["GBSecurity.getToken", "GBSecurity.buildAuthHeaders", "buildAuthHeaders"]
  },
  terminal: {
    files: [
      "js/terminal-session.js",
      "terminal/modules/01_vm_picker.js",
      "terminal/modules/02_terminal_tabs.js"
    ],
    shared: ["buildAuthHeaders", "GBSession.fetch"]
  },
  translation: {
    files: ["translation/modules/02_api.js"],
    shared: ["buildAuthHeaders"]
  }
};

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + name);
  } catch (error) {
    failed += 1;
    console.error("FAIL " + name + " — " + (error && error.message ? error.message : error));
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function readRoot(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function lineCount(text) {
  return text.split(/\r?\n/).length;
}

function registryIds() {
  const source = readSuite("js/window-manager/01_registry.js");
  const start = source.indexOf("const APPS_REGISTRY = [");
  const end = source.indexOf("];", start);
  assert(start >= 0 && end > start, "APPS_REGISTRY literal not found");
  const ids = [];
  const entry = /\{ id: "([^"]+)"/g;
  let match = null;
  while ((match = entry.exec(source.slice(start, end))) !== null) ids.push(match[1]);
  return ids;
}

test("the guard still recognises an app-local token lookup", function () {
  assert(LOCAL_TOKEN_READ.test('localStorage.getItem("gb-access-token")'));
  LOCAL_TOKEN_READ.lastIndex = 0;
  assert(LOCAL_TOKEN_READ.test("sessionStorage.getItem('management_token')"));
  LOCAL_TOKEN_READ.lastIndex = 0;
  assert(!LOCAL_TOKEN_READ.test('localStorage.getItem("gb-sticky-notes")'));
});

test("the window-manager registry still exposes the 71 canonical entries", function () {
  const ids = registryIds();
  const unique = new Set(ids);
  assert(ids.length === 71, "expected 71 registry apps, found " + ids.length);
  assert(unique.size === ids.length, "registry has duplicate ids");
  ["automations", "canvas", "integrations", "lists", "memory", "notes",
    "photos", "terminal", "translation"].forEach(function (id) {
    assert(unique.has(id), "registry lost " + id);
  });
});

test("every migrated app delegates to a shared GB component", function () {
  Object.keys(APPS).forEach(function (app) {
    const spec = APPS[app];
    spec.files.forEach(function (rel) {
      const source = readSuite(rel);
      const hits = source.match(LOCAL_TOKEN_READ) || [];
      LOCAL_TOKEN_READ.lastIndex = 0;
      assert(hits.length === 0, app + " still reads token storage in " + rel + ": " + hits.join(", "));
      assert(
        spec.shared.some(function (marker) { return source.indexOf(marker) !== -1; }),
        app + " " + rel + " does not call " + spec.shared.join(" or ")
      );
    });
  });
});

test("the #3655 regression stays inside the 450-line limit", function () {
  const lines = lineCount(fs.readFileSync(__filename, "utf8"));
  assert(lines <= 450, "issue_3655 regression has " + lines + " lines");
});

test("integrations no longer parses a second CSRF credential path", function () {
  const source = readSuite("integrations/modules/01_state.js");
  assert(source.indexOf("security.buildAuthHeaders") !== -1,
    "integrations authHeaders does not delegate to GBSecurity");
  assert(source.indexOf("csrf_token=") === -1,
    "integrations still parses the csrf cookie itself");
  assert(source.indexOf("management_token") === -1,
    "integrations still knows the legacy management token key");
  assert(source.indexOf("namespace.hasSession") !== -1,
    "integrations lost the cookie-session retry predicate");
});

test("terminal requests and WebSocket setup use the shared session", function () {
  const picker = readSuite("terminal/modules/01_vm_picker.js");
  const tabs = readSuite("terminal/modules/02_terminal_tabs.js");
  assert(picker.indexOf("GBSession.fetch") !== -1,
    "terminal VM lookups bypass GBSession.fetch");
  assert(tabs.indexOf("terminalAuthHeaders") !== -1,
    "terminal create/kill requests lost the shared header builder");
  assert(tabs.indexOf("localStorage.getItem('token')") === -1,
    "terminal still reads the legacy localStorage token");
});

test("the shared components keep the credential and CSRF contract", function () {
  const tokens = readSuite("js/security-bootstrap/01_tokens.js");
  assert(tokens.indexOf("buildAuthHeaders: function") !== -1,
    "GBSecurity.buildAuthHeaders is missing");
  assert(tokens.indexOf("getToken: function") !== -1,
    "GBSecurity.getToken is missing");
  assert(tokens.indexOf("getCsrfToken: function") !== -1,
    "GBSecurity.getCsrfToken is missing");
  assert(tokens.indexOf("fetch: function (input, init)") !== -1,
    "GBSession.fetch is missing");
  const storage = readSuite("js/security-bootstrap/01a_token_storage.js");
  assert(storage.indexOf("gb-access-token") !== -1,
    "the shared storage resolver lost the access-token key");
});

test("the shared send-email action asks GBSecurity for its headers", function () {
  const source = readSuite("js/gb-send-email.js");
  assert(source.indexOf("GBSecurity.buildAuthHeaders") !== -1,
    "GBSendEmail still resolves credentials on its own");
  assert(source.indexOf("GBSession.headers") === -1,
    "GBSendEmail calls the removed GBSession.headers facade");
});

test("the coverage guard includes every migrated app and keeps the scan pattern", function () {
  const source = readRoot("scripts/check_suite_infrastructure.py");
  const tuple = /REFERENCE_APPS = \(([\s\S]*?)\n\)/.exec(source);
  assert(tuple, "REFERENCE_APPS tuple not found");
  const guarded = new Set(Array.from(tuple[1].matchAll(/"([^"]+)"/g), function (m) { return m[1]; }));
  Object.keys(APPS).forEach(function (app) {
    assert(guarded.has(app), "check_suite_infrastructure.py does not guard " + app);
  });
  ["gb-access-token", "gb-ws-token", "management_token", "token", "id_token", "gb_token"]
    .forEach(function (key) {
      assert(source.indexOf(key) !== -1, "coverage guard lost the " + key + " key");
    });
});

test("the coverage inventory joins all 71 registry ids by canonical ID", function () {
  const source = readRoot("scripts/check_suite_infrastructure.py");
  assert(source.indexOf("if ids != set(client):") !== -1,
    "inventory no longer validates the static registry join");
  assert(source.indexOf("client.keys() | server.keys() | deployed.keys()") !== -1,
    "inventory no longer joins client, server and deployed catalogs");
});

test("the reviewed exception list is the only place a new lookup may remain", function () {
  const source = readRoot("scripts/check_suite_infrastructure.py");
  const block = /SHARED_SESSION_EXCEPTIONS = \{([\s\S]*?)\n\}/.exec(source);
  assert(block, "SHARED_SESSION_EXCEPTIONS is missing");
  const exceptions = new Set(Array.from(block[1].matchAll(/"([^"]+)"\s*:/g), function (m) { return m[1]; }));
  assert(exceptions.has("chat"), "chat must stay an explicit remaining lane");
  assert(!exceptions.has("settings"), "settings is migrated and must not be an exception");
  Object.keys(APPS).forEach(function (app) {
    assert(!exceptions.has(app), app + " is migrated and must not be an exception");
  });

  function walkJs(dir) {
    if (!fs.existsSync(dir)) return [];
    const found = [];
    fs.readdirSync(dir, { withFileTypes: true }).forEach(function (entry) {
      if (entry.name === "vendor" || entry.name === "tests") return;
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) found.push.apply(found, walkJs(full));
      else if (entry.name.endsWith(".js")) found.push(full);
    });
    return found;
  }

  const offenders = new Set();
  registryIds().forEach(function (app) {
    walkJs(path.join(SUITE, app)).forEach(function (file) {
      const hits = fs.readFileSync(file, "utf8").match(LOCAL_TOKEN_READ) || [];
      LOCAL_TOKEN_READ.lastIndex = 0;
      if (hits.length) offenders.add(app);
    });
  });
  offenders.forEach(function (app) {
    assert(exceptions.has(app), "new app-owned credential lookup in " + app);
  });
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
