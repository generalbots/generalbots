#!/usr/bin/env node
"use strict";

/*
 * #4338 offline regression: MCP add/edit/toggle/remove UI, explicit selected
 * bot_id scoping, stale project guards, failure revert/read-back and honest
 * success/error states. No server/browser/cargo.
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const h = require("./shared_ui_harness");

const SUITE = path.resolve(__dirname, "..");
const FILES = {
  mcp: "js/vibe-mcp.js",
  form: "vibe/vibe-mcp-form.js",
  editor: "vibe/vibe-mcp-editor.js",
};

function read(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function response(body, ok, status) {
  return {
    ok: ok !== false,
    status: status || (ok === false ? 500 : 200),
    headers: { get: () => "application/json" },
    json: function () { return Promise.resolve(body); },
  };
}

function addId(doc, id) {
  const el = doc.createElement("div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function setField(doc, id, value) {
  const el = doc.createElement("input");
  el.id = id;
  el.value = String(value == null ? "" : value);
  doc._ids[id] = el;
  return el;
}

function fillForm(doc, data) {
  setField(doc, "vibeMcpServerName", data.name);
  setField(doc, "vibeMcpServerDescription", data.description || "");
  setField(doc, "vibeMcpServerType", data.connection_type || "stdio");
  setField(doc, "vibeMcpServerCommand", data.command || "");
  setField(doc, "vibeMcpServerArgs", data.args || "");
  setField(doc, "vibeMcpServerAuthType", data.auth_type || "none");
  setField(doc, "vibeMcpServerAuthHeader", data.auth_header || "");
  setField(doc, "vibeMcpServerAuthEnv", data.auth_env || "");
  ["vibeMcpServerEnabled", "vibeMcpServerApproval"].forEach(function (id) {
    const el = doc.createElement("input");
    el.id = id;
    el.checked = id === "vibeMcpServerEnabled" ? data.enabled !== false : data.requires_approval === true;
    doc._ids[id] = el;
  });
}

function parseRequestPath(rawPath) {
  const split = String(rawPath).split("?");
  const pathname = split[0];
  const params = {};
  String(split[1] || "").split("&").forEach(function (pair) {
    if (!pair) return;
    const eq = pair.indexOf("=");
    const key = decodeURIComponent(eq === -1 ? pair : pair.slice(0, eq));
    params[key] = decodeURIComponent(eq === -1 ? "" : pair.slice(eq + 1));
  });
  const parts = pathname.split("/").filter(Boolean).map(decodeURIComponent);
  return { pathname: pathname, params: params, parts: parts };
}

function bodyOf(options) {
  if (!options || !options.body) return {};
  try { return JSON.parse(String(options.body)); } catch (error) { return {}; }
}

function serverFromBody(body) {
  const connection = body.connection || {};
  const auth = body.auth || { type: "none" };
  return {
    name: body.name,
    description: body.description || "",
    server_type: body.server_type || connection.type || "stdio",
    connection_type: connection.type || "stdio",
    command: connection.command || connection.url || "",
    args: Array.isArray(connection.args) ? connection.args.join(" ") : "",
    url: connection.url || "",
    enabled: body.enabled !== false,
    auth_type: auth.type || "none",
    auth_header: auth.header || "",
    auth_env: auth.key_env || auth.token_env || "",
    requires_approval: body.requires_approval === true,
    health: "unchecked",
    tools: [],
  };
}

function boot(options) {
  const opts = options || {};
  const doc = h.makeDocument();
  ["vibeMcpPanel", "vibeMcpRun", "vibeMcpBot", "mcpPanelStatus", "mcpServerList", "vibeMcpEditor",
    "vibeMcpEditorStatus", "vibeMcpEditorSave", "vibeMcpEditorCancel"]
    .forEach(function (id) { addId(doc, id); });
  const sb = h.makeSandbox(doc);
  const ctx = sb.context;
  const calls = [];
  const projects = opts.projects || {
    "proj-a": { id: "proj-a", payload: { bot_id: "bot-a" } },
  };
  const store = opts.store || {
    "bot-a": [{ name: "alpha", description: "Alpha", server_type: "stdio", connection_type: "stdio",
      command: "npx", args: "-y alpha", enabled: true, auth_type: "none", tools: [], health: "unchecked" }],
    "bot-b": [],
  };

  function defaultRespond(req) {
    if (req.pathname === "/api/vibe/runs") return response([]);
    if (req.pathname.indexOf("/api/vibe/projects/") === 0) {
      const id = decodeURIComponent(req.pathname.slice("/api/vibe/projects/".length));
      const project = projects[id];
      return response(project ? { success: true, project: project }
        : { success: false, error: "Project not found" }, !!project, project ? 200 : 404);
    }
    if (req.pathname !== "/api/sources/mcp" && req.pathname.indexOf("/api/sources/mcp/") !== 0) {
      return response({ success: false, error: "unexpected route" }, false, 404);
    }
    if (!/^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/.test(req.botId || "")) {
      return response({ success: false, error: "missing scoped bot_id" }, false, 400);
    }
    if (req.method === "GET" && req.parts.length === 3) {
      return response({ success: true, data: (store[req.botId] || []).slice() });
    }
    if (req.method === "POST" && req.parts.length === 3) {
      const entry = serverFromBody(bodyOf(req.options));
      const list = store[req.botId] || (store[req.botId] = []);
      if (list.some(function (server) { return server.name === entry.name; })) {
        return response({ success: false, error: "duplicate" });
      }
      list.push(entry);
      return response({ success: true, data: "created" });
    }
    if (req.method === "PUT" && req.parts.length === 4) {
      const list = store[req.botId] || (store[req.botId] = []);
      const oldName = req.parts[3];
      const entry = serverFromBody(bodyOf(req.options));
      const index = list.findIndex(function (server) { return server.name === oldName; });
      if (index === -1) return response({ success: false, error: "MCP server not found" });
      list.splice(index, 1);
      list.push(entry);
      return response({ success: true, data: "updated" });
    }
    if (req.method === "DELETE" && req.parts.length === 4) {
      const list = store[req.botId] || [];
      const name = req.parts[3];
      const index = list.findIndex(function (server) { return server.name === name; });
      if (index === -1) return response({ success: false, error: "MCP server not found" });
      list.splice(index, 1);
      return response({ success: true, data: "deleted" });
    }
    if (req.method === "POST" && req.parts.length === 5 &&
        (req.parts[4] === "enable" || req.parts[4] === "disable")) {
      const list = store[req.botId] || [];
      const name = req.parts[3];
      const server = list.find(function (item) { return item.name === name; });
      if (!server) return response({ success: false, error: "MCP server not found" });
      server.enabled = req.parts[4] === "enable";
      return response({ success: true, data: "toggled" });
    }
    return response({ success: false, error: "unsupported request" }, false, 404);
  }

  ctx.GBSession = {
    fetchCookie: function (rawPath, requestOptions) {
      const parsed = parseRequestPath(rawPath);
      const req = {
        path: String(rawPath),
        pathname: parsed.pathname,
        params: parsed.params,
        parts: parsed.parts,
        botId: parsed.params.bot_id || "",
        method: (requestOptions && requestOptions.method) || "GET",
        options: requestOptions || {},
      };
      calls.push(req);
      if (opts.respond) {
        const handled = opts.respond(req, defaultRespond);
        if (handled !== undefined && handled !== null) return Promise.resolve(handled);
      }
      return Promise.resolve(defaultRespond(req));
    },
  };
  if (opts.currentRun) ctx.VibeRun = { current: function () { return opts.currentRun; } };
  ctx.currentProjectId = "";
  vm.runInContext(read(FILES.mcp), ctx, { filename: FILES.mcp });
  vm.runInContext(read(FILES.form), ctx, { filename: FILES.form });
  // Chromium exposes the existing host element as a named window property.
  ctx.vibeMcpEditor = doc._ids.vibeMcpEditor;
  vm.runInContext(read(FILES.editor), ctx, { filename: FILES.editor });
  ctx.currentProjectId = opts.projectId || "proj-a";
  return { doc: doc, ctx: ctx, mcp: ctx.vibeMcp, editor: ctx.vibeMcpEditor, calls: calls, store: store };
}

function mutationCalls(calls) {
  return calls.filter(function (call) {
    return call.method !== "GET" && call.pathname.indexOf("/api/sources/mcp") === 0;
  });
}

async function testCrudAndScope() {
  const app = boot({});
  await app.mcp.refreshServers();
  assert.strictEqual(app.mcp._state.botId, "bot-a");
  assert.ok(app.calls.some(function (c) {
    return c.method === "GET" && c.path === "/api/sources/mcp?bot_id=bot-a";
  }), "initial list is scoped to the resolved bot");
  // Add on the selected bot with a complete request body.
  assert.strictEqual(app.editor.openAdd(), true);
  fillForm(app.doc, {
    name: "beta", description: "Beta server", connection_type: "stdio",
    command: "npx", args: '-y "beta server"', auth_type: "api_key",
    auth_header: "X-Key", auth_env: "BETA_KEY", enabled: true,
  });
  assert.strictEqual(await app.editor.submit({ preventDefault: function () {} }), true);
  const add = mutationCalls(app.calls).filter(function (c) { return c.method === "POST" && c.parts.length === 3; })[0];
  assert.ok(add, "add issued a scoped POST");
  assert.strictEqual(add.path, "/api/sources/mcp?bot_id=bot-a");
  const addBody = bodyOf(add.options);
  assert.deepStrictEqual(addBody.connection, { type: "stdio", command: "npx", args: ["-y", "beta server"] });
  assert.deepStrictEqual(addBody.auth, { type: "api_key", header: "X-Key", key_env: "BETA_KEY" });
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "MCP server saved.");
  assert.ok(app.mcp._state.servers.some(function (s) { return s.name === "beta"; }), "read-back contains beta");
  assert.strictEqual(app.editor._mode, "", "editor closes after verified save");
  // Duplicate add is validated locally and never mutates.
  const beforeDuplicate = mutationCalls(app.calls).length;
  assert.strictEqual(app.editor.openAdd(), true);
  fillForm(app.doc, { name: "beta", description: "", connection_type: "stdio", command: "npx" });
  assert.strictEqual(await app.editor.save(), false);
  assert.strictEqual(mutationCalls(app.calls).length, beforeDuplicate, "duplicate add sends no mutation");
  assert.ok(app.doc._ids.mcpPanelStatus.textContent.indexOf("already exists") !== -1);
  app.editor.close();
  // HTTP 200 success:false is an error, keeps the form open and reads back.
  let failAddBody = true;
  app.ctx.GBSession.fetchCookie = (function (original) {
    return function (rawPath, requestOptions) {
      const parsed = parseRequestPath(rawPath);
      if (parsed.pathname === "/api/sources/mcp" && requestOptions && requestOptions.method === "POST" && failAddBody) {
        const req = { path: String(rawPath), pathname: parsed.pathname, params: parsed.params,
          parts: parsed.parts, botId: parsed.params.bot_id || "", method: "POST", options: requestOptions };
        app.calls.push(req);
        return Promise.resolve(response({ success: false, error: "mcp.csv not found" }));
      }
      return original(rawPath, requestOptions);
    };
  })(app.ctx.GBSession.fetchCookie);
  assert.strictEqual(app.editor.openAdd(), true);
  fillForm(app.doc, { name: "gamma", description: "", connection_type: "stdio", command: "cmd" });
  const getBefore = app.calls.filter(function (c) { return c.method === "GET"; }).length;
  assert.strictEqual(await app.editor.save(), false);
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "mcp.csv not found");
  assert.notStrictEqual(app.editor._mode, "", "failed save keeps the editor open");
  assert.ok(app.calls.filter(function (c) { return c.method === "GET"; }).length > getBefore,
    "failed save reads back persisted state");
  assert.ok(!app.mcp._state.servers.some(function (s) { return s.name === "gamma"; }));
  failAddBody = false;
  // Edit: prefill from raw config, failed save reports error then retry persists.
  assert.strictEqual(app.editor.openEdit("alpha"), true);
  assert.ok(app.doc._ids.vibeMcpEditor.innerHTML.indexOf("npx") !== -1, "edit prefills stored command");
  fillForm(app.doc, {
    name: "alpha", description: "Alpha updated", connection_type: "http",
    command: "https://example.test/mcp", args: "", auth_type: "none", enabled: false,
  });
  let failEdit = true;
  const transport = app.ctx.GBSession.fetchCookie;
  app.ctx.GBSession.fetchCookie = function (rawPath, requestOptions) {
    const parsed = parseRequestPath(rawPath);
    if (parsed.pathname === "/api/sources/mcp/alpha" && requestOptions && requestOptions.method === "PUT" && failEdit) {
      const req = { path: String(rawPath), pathname: parsed.pathname, params: parsed.params,
        parts: parsed.parts, botId: parsed.params.bot_id || "", method: "PUT", options: requestOptions };
      app.calls.push(req);
      return Promise.resolve(response({ success: false, error: "save denied" }, false, 500));
    }
    return transport(rawPath, requestOptions);
  };
  assert.strictEqual(await app.editor.submit(), false);
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "save denied");
  assert.notStrictEqual(app.editor._mode, "", "failed edit keeps the form open");
  failEdit = false;
  assert.strictEqual(await app.editor.submit(), true);
  const putCalls = mutationCalls(app.calls).filter(function (c) { return c.method === "PUT"; });
  assert.strictEqual(putCalls[putCalls.length - 1].path, "/api/sources/mcp/alpha?bot_id=bot-a");
  assert.deepStrictEqual(bodyOf(putCalls[putCalls.length - 1].options).connection,
    { type: "http", url: "https://example.test/mcp", timeout: 30 });
  const updated = app.mcp._state.servers.find(function (s) { return s.name === "alpha"; });
  assert.strictEqual(updated.enabled, false);
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "MCP server saved.");

  // Remove: failure reports error and reads back; retry removes only from bot-a.
  let failRemove = true;
  const transport2 = app.ctx.GBSession.fetchCookie;
  app.ctx.GBSession.fetchCookie = function (rawPath, requestOptions) {
    const parsed = parseRequestPath(rawPath);
    if (parsed.pathname === "/api/sources/mcp/alpha" && requestOptions && requestOptions.method === "DELETE" && failRemove) {
      const req = { path: String(rawPath), pathname: parsed.pathname, params: parsed.params,
        parts: parsed.parts, botId: parsed.params.bot_id || "", method: "DELETE", options: requestOptions };
      app.calls.push(req);
      return Promise.resolve(response({ success: false, error: "remove denied" }));
    }
    return transport2(rawPath, requestOptions);
  };
  assert.strictEqual(await app.editor.removeServer("alpha"), false);
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "remove denied");
  assert.ok(app.mcp._state.servers.some(function (s) { return s.name === "alpha"; }));
  failRemove = false;
  assert.strictEqual(await app.editor.removeServer("alpha"), true);
  const del = mutationCalls(app.calls).filter(function (c) { return c.method === "DELETE"; }).pop();
  assert.strictEqual(del.path, "/api/sources/mcp/alpha?bot_id=bot-a");
  assert.ok(!app.mcp._state.servers.some(function (s) { return s.name === "alpha"; }));
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "MCP server removed.");
  assert.ok(mutationCalls(app.calls).every(function (call) {
    return call.botId === "bot-a" && call.path.indexOf("bot_id=bot-a") !== -1;
  }), "every mutation targets the explicitly resolved selected bot");
}

async function testProjectSwitchAndNoMapping() {
  const app = boot({
    projects: {
      "proj-a": { id: "proj-a", payload: { bot_id: "bot-a" } },
      "proj-b": { id: "proj-b", payload: { bot_id: "bot-b" } },
    },
    store: { "bot-a": [], "bot-b": [{ name: "beta", connection_type: "stdio", command: "b", enabled: true }] },
  });
  await app.mcp.refreshServers();
  assert.strictEqual(app.editor.openAdd(), true);
  fillForm(app.doc, { name: "before-switch", connection_type: "stdio", command: "cmd" });
  app.ctx.currentProjectId = "proj-b";
  const before = mutationCalls(app.calls).length;
  assert.strictEqual(await app.editor.save(), false);
  assert.strictEqual(mutationCalls(app.calls).length, before, "project switch before submit sends no mutation");
  assert.strictEqual(app.editor._mode, "", "stale editor closes without touching the new project");
  // Switch after the request starts: the obsolete response is ignored.
  app.ctx.currentProjectId = "proj-a";
  await app.mcp.refreshServers();
  let releasePost;
  const originalTransport = app.ctx.GBSession.fetchCookie;
  app.ctx.GBSession.fetchCookie = function (rawPath, requestOptions) {
    const parsed = parseRequestPath(rawPath);
    if (parsed.pathname === "/api/sources/mcp" && requestOptions && requestOptions.method === "POST") {
      const req = { path: String(rawPath), pathname: parsed.pathname, params: parsed.params,
        parts: parsed.parts, botId: parsed.params.bot_id || "", method: "POST", options: requestOptions };
      app.calls.push(req);
      return new Promise(function (resolve) { releasePost = function () { resolve(response({ success: true })); }; });
    }
    return originalTransport(rawPath, requestOptions);
  };
  assert.strictEqual(app.editor.openAdd(), true);
  fillForm(app.doc, { name: "mid-flight", connection_type: "stdio", command: "cmd" });
  const savePromise = app.editor.save();
  for (let i = 0; i < 12 && !releasePost; i += 1) await Promise.resolve();
  assert.ok(releasePost, "POST started for the selected bot");
  app.ctx.currentProjectId = "proj-b";
  releasePost();
  assert.strictEqual(await savePromise, false);
  assert.notStrictEqual(app.doc._ids.mcpPanelStatus.textContent, "MCP server saved.");
  assert.ok(!app.ctx.vibeMcp._state.servers.some(function (s) { return s.name === "mid-flight"; }),
    "obsolete response never updates the new project view");
  // Unmapped project: add/remove are refused with no mutation request.
  const unmapped = boot({
    projects: { "proj-none": { id: "proj-none", payload: {} } },
    projectId: "proj-none",
    store: {},
  });
  await unmapped.mcp.refreshServers();
  assert.strictEqual(unmapped.mcp._state.botId, "");
  assert.strictEqual(unmapped.editor.openAdd(), false);
  assert.strictEqual(await unmapped.editor.removeServer("anything"), false);
  assert.strictEqual(mutationCalls(unmapped.calls).length, 0, "unmapped project sends no mutation");
  // Identically named servers on two bots stay isolated to the selected bot.
  const two = boot({
    projects: {
      "proj-a": { id: "proj-a", payload: { bot_id: "bot-a" } },
      "proj-b": { id: "proj-b", payload: { bot_id: "bot-b" } },
    },
    store: {
      "bot-a": [{ name: "shared", description: "A", connection_type: "stdio", command: "a", enabled: true }],
      "bot-b": [{ name: "shared", description: "B", connection_type: "stdio", command: "b", enabled: true }],
    },
  });
  await two.mcp.refreshServers();
  assert.strictEqual(two.mcp._state.servers[0]._raw.description, "A");
  assert.strictEqual(await two.editor.removeServer("shared"), true);
  assert.strictEqual(two.store["bot-a"].length, 0, "remove changes only the selected bot");
  assert.strictEqual(two.store["bot-b"].length, 1, "other bot keeps identically named server");
  two.ctx.currentProjectId = "proj-b";
  await two.mcp.refreshServers();
  assert.strictEqual(two.mcp._state.servers[0]._raw.description, "B", "bot-b server survives bot-a removal");
}
async function testRunFallbackToggle() {
  const bot = "11111111-2222-4333-8444-555555555555";
  const app = boot({
    projects: { "proj-site": { id: "proj-site", payload: {} } },
    projectId: "proj-site",
    currentRun: { run_id: "run-1", project_id: "proj-site", bot_id: bot, state: "completed" },
    store: { [bot]: [{ name: "shared-mcp", connection_type: "stdio", command: "cmd", enabled: true }] },
  });
  await app.mcp.refreshServers();
  assert.strictEqual(app.mcp._state.botId, bot);
  let failToggle = true;
  const originalTransport = app.ctx.GBSession.fetchCookie;
  app.ctx.GBSession.fetchCookie = function (rawPath, requestOptions) {
    const parsed = parseRequestPath(rawPath);
    if (parsed.pathname === "/api/sources/mcp/shared-mcp/disable" && requestOptions && requestOptions.method === "POST" && failToggle) {
      return Promise.resolve(response({ success: false, error: "mcp.csv not found" }));
    }
    return originalTransport(rawPath, requestOptions);
  };
  await app.mcp.toggleServer("shared-mcp", false);
  assert.strictEqual(app.doc._ids.mcpPanelStatus.textContent, "mcp.csv not found");
  assert.strictEqual(app.store[bot][0].enabled, true, "failed toggle read back the persisted enabled state");
  failToggle = false;
  await app.mcp.toggleServer("shared-mcp", false);
  const toggle = mutationCalls(app.calls).filter(function (c) { return c.method === "POST" && c.parts[4] === "disable"; }).pop();
  assert.strictEqual(toggle.path, "/api/sources/mcp/shared-mcp/disable?bot_id=" + bot);
  assert.strictEqual(app.store[bot][0].enabled, false);
  assert.ok(mutationCalls(app.calls).every(function (call) {
    return call.botId === bot && call.path.indexOf("bot_id=" + bot) !== -1;
  }), "website-run fallback toggle stays scoped to the run's bot");
}

(async function () {
  await testCrudAndScope();
  await testProjectSwitchAndNoMapping();
  await testRunFallbackToggle();
  console.log("issue 4338 MCP CRUD/scoping offline regression: PASS");
})().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
