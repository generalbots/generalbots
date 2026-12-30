#!/usr/bin/env node
"use strict";

/* #4467 — exercise the actual new-project submit flow for blank and supplied
 * internal Apps briefs, including whether it starts a follow-up agent run. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync("botui/ui/suite/vibe/vibe-new-project.js", "utf8");

async function submitBrief(description) {
  const handlers = new Map();
  const elements = Object.create(null);
  const makeElement = id => elements[id] || (elements[id] = {
    id, value: "", textContent: "", innerHTML: "", style: {}, dataset: {},
    disabled: false, addEventListener(type, callback) { handlers.set(`${id}:${type}`, callback); },
    setAttribute() {}, removeAttribute() {}, focus() {},
    querySelectorAll(selector) {
      if (selector === ".vibe-np-kind") return kinds;
      return [];
    },
  });
  const kinds = [0, 1, 2].map(index => ({
    dataset: { kind: String(index) }, classList: { toggle() {} },
    addEventListener(type, callback) { handlers.set(`kind${index}:${type}`, callback); },
  }));
  const modal = makeElement("vibeNewProjectModal");
  const starts = [];
  const payloads = [];
  const document = {
    getElementById: makeElement,
    querySelector() { return null; },
    querySelectorAll() { return []; },
    createElement() { return { set textContent(value) { this.innerText = value; }, get innerHTML() { return this.innerText || ""; } }; },
    dispatchEvent() {},
  };
  const window = {
    location: { search: "" }, scrollY: 0, scrollTo() {},
    VibeRun: { start(intent) { starts.push(intent); return Promise.resolve(); } },
  };
  const context = {
    window, document, CustomEvent: function () {},
    vibeAuthFetch: async (_url, options) => {
      payloads.push(JSON.parse(options.body));
      return { ok: true, status: 200, json: async () => ({ success: true, project: { id: "p1", name: "brief-test" } }) };
    },
    applyProjectSelection() {}, vibeAddMsg() {},
    String, Object, Array, Promise, RegExp, parseInt,
  };
  vm.runInNewContext(source, context, { filename: "vibe-new-project.js" });
  window.VibeNewProject.open();
  await handlers.get("kind2:click").call(kinds[2]);
  makeElement("vnpName").value = "brief-test";
  makeElement("vnpDesc").value = description;
  handlers.get("vnpDesc:input").call(makeElement("vnpDesc"));
  await window.VibeNewProject.submit();
  await Promise.resolve();
  return { starts, payloads, modal };
}

(async () => {
  const blank = await submitBrief("   ");
  assert.equal(blank.payloads.length, 1, "blank brief creates the project once");
  assert.equal(blank.payloads[0].project_type, "apps", "blank submission is an Apps project");
  assert.equal(blank.payloads[0].source_control, "git", "blank submission uses Internal source control");
  assert.equal(blank.payloads[0].description, null, "whitespace brief is submitted as empty");
  assert.equal(blank.starts.length, 0, "blank brief does not start a second agent run");

  const supplied = await submitBrief("Build an invoice generator");
  assert.equal(supplied.payloads.length, 1, "supplied brief creates the project once");
  assert.equal(supplied.starts.length, 1, "supplied brief starts one continuation");
  assert.match(supplied.starts[0], /Build an invoice generator/);
  assert.match(supplied.starts[0], /starter files already created/);
  console.log("issue 4467 internal Apps brief wizard submit: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
