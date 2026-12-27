#!/usr/bin/env node
"use strict";

/*
 * #4517 — Vibe website publish UI must state the static-site budget and the
 * exact large-asset offload/trim steps on New Project (Website), Project Info,
 * the inline Deploy confirmation and the Deploy dialog.
 *
 * Reads the shipped Rust budget constants and ships the real UI scripts into
 * deterministic DOM sandboxes. No server, browser, database or cargo.
 *
 * Run: node botui/tests/issue_4517_vibe_publish_guidance.test.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");
const shared = require("../ui/suite/tests/shared_ui_harness.js");

const ROOT = path.resolve(__dirname, "../..");
const SUITE = path.join(ROOT, "botui/ui/suite");
let passed = 0;

function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function rustConst(source, name) {
  const start = source.indexOf("const " + name + ":");
  assert.notStrictEqual(start, -1, "missing Rust constant " + name);
  const rest = source.slice(start);
  const init = rest.split("= ")[1].split(";")[0];
  return init.split("*").map((part) => Number(part.trim().replace(/_/g, ""))).reduce((a, b) => a * b, 1);
}

function loadHelper(sandbox) {
  vm.runInContext(read("botui/ui/suite/vibe/vibe-publish-guidance.js"), sandbox, {
    filename: "vibe-publish-guidance.js",
  });
}

function assertGuidanceText(text, label) {
  check(/256 MiB total/.test(text), label + ": states 256 MiB total");
  check(/4,000 files/.test(text), label + ": states 4,000 files");
  check(/25 MiB per file/.test(text), label + ": states 25 MiB per file");
  check(/object storage\/CDN/.test(text), label + ": names the offload target");
  check(/Publish directory/.test(text), label + ": names the publish root control");
  check(/\.gitattributes/.test(text) && /export-ignore/.test(text), label + ": names the git offload mechanism");
  check(/actual bytes\/files/.test(text) && /largest directories and files/.test(text),
    label + ": promises actionable rejection diagnostics");
}

function checkBudgetConstants() {
  const rust = read("botserver/crates/botvibe/src/publish/budget.rs");
  const sandbox = { window: {}, console, Math, String };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  loadHelper(sandbox);
  const limits = sandbox.VibePublishGuidance.LIMITS;
  check(limits.staticSiteMaxBytes === rustConst(rust, "STATIC_SITE_MAX_BYTES"),
    "UI static-site total matches Rust STATIC_SITE_MAX_BYTES");
  check(limits.staticSiteMaxFiles === rustConst(rust, "STATIC_SITE_MAX_FILES"),
    "UI static-site file cap matches Rust STATIC_SITE_MAX_FILES");
  check(limits.staticSiteMaxSingleFileBytes === rustConst(rust, "STATIC_SITE_MAX_SINGLE_FILE_BYTES"),
    "UI static-site per-file cap matches Rust STATIC_SITE_MAX_SINGLE_FILE_BYTES");
  check(limits.sourceMaxBytes === rustConst(rust, "PUBLISH_MAX_BYTES"),
    "UI source/app budget matches Rust PUBLISH_MAX_BYTES");
  const website = sandbox.VibePublishGuidance.summary("website");
  assertGuidanceText(website, "website summary");
  check(!/20 MiB total/.test(website), "website summary does not show the old 20 MiB source cap");
  const app = sandbox.VibePublishGuidance.summary("apps");
  check(/20 MiB total/.test(app), "source/app summary states the 20 MiB source budget");
  const unknown = sandbox.VibePublishGuidance.summary("");
  assertGuidanceText(unknown, "generic summary");
  check(/20 MiB total/.test(unknown), "generic summary also states the source/app budget");
}

function checkScriptLoading() {
  const partial = read("botui/ui/suite/partials/vibe.html");
  const deploy = read("botui/ui/suite/vibe/deploy.html");
  const helper = partial.indexOf("vibe-publish-guidance.js");
  check(helper !== -1, "Vibe partial loads vibe-publish-guidance.js");
  check(helper < partial.indexOf("vibe-new-project.js"), "guidance loads before New Project");
  check(helper < partial.indexOf("dialog-deploy/01_ui.js"), "guidance loads before Deploy dialog");
  check(helper < partial.indexOf("vibe-run-context.js"), "guidance loads before Deploy confirmation");
  const deployHelper = deploy.indexOf("vibe-publish-guidance.js");
  check(deployHelper !== -1 && deployHelper < deploy.indexOf("dialog-deploy/01_ui.js"),
    "standalone deploy page loads guidance before Deploy dialog");
}

function bootNewProject() {
  const document = createDocument();
  const modal = document.createElement("div");
  modal.id = "vibeNewProjectModal";
  document.body.appendChild(modal);
  const sandbox = {
    console,
    document,
    Promise,
    JSON,
    Math,
    Date,
    Object,
    Array,
    String,
    Number,
    RegExp,
    setTimeout: () => 0,
    clearTimeout: () => {},
    location: { search: "" },
    scrollX: 0,
    scrollY: 0,
    gbT: (key, fallback) => (fallback === undefined ? key : String(fallback)),
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  loadHelper(sandbox);
  vm.runInContext(read("botui/ui/suite/vibe/vibe-new-project.js"), sandbox, {
    filename: "vibe-new-project.js",
  });
  sandbox.VibeNewProject.open();
  return { sandbox, document, modal };
}

function checkNewProjectGuidance() {
  const ctx = bootNewProject();
  const websiteKind = ctx.document.querySelector('.vibe-np-kind[data-kind="1"]');
  websiteKind.click();
  const note = ctx.document.getElementById("vnpPublishGuidance");
  check(!!note, "Website New Project renders publish guidance");
  assertGuidanceText(note.textContent, "New Project Website");
  const appsKind = ctx.document.querySelector('.vibe-np-kind[data-kind="2"]');
  appsKind.click();
  check(!ctx.document.getElementById("vnpPublishGuidance"),
    "Apps New Project does not show the static-site guidance");
}

function deploySandbox() {
  const doc = shared.makeDocument();
  const select = doc.createElement("select");
  select.id = "vibeShellProjectSelect";
  doc._ids.vibeShellProjectSelect = select;
  doc.body.appendChild(select);
  const group = doc.createElement("div");
  group.className = "vibe-shell-tb-group";
  doc.body.appendChild(group);
  doc.querySelector = function () { return null; };

  const sandbox = shared.makeSandbox(doc);
  sandbox.raw.currentProject = "website4567";
  sandbox.raw.currentProjectId = "p-web";
  sandbox.raw.currentProjectKind = "website";
  shared.load("vibe/vibe-publish-guidance.js", sandbox);
  shared.load("vibe/vibe-run-context.js", sandbox);

  let deployed = 0;
  const button = {
    dataset: {},
    closest: function (selector) {
      if (selector === ".vibe-shell-tb-group") return group;
      if (selector === ".vibe-shell-tb-deploy") return button;
      return null;
    },
    focus: function () { button._focused = true; },
  };
  function fireClick() {
    const event = {
      target: button,
      prevented: false,
      preventDefault: function () { this.prevented = true; },
      stopPropagation: function () {},
    };
    (doc._listeners.click || []).forEach((handler) => handler(event));
    if (!event.prevented) deployed += 1;
  }
  fireClick();
  const row = group.children.find((child) => child.id === "vibeDeployConfirm");
  return { row, deployed: () => deployed };
}

function checkDeployConfirmationGuidance() {
  const ctx = deploySandbox();
  check(!!ctx.row, "Deploy renders the inline confirmation");
  check(ctx.deployed() === 0, "Deploy is not dispatched before confirmation");
  check(ctx.row.children[1] && ctx.row.children[1].textContent === "Deploy",
    "confirm button keeps its existing position in the confirmation row");
  const guidance = ctx.row.children[ctx.row.children.length - 1];
  check(guidance.id === "vibeDeployGuidance", "Deploy confirmation carries the guidance node");
  assertGuidanceText(guidance.textContent, "Deploy confirmation");
}

function checkDeployDialogGuidance() {
  const doc = shared.makeDocument();
  const sandbox = shared.makeSandbox(doc);
  sandbox.raw.VibeDialogs = {
    __deploy: {},
    el: function (tag, cls, text) {
      const node = doc.createElement(tag);
      if (cls) node.className = cls;
      if (text != null) node.textContent = text;
      return node;
    },
  };
  sandbox.raw.gbT = (key, fallback) => (fallback == null ? key : String(fallback));
  shared.load("vibe/vibe-publish-guidance.js", sandbox);
  shared.load("vibe/dialog-deploy/01_ui.js", sandbox);
  const main = sandbox.raw.VibeDialogs.__deploy.main();
  const guidance = main.children.find((child) => child.id === "vibeDeployPublishGuidance");
  check(!!guidance, "Deploy dialog renders publish guidance");
  assertGuidanceText(guidance.textContent, "Deploy dialog");
}

function checkProjectInfoSource() {
  const info = read("botui/ui/suite/vibe/agents/03_project_info.js");
  check(info.indexOf("vibe-publish-guidance") !== -1, "Project Info renders publish guidance");
  check(info.indexOf("VibePublishGuidance") !== -1, "Project Info uses the shared publish guidance");
  check(info.indexOf("id=\"vibePublishGuidance\"") !== -1, "Project Info guidance has a stable id");
}

function main() {
  checkBudgetConstants();
  checkScriptLoading();
  checkNewProjectGuidance();
  checkDeployConfirmationGuidance();
  checkDeployDialogGuidance();
  checkProjectInfoSource();
  console.log("issue_4517_vibe_publish_guidance: " + passed + " checks passed");
}

main();
