#!/usr/bin/env node
"use strict";

/* #4473 — offline VM lifecycle status/refusal checks for Terminal.
 * Run: node botui/ui/suite/tests/issue_4473_vm_lifecycle_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.resolve(__dirname, "..");
const SESSION = fs.readFileSync(path.join(SUITE, "js/terminal-session.js"), "utf8");
const DIALOG = fs.readFileSync(path.join(SUITE, "vibe/vibe-dialog-terminal.js"), "utf8");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function makeWindow() {
  const window = { location: {}, __gbAppParams__: {}, addEventListener() {} };
  window.gbT = function (key, fallback, params) {
    let text = String(fallback == null ? key : fallback);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ " + name + " }").join(String(params[name]));
    });
    return text;
  };
  return window;
}

const window = makeWindow();
const context = vm.createContext({ window, console, setTimeout, clearTimeout, WebSocket: { OPEN: 1 } });
vm.runInContext(SESSION, context);

function vmRow(status, overrides) {
  return Object.assign({
    project_id: "project-1",
    env: "development",
    container_name: "app-dev",
    status: status
  }, overrides || {});
}

async function resolveWith(vms, options) {
  const fetch = async function (url) {
    assert.strictEqual(url, "/api/vibe/projects/project-1/vms");
    return { ok: true, status: 200, json: async () => ({ success: true, vms: vms }) };
  };
  return window.GBTerminalContext.resolve({ project: "project-1", env: "development" },
    Object.assign({ fetch: fetch }, options || {}));
}

async function resolveRaw(response) {
  return window.GBTerminalContext.resolve({ project: "project-1", env: "development" }, {
    fetch: async () => ({
      ok: response.ok !== false,
      status: response.status || 200,
      json: async () => response.body
    })
  });
}

(async function main() {
  const running = await resolveWith([vmRow("running")]);
  assert.strictEqual(running.state, "running");
  assert.strictEqual(running.ok, true);
  assert.strictEqual(running.container, "app-dev");

  const expectedStates = {
    failed: "failed",
    stopped: "stopped",
    missing: "missing",
    unavailable: "unavailable",
    busy: "busy",
    created: "not_running"
  };
  for (const status of Object.keys(expectedStates)) {
    const result = await resolveWith([vmRow(status)]);
    assert.strictEqual(result.state, expectedStates[status], "status " + status);
    assert.strictEqual(result.ok, false, status + " must not open a terminal");
  }

  // Missing/stale/unrelated rows never borrow another project's or env's VM.
  assert.strictEqual((await resolveWith([])).state, "missing");
  assert.strictEqual((await resolveWith([vmRow("running", { env: "production" })])).state, "missing");
  assert.strictEqual((await resolveWith([vmRow("running", { project_id: "project-2" })])).state, "missing");
  assert.strictEqual((await resolveWith([vmRow("running", { container_name: "" })])).state, "not_running");
  assert.strictEqual((await resolveRaw({ status: 403, body: { success: false } })).state, "forbidden");
  assert.strictEqual((await resolveRaw({ body: { success: false, error: "db down" } })).state, "lookup_error");
  assert.strictEqual((await resolveRaw({ body: { success: true, vms: "invalid" } })).state, "lookup_error");

  // Each lifecycle state has a distinct, actionable Terminal message.
  const messages = {};
  for (const state of ["failed", "stopped", "missing", "unavailable", "busy", "not_running"]) {
    messages[state] = window.GBTerminalContext.message({
      context: { project: "project-1", env: "development" },
      state: state,
      vm: { status: state }
    });
    assert.ok(messages[state] && messages[state].length > 10, "message for " + state);
  }
  assert.ok(/development/.test(messages.unavailable), "unavailable names env");
  assert.ok(/Run|Executar/.test(messages.unavailable), "unavailable gives recovery action");
  assert.ok(/provider|provedor|proveedor|fournisseur|Anbieter|provider/i.test(messages.unavailable), messages.unavailable);
  assert.ok(/progress|andamento|curso|notation|cours|läuft|in corso|実行中|진행 중|выполняется|进行中/i.test(messages.busy), messages.busy);
  assert.notStrictEqual(messages.unavailable, messages.failed);
  assert.notStrictEqual(messages.unavailable, messages.stopped);
  assert.notStrictEqual(messages.unavailable, messages.missing);
  assert.notStrictEqual(messages.busy, messages.unavailable);

  // Terminal connect refuses unavailable and busy VMs before creating a PTY.
  for (const status of ["unavailable", "busy"]) {
    const calls = [];
    window.fetch = async function (url, opts) {
      calls.push(url);
      if (url === "/api/vibe/projects/project-1/vms") {
        return { ok: true, status: 200, json: async () => ({ success: true, vms: [vmRow(status)] }) };
      }
      if (url === "/api/terminal/create") {
        return { ok: true, status: 200, json: async () => ({ id: "should-not-exist" }) };
      }
      throw new Error("unexpected fetch " + url);
    };
    const out = [];
    const app = { disposed: false, terminalContext: { project: "project-1", env: "development" }, renderTabs() {}, updateToolbar() {} };
    const tab = { generation: 0, disposed: false, attempts: 0, term: { options: {}, write: (text) => out.push(String(text)) } };
    await window.GBTerminalSession.connect(app, tab);
    assert.ok(!calls.includes("/api/terminal/create"), status + " must not create a terminal session");
    const rendered = out.join("");
    assert.ok(rendered.length > 0, "failure output rendered for " + status);
    assert.ok(/provider|operation|progress|already/i.test(rendered), status + " explains the refusal: " + rendered);
  }

  // Server: reconciliation errors are propagated, never dropped as Option::None.
  const handlers = read("botserver/src/api/terminal/routes/handlers.rs") + "\n" +
    read("botserver/src/api/terminal/routes/create.rs");
  assert.ok(handlers.includes("Result<Option<botvibe::vm_lifecycle::VmInstance>, String>"));
  assert.ok(!handlers.includes("sync_status(vm.id).ok()"), "sync errors must not be discarded");
  assert.ok(handlers.includes("terminal_reconcile_refusal_parts"));
  assert.ok(handlers.includes("terminal_reconcile_refusal("));
  assert.ok(handlers.includes("VM_OPERATION_BUSY"));
  assert.ok(handlers.includes("Ok(None) =>"));
  assert.ok(handlers.split("reconcile_terminal_vm(").length - 1 >= 4);
  assert.ok(read("botserver/src/api/terminal/routes/handlers.rs").includes('"code": error'), "websocket state carries refusal code");

  const authz = read("botserver/src/api/terminal/routes/authz.rs");
  assert.ok(authz.includes("TerminalRefusalKind::Busy"));
  assert.ok(authz.includes('"vm_busy"'));
  const model = read("botserver/src/api/terminal/routes/vm_refusal_model.rs");
  assert.ok(model.includes('"busy" => TerminalRefusalKind::Busy'));
  assert.ok(read("botserver/crates/botvibe/src/vm_lifecycle/mod.rs").includes("pub use lifecycle_model::VM_OPERATION_BUSY;"));

  // Client + dialog distinguish unavailable/missing/busy states too.
  assert.ok(SESSION.includes('vm_busy: "busy"'));
  assert.ok(SESSION.includes("terminal-context-vm-unavailable"));
  assert.ok(SESSION.includes("terminal-vm-busy"));
  assert.ok(SESSION.includes('return resultFor(context, "unavailable"'));
  assert.ok(SESSION.includes('return resultFor(context, "busy"'));
  assert.ok(DIALOG.includes('status === "unavailable"'));
  assert.ok(DIALOG.includes('status === "busy"'));
  assert.ok(DIALOG.includes('status === "missing"'));

  for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const ftl = read("botlib/locales/" + locale + "/suite-system.ftl");
    assert.ok(ftl.includes("terminal-context-vm-unavailable ="), locale + " missing unavailable key");
    assert.ok(ftl.includes("terminal-vm-busy ="), locale + " missing busy key");
  }
  console.log("#4473 VM lifecycle offline checks passed");
})().catch(function (error) {
  console.error(error);
  process.exit(1);
});
