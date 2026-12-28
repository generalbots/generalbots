#!/usr/bin/env node
"use strict";
/* #4770 — Project creation must work when the suite shell has no HTMX global. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../..");
const html = fs.readFileSync(path.join(root, "botui/ui/suite/project/project.html"), "utf8");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/project/project-import.js"), "utf8");

assert.match(html, /id="new-project-btn"[\s\S]*?type="button"[\s\S]*?onclick="openNewProjectForm\(\)"/);
assert.match(html, /class="project-empty-actions"[\s\S]*?type="button"[\s\S]*?onclick="openNewProjectForm\(\)"/);
assert.doesNotMatch(html, /hx-get="\/api\/ui\/project\/new"/);

const start = source.indexOf("async function openNewProjectForm() {");
const end = source.indexOf("\nfunction showNewTaskForm", start);
assert.ok(start >= 0 && end > start, "project form opener remains isolated");
const modal = { innerHTML: "" };
const requests = [];
const context = {
  document: { getElementById: id => id === "project-modal" ? modal : null },
  fetch: async (url, options) => {
    requests.push({ url, options });
    return { ok: true, text: async () => "<form id='new-project-name'></form>" };
  },
  projectT: (_key, fallback) => fallback,
  projectAlert: () => { throw new Error("project form should not fail"); },
};
vm.runInNewContext(source.slice(start, end) + "\nthis.openNewProjectForm = openNewProjectForm;", context);

(async () => {
  await context.openNewProjectForm();
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, "/api/ui/project/new");
  assert.equal(requests[0].options.credentials, "same-origin");
  assert.equal(modal.innerHTML, "<form id='new-project-name'></form>");
  console.log("issue 4770 Project create button offline: PASS");
})().catch(error => {
  process.stderr.write(String(error.stack || error) + "\n");
  process.exitCode = 1;
});
