"use strict";
/*
 * #3457 — Vibe project discovery must not turn a failed request into an
 * empty account. Run: node botui/ui/suite/tests/3457_vibe_projects_test.js
 */
var h = require("./shared_ui_harness");
var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function response(status, body, jsonFails) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: function () {
      return jsonFails ? Promise.reject(new Error("not json")) : Promise.resolve(body);
    },
  };
}

function apiSandbox(fetchImpl) {
  var sandbox = makeSandbox(makeDocument());
  sandbox.context.sessionStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
  sandbox.context.fetch = fetchImpl;
  load("vibe/agents/01_api_helpers.js", sandbox);
  return sandbox;
}

function listSandbox(status, body, jsonFails) {
  var doc = makeDocument();
  doc.querySelector = function () { return null; };
  var sandbox = makeSandbox(doc);
  var store = {};
  ["localStorage", "sessionStorage"].forEach(function (name) {
    sandbox.context[name] = {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, name + key) ? store[name + key] : null; },
      setItem: function (key, value) { store[name + key] = String(value); },
      removeItem: function (key) { delete store[name + key]; },
    };
  });
  sandbox.context.fetch = function () {
    return Promise.resolve(response(status, body, jsonFails));
  };
  sandbox.context.currentProjectId = "keep-me";
  sandbox.context.currentProject = "Known project";
  var list = doc.createElement("div");
  list.id = "asProjectList";
  doc.body.appendChild(list);
  load("vibe/agents/01_api_helpers.js", sandbox);
  load("vibe/agents/02_projects.js", sandbox);
  return { sandbox: sandbox, list: list };
}

function textOf(node) {
  var out = node && node.textContent ? String(node.textContent) : "";
  (node && node.children ? node.children : []).forEach(function (child) {
    out += " " + textOf(child);
  });
  return out;
}

test("a 401 keeps the status and asks for sign-in", function () {
  var sandbox = apiSandbox(function () {
    return Promise.resolve(response(401, { error: "unauthorized" }));
  });
  return sandbox.context.vibeApi("/api/vibe/projects").then(function (data) {
    assert(data.success === false, "failure flag");
    assert(data.http_status === 401, "status kept");
    assert(data.auth_required === true, "sign-in required");
    var result = sandbox.context.vibeProjectsResult(data);
    assert(result.state === "auth", "auth state");
    assert(result.projects === null, "no empty project list");
  });
});

test("403 and 503 are failures, not empty accounts", function () {
  var forbidden = apiSandbox(function () {
    return Promise.resolve(response(403, { error: "forbidden" }));
  });
  return forbidden.context.vibeApi("/api/vibe/projects").then(function (data) {
    assert(data.http_status === 403, "403 status");
    assert(forbidden.context.vibeProjectsResult(data).state === "error", "error state");
    var offline = apiSandbox(function () {
      return Promise.resolve(response(503, null, true));
    });
    return offline.context.vibeApi("/api/vibe/projects").then(function (failure) {
      assert(failure.http_status === 503, "503 status");
      assert(failure.success === false, "503 failure");
      assert(offline.context.vibeProjectsResult(failure).state === "error", "503 error state");
    });
  });
});

test("malformed JSON and network errors are failures", function () {
  var bad = apiSandbox(function () {
    return Promise.resolve(response(200, null, true));
  });
  return bad.context.vibeApi("/api/vibe/projects").then(function (data) {
    assert(data.success === false && data.malformed === true, "malformed failure");
    assert(bad.context.vibeProjectsResult(data).state === "error", "malformed is an error");
    var offline = apiSandbox(function () { return Promise.reject(new Error("offline")); });
    return offline.context.vibeApi("/api/vibe/projects");
  }).then(function (data) {
    assert(data.success === false && data.network_error === true, "network failure");
    assert(data.http_status === 0, "no HTTP status");
  });
});

test("only a successful empty response is the first-project prompt", function () {
  var sandbox = apiSandbox(function () {
    return Promise.resolve(response(200, { success: true, projects: [] }));
  });
  return sandbox.context.vibeApi("/api/vibe/projects").then(function (data) {
    var result = sandbox.context.vibeProjectsResult(data);
    assert(result.state === "empty", "empty state");
    var one = sandbox.context.vibeProjectsResult({ success: true, projects: [{ id: "p1" }] });
    assert(one.state === "ok" && one.projects.length === 1, "ok state");
    var missing = sandbox.context.vibeProjectsResult({ success: true });
    assert(missing.state === "error", "missing array is malformed, not empty");
  });
});

test("a failed discovery keeps the known project and shows retry", function () {
  var loaded = listSandbox(503, { error: "unavailable" });
  return loaded.sandbox.context.loadVibeProjects().then(function () {
    var text = textOf(loaded.list);
    assert(/Could not load your projects/.test(text), "error message");
    assert(!/create your first project/.test(text), "no first-project prompt");
    assert(loaded.sandbox.context.currentProjectId === "keep-me", "selection kept");
    assert(text.indexOf("Retry") >= 0, "retry offered");
  });
});

test("a successful empty discovery clears the stale selection once", function () {
  var loaded = listSandbox(200, { success: true, projects: [] });
  loaded.sandbox.context.sessionStorage.setItem("gb-vibe-project-id", "keep-me");
  return loaded.sandbox.context.loadVibeProjects().then(function () {
    var text = textOf(loaded.list);
    assert(/create your first project/.test(text), "first-project prompt");
    assert(!loaded.sandbox.context.currentProjectId, "stale selection cleared");
    assert(loaded.sandbox.context.sessionStorage.getItem("gb-vibe-project-id") === null, "storage cleared");
  });
});

test("a successful list keeps the confirmed selection", function () {
  var loaded = listSandbox(200, { success: true, projects: [{ id: "keep-me", name: "Known project", status: "active" }] });
  return loaded.sandbox.context.loadVibeProjects().then(function () {
    assert(loaded.sandbox.context.currentProjectId === "keep-me", "selection kept");
    assert(!/unavailable/i.test(textOf(loaded.list)), "no error state");
  });
});

test("selecting a website clears the prior Bot identity and framework", function () {
  var loaded = listSandbox(200, { success: true, projects: [] });
  var context = loaded.sandbox.context;
  var events = [];
  context.document.dispatchEvent = function (event) { events.push(event); };
  context.currentProjectId = "bot-project";
  context.currentProject = "Old Bot";
  context.currentProjectKind = "bot";
  context.currentProjectFramework = "legacy";
  context.currentProjectBotId = "bot-1";
  context.applyProjectSelection({ id: "site-project", name: "New site", project_type: "website" }, true, { source: "create" });
  assert(context.currentProjectKind === "website", "website kind selected");
  assert(context.currentProjectFramework === "", "old framework cleared");
  assert(context.currentProjectBotId === "", "old Bot ID cleared");
  assert(context.currentProjectBotIdProject === "", "Bot ID project binding cleared");
  assert(context.sessionStorage.getItem("gb-vibe-project-kind") === "website", "session kind updated");
  assert(context.localStorage.getItem("gb-vibe-project-bot-id") === null, "legacy Bot storage removed");
  assert(events[0].detail.project_type === "website" && events[0].detail.botId === "", "complete selection event published");
});

h.finish();
