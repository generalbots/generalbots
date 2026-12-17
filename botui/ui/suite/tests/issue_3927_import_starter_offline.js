#!/usr/bin/env node
"use strict";

/*
 * #3927 — Import/New Project must not write a starter project.draw into the
 * cloned workspace, and opening a project must not create one either.
 *
 * Boots the shipped New Project form and the shipped canvas load/save module
 * against the mini DOM with a recording transport, then checks the Rust that
 * owns starter creation (source-control gate + create-only starter writes).
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3927_import_starter_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const MINI = path.join(SUITE, "vibe", "vibe-new-project.js");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

/* ── 1. New Project: the creation request sequence carries no file write ── */

function bootNewProject() {
  const document = createDocument();
  const modal = document.createElement("div");
  modal.id = "vibeNewProjectModal";
  document.body.appendChild(modal);
  const calls = [];
  const sandbox = {
    console: console,
    document: document,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: () => 0,
    clearTimeout: () => {},
    location: { search: "" },
    scrollX: 0,
    scrollY: 0,
    gbT: (key, fallback) => (fallback === undefined ? String(key) : String(fallback)),
    CustomEvent: function (type, init) {
      this.type = type;
      this.detail = init && init.detail;
    },
    vibeAuthFetch: (url, options) => {
      const entry = { url: url, options: options || {}, body: null };
      if (options && typeof options.body === "string") {
        try { entry.body = JSON.parse(options.body); } catch (error) {
          console.warn("non-JSON body", error && error.message);
        }
      }
      calls.push(entry);
      return Promise.resolve({
        ok: true,
        status: 200,
        json: () => Promise.resolve({ success: true, project: { id: "p-" + calls.length } }),
      });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MINI, "utf8"), sandbox, { filename: "vibe-new-project.js" });
  sandbox.VibeNewProject.open();
  return { sandbox: sandbox, document: document, calls: calls };
}

function pickRadio(document, name, value) {
  const input = document.querySelector('input[name="' + name + '"][value="' + value + '"]');
  check(!!input, "radio " + name + "=" + value + " exists");
  input.checked = true;
  input.dispatchEvent({ type: "change", target: input });
  return input;
}

async function createFor(source) {
  const ctx = bootNewProject();
  const document = ctx.document;
  document.querySelector('.vibe-np-kind[data-kind="2"]').click();
  const name = document.getElementById("vnpName");
  name.value = "imported-app";
  name.dispatchEvent({ type: "input", target: name });
  const desc = document.getElementById("vnpDesc");
  desc.value = "keep the imported architecture";
  desc.dispatchEvent({ type: "input", target: desc });
  pickRadio(document, "vnp-source", source);
  if (source === "import" || source === "github") {
    const url = document.getElementById("vnpCloneUrl");
    check(!!url, "the repository URL field appears for " + source);
    if (url) {
      url.value = "https://example.test/repo.git";
      url.dispatchEvent({ type: "input", target: url });
    }
  }
  document.getElementById("vnpCreateBtn").click();
  await flush();
  const create = ctx.calls.find((call) => call.url === "/api/vibe/projects");
  check(!!create, source + ": Create posts the project request");
  check(create.body.source_control === (source === "internal" ? "git" : source),
    source + ": the submitted source control matches the selection");
  const fileWrites = ctx.calls.filter((call) => /\/files(?:\?|$)/.test(call.url));
  check(fileWrites.length === 0, source + ": creation writes no workspace file");
  check(ctx.calls.every((call) => !call.body || call.body.path !== "project.draw"),
    source + ": no request body carries project.draw");
  check(ctx.calls.length === 1, source + ": creation is exactly one registry request");
  return ctx;
}

/* ── 2. Canvas open: a missing project.draw is read, never written ──────── */

async function canvasOpen(sourceControl) {
  const requests = [];
  const V = {
    state: { elements: [], connectors: [], generated: null },
    projectKey: () => "imported-app",
    projectId: () => "p-1",
    setStatus: () => {},
    render: () => {},
    applyContent: (content) => { V.state = content; },
    api: (url, options) => {
      const method = (options && options.method) || "GET";
      requests.push({ url: url, method: method });
      if (url.indexOf("/files/content") !== -1) {
        return Promise.reject(new Error("no project.draw yet"));
      }
      return Promise.resolve({ canvases: [] });
    },
  };
  const sandbox = {
    window: null,
    console: console,
    Promise: Promise,
    JSON: JSON,
    Math: Math,
    Date: Date,
    Object: Object,
    Array: Array,
    String: String,
    Number: Number,
    RegExp: RegExp,
    setTimeout: () => 0,
    clearTimeout: () => {},
    document: {
      addEventListener: () => {},
      querySelectorAll: () => [],
      getElementById: () => null,
      createElement: () => ({ style: {}, addEventListener: () => {}, appendChild: () => {} }),
      body: { appendChild: () => {} },
    },
  };
  sandbox.window = sandbox;
  sandbox.VibeDesign = V;
  vm.createContext(sandbox);
  vm.runInContext(
    fs.readFileSync(path.join(SUITE, "vibe", "canvas", "04_load_save_init.js"), "utf8"),
    sandbox,
    { filename: "04_load_save_init.js" }
  );
  check(typeof V.load === "function", sourceControl + ": the canvas exposes load()");
  V.load();
  await flush();
  check(requests.length === 2, sourceControl + ": opening performs two GETs");
  check(requests.every((request) => request.method === "GET"),
    sourceControl + ": opening performs no write");
  check(requests.every((request) => !/\/files$/.test(request.url)),
    sourceControl + ": opening posts no /files");
}

/* ── 3. The Rust that owns starter creation enforces the same rule ─────── */

function checkRustOwnership() {
  const scaffold = read("botserver/crates/botvibe/src/scaffold.rs");
  const predicate = scaffold.slice(
    scaffold.indexOf("pub fn vibe_owns_workspace"),
    scaffold.indexOf("pub fn vibe_owns_workspace") + 400
  );
  check(predicate.indexOf('!= "github"') !== -1, "the ownership predicate excludes github");
  check(predicate.indexOf('!= "import"') !== -1, "the ownership predicate excludes import");

  const createProject = read("botserver/crates/botvibe/src/projects_api/workspace.rs");
  const wantsSeed = createProject.slice(
    createProject.indexOf("let wants_seed"),
    createProject.indexOf("let wants_seed") + 160
  );
  check(wantsSeed.indexOf('!= "github"') !== -1 && wantsSeed.indexOf('!= "import"') !== -1,
    "project creation skips the starter for github and import");

  const runApi = read("botserver/crates/botvibe/src/api/run.rs");
  const runGuard = runApi.indexOf("vibe_owns_workspace(&p.source_control)");
  check(runGuard !== -1, "an auto-created run project checks starter ownership");
  check(runGuard !== -1 && runGuard < runApi.indexOf("scaffold_project_workspace", runGuard),
    "the auto-scaffold runs only inside the ownership guard");

  const workspaceFiles = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
  check(workspaceFiles.indexOf("files.is_empty() && crate::scaffold::vibe_owns_workspace") !== -1,
    "Run re-seeds only a workspace Vibe owns");

  const gitMode = read("botserver/crates/botvibe/src/git_mode.rs");
  const cloneHelpers = read("botserver/crates/botvibe/src/git_mode_clone.rs");
  check(gitMode.indexOf("clone_helpers::adopt_clone(&tmp, &cwd)") !== -1,
    "the checkout replaces the workspace after a successful clone");
  check(gitMode.indexOf("ensure_contained(&tmp, &root)") === -1,
    "the temp clone is not canonicalized before it exists");
  check(gitMode.indexOf("ensure_contained(parent, &root)") !== -1,
    "the temp clone is checked through its existing parent");
  check(cloneHelpers.indexOf("clear leftover") !== -1,
    "the retried clone clears the interrupted attempt's leftover");
  check(cloneHelpers.indexOf("clone entry escapes the workspace") !== -1,
    "the clone merge keeps an explicit containment check");
  check(cloneHelpers.indexOf("adopt_clone_replaces_a_starter_leftover") !== -1,
    "a Rust regression covers the retried clone");

  const templates = read("botserver/crates/botvibe/src/templates.rs");
  check(templates.indexOf("crate::harness::write_rel_file(") === -1,
    "template seeding never uses the replacing write");
  check(templates.indexOf("write_rel_file_new(key, rel, bytes)") !== -1,
    "template seeding uses the create-only write");
  check(scaffold.indexOf("crate::harness::write_rel_file(") === -1,
    "the LLM scaffold never uses the replacing write");
  check(scaffold.indexOf("write_rel_file_new(key, path, bytes)") !== -1,
    "the LLM scaffold uses the create-only write");
}

/* ── 4. Opening a project never synthesises a drawing at boot ──────────── */

function checkCanvasBoot() {
  const canvas = read("botui/ui/suite/vibe/canvas.html");
  check(canvas.indexOf("generateProjectDesign(false)") === -1,
    "canvas boot does not generate project.draw");
  check(canvas.indexOf("VibeDesign.load()") !== -1, "canvas boot still loads the drawing");
  check(canvas.indexOf("vibeCanvasLlmBtn") !== -1, "the explicit Generate (LLM) action stays");
  const views = read("botui/ui/suite/vibe/vibe-canvas-views.js");
  check(views.indexOf("Generate Design") !== -1, "the explicit Generate Design action stays");
}

async function main() {
  await createFor("import");
  await createFor("github");
  await createFor("internal");
  await canvasOpen("import");
  await canvasOpen("internal");
  checkRustOwnership();
  checkCanvasBoot();
  console.log("issue_3927_import_starter_offline: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
