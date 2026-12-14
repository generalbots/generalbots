#!/usr/bin/env node
"use strict";

/*
 * #3434 — managed virtual desktops: a profile creates an Incus desktop, the
 * app polls real stages, auto-connects, and start/stop/reset/delete map to the
 * committed API.
 *
 * The Rust server cannot be built in this offline/Node harness, so this test
 * (a) executes the committed desktop client modules against a fake fetch/DOM
 * to prove the API contract and state machine the browser relies on, and
 * (b) pins the committed Rust profile→Incus mapping, route table, ownership
 * and cleanup paths by source contract. No host/port/password is sent for a
 * managed desktop.
 *
 * Run: node botui/ui/suite/tests/issue_3434_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}
function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}
function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

/* ── Minimal deterministic DOM ─────────────────────────────────────────── */
class Element {
  constructor(id) {
    this.id = id;
    this._html = "";
    this._text = "";
    this._hasHtml = false;
    this.attrs = {};
    this.listeners = {};
    this.checked = false;
    this.disabled = false;
    this.value = "";
    this.classList = {
      _set: new Set(),
      add(name) { this._set.add(name); },
      remove(name) { this._set.delete(name); },
      contains(name) { return this._set.has(name); },
      toggle(name, force) {
        const on = force === undefined ? !this._set.has(name) : !!force;
        if (on) this._set.add(name); else this._set.delete(name);
        return on;
      },
    };
  }
  set innerHTML(value) {
    this._html = String(value);
    this._hasHtml = true;
  }
  get innerHTML() {
    return this._hasHtml ? this._html : escapeHtml(this._text);
  }
  set textContent(value) {
    this._text = value == null ? "" : String(value);
  }
  get textContent() {
    return this._text;
  }
  setAttribute(name, value) { this.attrs[name] = String(value); }
  getAttribute(name) { return this.attrs[name]; }
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
  focus() { this.focused = true; }
  appendChild() {}
  remove() {}
  closest() { return null; }
  querySelector() { return null; }
  querySelectorAll() { return []; }
}

const elements = new Map();
function element(id) {
  if (!elements.has(id)) elements.set(id, new Element(id));
  return elements.get(id);
}
["managed-grid", "managed-quota", "managed-alert", "btn-new-desktop",
 "managed-auto-connect", "desktop-wizard-overlay", "desktop-name",
 "desktop-profile-grid", "desktop-wizard-note", "desktop-progress",
 "desktop-progress-steps", "btn-wizard-create", "btn-wizard-close",
 "btn-wizard-cancel", "toast-container", "desktop-custom", "desktop-cpu",
 "desktop-memory", "desktop-disk"].forEach(element);

let selectedProfile = "standard";
const document = {
  readyState: "complete",
  getElementById(id) { return elements.has(id) ? elements.get(id) : null; },
  addEventListener() {},
  createElement() { return new Element("created"); },
  querySelector(selector) {
    if (selector.indexOf("desktop-profile") !== -1) return { value: selectedProfile };
    return null;
  },
  querySelectorAll() { return []; },
};

/* ── Fake fetch with the committed managed API shape ───────────────────── */
const calls = [];
const storage = new Map();
const toasts = [];
const startCalls = [];
const timers = [];
const items = new Map();
let listStatus = 200;
let listItems = [];
let singleStatus = "queued";
let singleQueue = [];
let nextSession = "sess-1";

function reply(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status,
    json() { return Promise.resolve(body); },
  });
}
function ok(data, status) {
  return reply(status || 200, { success: true, data });
}
function desktop(overrides) {
  return Object.assign({
    id: "d1",
    name: "QA Box",
    profile: "standard",
    image: "gb-desktop-vnc",
    cpu: 2,
    memory_mb: 4096,
    disk_gb: 20,
    status: "queued",
    stage: "queued",
    error: null,
    ip: null,
    last_used_at: null,
  }, overrides || {});
}

function fakeFetch(url, options) {
  const method = (options && options.method) || "GET";
  calls.push({ url, method, body: options && options.body, credentials: options && options.credentials });
  if (url === "/api/desktop/managed/profiles") {
    return ok({
      profiles: [
        { id: "standard", cpu: 2, memory_mb: 4096, disk_gb: 20, label_key: "vdi-profile-standard" },
        { id: "power", cpu: 4, memory_mb: 8192, disk_gb: 40, label_key: "vdi-profile-power" },
        { id: "custom", cpu: 0, memory_mb: 0, disk_gb: 0, label_key: "vdi-profile-custom" },
      ],
      quota: 2,
      image: "gb-desktop-vnc",
      incus_available: true,
    });
  }
  if (url === "/api/desktop/managed" && method === "POST") {
    const payload = JSON.parse(options.body);
    const created = desktop({
      name: payload.name,
      profile: payload.profile,
      cpu: payload.cpu || 2,
      memory_mb: payload.memory_mb || 4096,
      disk_gb: payload.disk_gb || 20,
    });
    items.set(created.id, created);
    singleQueue = ["provisioning", "ready"];
    return ok(created, 202);
  }
  if (url === "/api/desktop/managed") {
    if (listStatus !== 200) return reply(listStatus, { success: false, error: "denied" });
    return ok({ items: listItems, quota: 2, incus_available: true });
  }
  const match = /^\/api\/desktop\/managed\/([^/]+)(?:\/(start|stop|reset|delete|connect))?$/.exec(url);
  if (match) {
    const id = match[1];
    const action = match[2];
    const current = items.get(id) || desktop({ id });
    if (!action) {
      if (singleQueue.length) current.status = singleQueue.shift();
      else if (singleStatus) current.status = singleStatus;
      if (current.status === "ready") { current.stage = "ready"; current.ip = "10.0.0.9"; }
      items.set(id, current);
      return ok(current);
    }
    if (action === "connect") {
      const session = nextSession;
      nextSession = "sess-2";
      return ok({ id: session, ws_path: "/api/desktop/ws/proxy/" + session });
    }
    if (action === "delete") {
      items.delete(id);
      return ok({ deleted: true });
    }
    const status = action === "stop" ? "stopped" : action === "reset" ? "provisioning" : "ready";
    current.status = status;
    current.stage = action === "reset" ? "resetting" : status;
    items.set(id, current);
    if (action === "reset") singleQueue = ["provisioning", "ready"];
    return ok(current);
  }
  return reply(404, { success: false, error: "not found" });
}

const window = {
  document,
  localStorage: {
    getItem(key) { return storage.has(key) ? storage.get(key) : null; },
    setItem(key, value) { storage.set(key, String(value)); },
    removeItem(key) { storage.delete(key); },
  },
  fetch: fakeFetch,
  setTimeout(fn) { timers.push(fn); return timers.length; },
  clearTimeout() {},
  addEventListener() {},
  dispatchEvent() {},
  CustomEvent: function CustomEvent() {},
};
window.window = window;
window.VDI = {
  toast(message, type) { toasts.push({ message, type }); },
  startSessionWithId(name, port, id, protocol) {
    startCalls.push({ name, port, id, protocol });
  },
};
window.GBAppLifecycle = { begin() {} };
const sandbox = window;
vm.createContext(sandbox);
vm.runInContext(read("botui/ui/suite/desktop/vdi-modules/04_managed.js"), sandbox,
  { filename: "04_managed.js" });
vm.runInContext(read("botui/ui/suite/desktop/vdi-modules/05_managed_wizard.js"), sandbox,
  { filename: "05_managed_wizard.js" });

async function pump() {
  for (let i = 0; i < 40; i += 1) {
    await flush();
    while (timers.length) {
      const fn = timers.shift();
      fn();
      await flush();
    }
  }
}
function callsTo(suffix, method) {
  return calls.filter((call) =>
    call.url === suffix && (!method || call.method === method));
}

async function main() {
  const VDI = window.VDI;

  /* ── Initial profile/list load: same-origin, no manual host ─────────── */
  await pump();
  check(calls.some((call) => call.url === "/api/desktop/managed/profiles"),
    "the app loads profiles from /api/desktop/managed/profiles");
  check(calls.some((call) => call.url === "/api/desktop/managed" && call.method === "GET"),
    "the app loads the managed desktop list");
  check(calls.every((call) => call.credentials === "same-origin"),
    "managed calls use same-origin credentials");
  check(VDI.Managed.state.profiles.length === 3 && VDI.Managed.state.quota === 2,
    "profiles and quota populate the app state");
  check(VDI.Managed.state.incusAvailable === true,
    "the app records Incus availability");

  /* ── The wizard renders profile choices and requires only a name ────── */
  VDI.Managed.openWizard();
  await pump();
  check(!element("desktop-wizard-overlay").classList.contains("hidden"),
    "New desktop opens the committed wizard overlay");
  const profileHtml = element("desktop-profile-grid").innerHTML;
  check(profileHtml.includes('name="desktop-profile"') &&
    profileHtml.includes('value="standard"') &&
    profileHtml.includes('value="power"') &&
    profileHtml.includes('value="custom"'),
    "the wizard offers standard, power and custom profiles");

  /* ── Create sends a profile, never host/port/password ──────────────── */
  element("desktop-name").value = "QA Box";
  selectedProfile = "standard";
  await VDI.ManagedWizard.submit();
  const createCall = callsTo("/api/desktop/managed", "POST")[0];
  check(!!createCall, "creating a desktop posts to /api/desktop/managed");
  const payload = JSON.parse(createCall.body);
  check(Object.keys(payload).sort().join(",") === "name,profile",
    "the create payload is name + profile only (no host, port or password)");
  check(payload.name === "QA Box" && payload.profile === "standard",
    "the wizard sends the chosen name and profile");

  /* ── Provisioning polls real stages, then auto-connects ────────────── */
  await pump();
  const singleGets = calls.filter((call) =>
    /^\/api\/desktop\/managed\/d1$/.test(call.url));
  check(singleGets.length >= 2,
    "the wizard polls the desktop until provisioning settles");
  check(items.get("d1").status === "ready",
    "the polled desktop reaches ready");
  check(toasts.some((entry) => /Desktop ready/.test(entry.message)),
    "the app reports the ready stage");
  const autoConnect = callsTo("/api/desktop/managed/d1/connect", "POST")[0];
  check(!!autoConnect, "a ready desktop auto-connects");
  check(startCalls.length === 1 &&
    startCalls[0].id === "sess-1" &&
    startCalls[0].port === 5900 &&
    startCalls[0].protocol === "vnc",
    "the viewer receives the server-issued session id over VNC");
  check(storage.get("vdi:last-desktop") === "d1",
    "the last desktop is remembered for reconnect after reload");

  /* ── Lifecycle endpoints map one-to-one ────────────────────────────── */
  await VDI.Managed.lifecycle("d1", "stop");
  check(!!callsTo("/api/desktop/managed/d1/stop", "POST")[0] &&
    VDI.Managed.state.items[0].status === "stopped",
    "stop posts to /managed/:id/stop and updates the card");

  await VDI.Managed.lifecycle("d1", "start");
  check(!!callsTo("/api/desktop/managed/d1/start", "POST")[0] &&
    VDI.Managed.state.items[0].status === "ready",
    "start posts to /managed/:id/start and updates the card");

  await VDI.Managed.lifecycle("d1", "reset");
  await pump();
  check(!!callsTo("/api/desktop/managed/d1/reset", "POST")[0],
    "reset posts to /managed/:id/reset");
  check(items.get("d1").status === "ready",
    "reset re-runs provisioning and polls back to ready");

  const connectsBefore = callsTo("/api/desktop/managed/d1/connect", "POST").length;
  const startsBefore = startCalls.length;
  nextSession = "sess-manual";
  await VDI.Managed.connect("d1");
  check(callsTo("/api/desktop/managed/d1/connect", "POST").length === connectsBefore + 1,
    "Connect posts to /managed/:id/connect");
  check(startCalls.length === startsBefore + 1 &&
    startCalls[startCalls.length - 1].id === "sess-manual",
    "each connect uses the fresh proxy session id from the API");

  /* ── Auto-connect preference is honoured ───────────────────────────── */
  storage.set("vdi:auto-connect", "off");
  VDI.Managed.state.autoTried = false;
  const connectsBeforeOff = startCalls.length;
  await VDI.Managed.load();
  await pump();
  check(startCalls.length === connectsBeforeOff,
    "auto-connect off suppresses the automatic viewer");

  storage.set("vdi:auto-connect", "on");
  storage.set("vdi:last-desktop", "d1");
  VDI.Managed.state.autoTried = false;
  await VDI.Managed.load();
  await pump();
  check(startCalls.length === connectsBeforeOff + 1,
    "auto-connect on reconnects after reload without re-entering host/port");

  /* ── Delete removes the card and calls the delete endpoint ─────────── */
  await VDI.Managed.lifecycle("d1", "delete");
  check(!!callsTo("/api/desktop/managed/d1/delete", "POST")[0],
    "delete posts to /managed/:id/delete");
  check(!VDI.Managed.state.items.some((row) => row.id === "d1"),
    "delete removes the desktop from the list");
  check(!items.has("d1"), "the server-side row is gone");

  /* ── A denied list is an error, not an empty success ───────────────── */
  listStatus = 403;
  await VDI.Managed.load();
  check(element("managed-grid").innerHTML.includes("do not have access"),
    "a 403 renders an explicit access error");

  /* ── Committed Rust contract: profile → Incus mapping ──────────────── */
  const managed = read("botserver/crates/botdesktop/src/managed/mod.rs");
  const incus = read("botserver/crates/botdesktop/src/managed/incus.rs");
  const provision = read("botserver/crates/botdesktop/src/managed/provision.rs");
  const routes = read("botserver/crates/botdesktop/src/routes/managed.rs");
  const router = read("botserver/crates/botdesktop/src/routes/router.rs");
  const sessions = read("botui/ui/suite/desktop/vdi-modules/02_sessions.js");

  check(/id: "standard",\s*cpu: 2,\s*memory_mb: 4096,\s*disk_gb: 20/.test(managed) &&
    /id: "power",\s*cpu: 4,\s*memory_mb: 8192,\s*disk_gb: 40/.test(managed),
    "the committed catalogue maps standard and power profiles");
  check(managed.includes("pub const CUSTOM_MAX: (u32, u32, u32) = (8, 16384, 100);") &&
    managed.includes("pub const CUSTOM_MIN: (u32, u32, u32) = (1, 1024, 10);"),
    "custom profiles are clamped to committed safe bounds");
  check(incus.includes('format!("limits.cpu={cpu}")') &&
    incus.includes('format!("limits.memory={memory_mb}MiB")') &&
    incus.includes('format!("root,size={disk_gb}GiB")') &&
    incus.includes('"launch".to_string()') &&
    incus.includes("image.to_string()") &&
    incus.includes("name.to_string()"),
    "the profile limits become Incus launch config and root disk size");
  check(managed.includes('format!("gbvdi-{short}-{slug}")') &&
    managed.includes("user_id.simple()"),
    "container names are derived from the owning user and slug");

  /* ── Committed stage machine: real stages, no orphan containers ────── */
  const order = [
    provision.indexOf('"provisioning", "launching"'),
    provision.indexOf('"starting", "starting"'),
    provision.indexOf('"provisioning", "vnc"'),
    provision.indexOf('"ready", "ready"'),
  ];
  check(order.every((at) => at > 0) &&
    order[0] < order[1] && order[1] < order[2] && order[2] < order[3],
    "provisioning persists launching → starting → vnc → ready in order");
  check(provision.includes('"failed"') && provision.includes('"network"') &&
    provision.includes('"vnc"'),
    "failure stages are persisted with the failing step");
  check(provision.includes("try_cleanup") && provision.includes("incus::delete") &&
    provision.includes("partial container was removed"),
    "a failed launch deletes the partial container (no orphan)");
  check(provision.includes('desktop.status != "deleting"') &&
    provision.includes('desktop.status != "deleted"'),
    "provisioning stops if the desktop is deleted mid-flight");

  /* ── Committed route table and ownership contract ──────────────────── */
  check(router.includes('.route(&format!("{PREFIX}/managed"), axum::routing::get(list_managed).post(create_managed))') &&
    router.includes('{PREFIX}/managed/profiles') &&
    router.includes('{PREFIX}/managed/{{id}}/start') &&
    router.includes('{PREFIX}/managed/{{id}}/stop') &&
    router.includes('{PREFIX}/managed/{{id}}/reset') &&
    router.includes('{PREFIX}/managed/{{id}}/delete') &&
    router.includes('{PREFIX}/managed/{{id}}/connect'),
    "the managed create/list/profiles/lifecycle/connect routes are mounted");
  check(routes.includes("StatusCode::ACCEPTED") &&
    routes.includes('"success": true, "data": desktop') &&
    routes.includes("desktop quota reached"),
    "create returns 202 with the queued row and enforces the per-user quota");
  check(managed.includes("WHERE user_id = $1") &&
    managed.includes("is_admin || desktop.user_id == user_id") &&
    routes.includes('"this desktop belongs to another user"') &&
    routes.includes("StatusCode::FORBIDDEN"),
    "list/get/lifecycle are scoped to the owner and reject another user");
  check(routes.includes("if desktop.status != \"ready\"") &&
    routes.includes('"ws_path": format!("/api/desktop/ws/proxy/{}", session.id)'),
    "connect requires ready and returns the botdesktop WS proxy path");
  check(routes.includes("incus::delete(&desktop.container).await") &&
    routes.includes("managed::remove(&pool, id)"),
    "delete removes both the Incus instance and its database row");
  check(routes.includes("incus::start(&desktop.container)") &&
    routes.includes("incus::stop(&desktop.container)") &&
    routes.includes("crate::managed::provision::run"),
    "start/stop/reset drive the Incus lifecycle");
  check(routes.includes('"incus_available"') &&
    routes.includes('"label_key": profile.label_key'),
    "the profiles endpoint exposes the catalogue and Incus availability");

  /* ── Advanced manual VNC/RDP remains available ─────────────────────── */
  check(sessions.includes('fetch("/api/desktop/connect"') &&
    sessions.includes("host: host") && sessions.includes("port: port") &&
    sessions.includes("payload.password = password") &&
    sessions.includes('payload.auth_type = "password"'),
    "the advanced manual VNC/RDP form still registers an external host");

  console.log(`issue_3434_offline: ${passed} checks passed`);
}

main().catch((error) => {
  console.error("FAIL " + (error && error.stack ? error.stack : error));
  process.exit(1);
});
