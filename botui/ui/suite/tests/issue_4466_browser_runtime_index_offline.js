"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

function runWorkspaceServe(source, functionName, files) {
  const context = { state: {}, window: { location: { origin: "https://suite.example" } } };
  context.api = () => Promise.resolve({ files });
  context.D = { api: context.api };
  vm.runInNewContext(source.slice(source.indexOf(functionName), source.indexOf("\n    }", source.indexOf(functionName)) + 6), context);
  return context;
}

test("Browser dialog routes mixed Node/index projects through readiness", async () => {
  const source = fs.readFileSync(require.resolve("../vibe/vibe-dialog-browser.js"), "utf8");
  const context = runWorkspaceServe(source, "function workspaceServeUrl", ["index.html", "package.json", "server.js"]);
  assert.equal(await context.workspaceServeUrl("project-1", { project_type: "apps" }), null);
});

test("Run transport routes mixed Node/index projects through readiness", async () => {
  const source = fs.readFileSync(require.resolve("../vibe/run/04_transport.js"), "utf8");
  const context = runWorkspaceServe(source, "function runWorkspaceServeUrl", ["index.html", "package.json", "server.js"]);
  assert.equal(await context.runWorkspaceServeUrl("project-1", { project_type: "apps" }), null);
});

test("static Website index remains eligible for direct serving", async () => {
  const browserSource = fs.readFileSync(require.resolve("../vibe/vibe-dialog-browser.js"), "utf8");
  const runSource = fs.readFileSync(require.resolve("../vibe/run/04_transport.js"), "utf8");
  for (const [source, name] of [[browserSource, "function workspaceServeUrl"], [runSource, "function runWorkspaceServeUrl"]]) {
    const context = runWorkspaceServe(source, name, ["index.html", "style.css", "package.json"]);
    assert.equal(await context[name.slice("function ".length).split("(")[0]]("site-1", { project_type: "website" }), "https://suite.example/api/vibe/projects/site-1/serve/index.html");
  }
});

test("Browser propagates the VM failure even if it carries an old preview URL", async () => {
  const source = fs.readFileSync(require.resolve("../vibe/vibe-dialog-browser.js"), "utf8");
  const calls = [];
  const context = {
    window: { currentProjectId: "mixed" },
    staleStatusText: () => "",
    D: { api: async path => {
      calls.push(path);
      if (path.endsWith("/files")) return { files: ["index.html", "package.json", "server.js"] };
      if (path.endsWith("/mixed")) return { project: { project_type: "apps", environment: "development" } };
      return { success: false, error: "VM failed readiness", preview_url: "https://stale.example/" };
    } },
  };
  vm.runInNewContext(source.slice(source.indexOf("function workspaceServeUrl"),
    source.indexOf("function navigate()")), context);
  await assert.rejects(context.resolveProjectUrl(), /VM failed readiness/);
  assert.deepEqual(calls, ["/api/vibe/projects/mixed", "/api/vibe/projects/mixed/preview?env=development"]);
});
