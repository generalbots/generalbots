#!/usr/bin/env node
"use strict";

/*
 * #3918 — New Project lost the selected framework when the user changed the
 * source control (Python -> Node) because the draft did not own the runtime.
 *
 * Uses the shipped vibe-new-project.js with the real mini DOM parser so the
 * test changes actual radio/select inputs and inspects the submitted payload.
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3918_vibe_new_project_framework_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const SUITE = path.resolve(__dirname, "..");
const MODULE = path.join(SUITE, "vibe", "vibe-new-project.js");
let passed = 0;

function check(cond, label) {
  assert.ok(cond, label);
  passed += 1;
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 12); i += 1) chain = chain.then(() => Promise.resolve());
  return chain;
}

function boot() {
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
    gbT: (key, fallback, params) => {
      let text = fallback === undefined ? key : String(fallback);
      Object.keys(params || {}).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
      return text;
    },
    CustomEvent: function (type, init) { this.type = type; this.detail = init && init.detail; },
    console: console,
    vibeAuthFetch: (url, options) => {
      calls.push({ url: url, options: options || {}, body: options && options.body ? JSON.parse(options.body) : null });
      return Promise.resolve({
        ok: true,
        status: 200,
        json: () => Promise.resolve({ success: true, project: { id: "p1" } }),
      });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(MODULE, "utf8"), sandbox, { filename: "vibe-new-project.js" });
  sandbox.VibeNewProject.open();
  return { sandbox, document, modal, calls };
}

function setRadio(document, name, value) {
  const input = document.querySelector('input[name="' + name + '"][value="' + value + '"]');
  check(!!input, "radio " + name + "=" + value + " exists");
  input.checked = true;
  input.dispatchEvent({ type: "change", target: input });
  return input;
}

function selectedFramework(document) {
  const select = document.getElementById("vnpFramework");
  check(!!select, "framework selector exists");
  const selected = select.querySelector("option[selected]");
  return selected ? selected.getAttribute("value") : "";
}

async function scenario(kindId, framework, sourceSequence) {
  const ctx = boot();
  const document = ctx.document;
  document.querySelector('.vibe-np-kind[data-kind="' + kindId + '"]').click();
  const name = document.getElementById("vnpName");
  name.value = "field-app";
  name.dispatchEvent({ type: "input", target: name });
  const desc = document.getElementById("vnpDesc");
  desc.value = "a small field app";
  desc.dispatchEvent({ type: "input", target: desc });
  check(document.querySelector('label[for="vnpFramework"]') !== null, "the framework selector has an associated label");
  let select = document.getElementById("vnpFramework");
  check(!!select, "the selected kind offers a framework selector");
  select.value = framework;
  select.dispatchEvent({ type: "change", target: select });
  check(document.getElementById("vnpRuntimeSummary").textContent.indexOf(framework) !== -1,
    "the creation summary shows the selected runtime");

  for (const source of sourceSequence) {
    const input = setRadio(document, "vnp-source", source);
    check(ctx.document.activeElement === input || ctx.document.activeElement === document.querySelector('input[name="vnp-source"][value="' + source + '"]'),
      "the source control keeps focus after its dependent controls render");
    check(selectedFramework(document) === framework, "changing source to " + source + " keeps " + framework);
    if (source === "import" || source === "github") {
      const urlInput = document.getElementById("vnpCloneUrl");
      check(!!urlInput, "the repo URL field appears for " + source);
      if (urlInput) {
        urlInput.value = "https://example.test/repo.git";
        urlInput.dispatchEvent({ type: "input", target: urlInput });
      }
    }
  }
  ctx.sandbox.scrollY = 140;
  setRadio(document, "vnp-tier", "large");
  check(ctx.sandbox.scrollY === 140, "a tier change keeps the scroll position");
  check(selectedFramework(document) === framework, "a tier change keeps " + framework);
  check(document.getElementById("vnpRuntimeSummary").textContent.indexOf(framework) !== -1,
    "the summary survives tier and source changes");

  document.getElementById("vnpCreateBtn").click();
  await flush();
  const createCall = ctx.calls.find((call) => call.url === "/api/vibe/projects");
  check(!!createCall, "Create posts the project request");
  check(createCall.body.framework === framework, "the captured create payload keeps framework " + framework);
  const lastSource = sourceSequence[sourceSequence.length - 1];
  check(createCall.body.source_control === (lastSource === "internal" ? "git" : lastSource),
    "the source control is the last selected option");
  check(createCall.body.clone_url === "https://example.test/repo.git", "the clone URL is submitted");
  check(createCall.body.payload.env_tier === "large", "the selected tier is submitted");
  return ctx;
}

async function main() {
  await scenario("2", "python", ["import", "internal", "github"]);
  await scenario("2", "node", ["import"]);
  await scenario("1", "htmx", ["import"]);

  // Switching Apps -> Website explains the runtime change and returning restores Python.
  const ctx = boot();
  const document = ctx.document;
  document.querySelector('.vibe-np-kind[data-kind="2"]').click();
  let select = document.getElementById("vnpFramework");
  select.value = "python";
  select.dispatchEvent({ type: "change", target: select });
  document.querySelector('.vibe-np-kind[data-kind="1"]').click();
  check(selectedFramework(document) === "htmx", "Website switches to htmx");
  const notice = document.getElementById("vnpRuntimeNotice");
  check(!!notice && /Python is not available for Website/.test(notice.textContent) && /Returning to Apps restores Python/.test(notice.textContent),
    "the incompatible kind switch explains the runtime change");
  document.querySelector('.vibe-np-kind[data-kind="2"]').click();
  check(selectedFramework(document) === "python", "returning to Apps restores Python");

  console.log("issue_3918_vibe_new_project_framework: " + passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
