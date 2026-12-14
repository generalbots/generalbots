#!/usr/bin/env node
"use strict";

/*
 * #3768 — The Project sidebar list must not stay accessibility-busy after a
 * response, and a temporary failure must offer a working Retry.
 *
 * Runs the shipped project list loader (project-state_a.js + project-import.js)
 * in a Node vm against the suite mini_dom. The list starts exactly like
 * project.html: aria-busy="true". Asserts that every settled state clears the
 * flag, that failure renders Retry, that Retry reloads the same query, and that
 * a stale query cannot settle a newer request or a reopened window.
 *
 * Run: node botui/ui/suite/tests/issue_3768_project_list_busy_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

let passed = 0;
let failed = 0;
const failures = [];

async function step(label, fn) {
  try {
    await fn();
    passed += 1;
    console.log("PASS " + label);
  } catch (error) {
    failed += 1;
    failures.push(label + (error && error.message ? " — " + error.message : ""));
    console.error("FAIL " + label + (error && error.message ? " — " + error.message : ""));
  }
}

function makeWorld(fetchImpl) {
  const doc = createDocument();
  // Keep the module's boot hook dormant: the test drives loadProjectList so
  // each response can be inspected in isolation.
  doc.readyState = "loading";

  const list = doc.createElement("div");
  list.setAttribute("id", "project-list");
  list.setAttribute("aria-live", "polite");
  list.setAttribute("aria-busy", "true");
  doc.body.appendChild(list);

  const requests = [];
  const sandbox = {
    console,
    JSON,
    Date,
    Math,
    Object,
    Array,
    String,
    Number,
    Boolean,
    Error,
    RegExp,
    Promise,
    parseInt,
    parseFloat,
    isNaN,
    encodeURIComponent,
    setTimeout,
    clearTimeout,
    document: doc,
    location: { pathname: "/suite/desktop.html", search: "", hash: "", href: "" },
    fetch(url) {
      requests.push(String(url));
      return fetchImpl(String(url));
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);

  for (const file of [
    "botui/ui/suite/project/project-state_a.js",
    "botui/ui/suite/project/project-import.js",
  ]) {
    vm.runInContext(read(file), sandbox, { filename: path.basename(file) });
  }

  return { sandbox, doc, list, requests };
}

const projects = [
  { id: "p-1", name: "Alpha", status: "active" },
  { id: "p-2", name: "Beta", status: "planning" },
];

(async function run() {
  await step("success clears aria-busy and renders rows", async () => {
    const world = makeWorld(() =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(projects) })
    );
    await world.sandbox.loadProjectList("");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-item").length, 2);
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
  });

  await step("empty account clears aria-busy and announces empty", async () => {
    const world = makeWorld(() =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([]) })
    );
    await world.sandbox.loadProjectList("nothing");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("No projects found") >= 0, world.list.textContent);
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
  });

  await step("HTTP failure clears aria-busy and offers Retry", async () => {
    let fail = true;
    const world = makeWorld(() =>
      fail
        ? Promise.resolve({ ok: false, status: 503 })
        : Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(projects) })
    );
    await world.sandbox.loadProjectList("alpha");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("Failed to load projects") >= 0, world.list.textContent);
    assert.ok(world.doc.querySelector(".project-list-retry"), "an error response must offer Retry");

    fail = false;
    world.doc.querySelector(".project-list-retry").click();
    await flush();
    await flush();
    await flush();

    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-item").length, 2);
    assert.strictEqual(world.requests[world.requests.length - 1], "/api/projects?q=alpha");
  });

  await step("network error clears aria-busy and Retry still works", async () => {
    let fail = true;
    const world = makeWorld(() =>
      fail
        ? Promise.reject(new Error("offline"))
        : Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(projects) })
    );
    await world.sandbox.loadProjectList("");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("Error loading projects") >= 0, world.list.textContent);

    fail = false;
    world.doc.querySelector(".project-list-retry").click();
    await flush();
    await flush();
    await flush();
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-item").length, 2);
  });

  await step("expired session clears aria-busy and offers Sign in", async () => {
    const world = makeWorld(() =>
      Promise.resolve({ ok: false, status: 401 })
    );
    await world.sandbox.loadProjectList("");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("session expired") >= 0, world.list.textContent);
    assert.ok(world.doc.querySelector(".project-list-sign-in"), "401 must offer the sign-in flow");
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
  });

  await step("a stale query cannot clear the newer request's busy state", async () => {
    let resolveOld;
    let resolveNew;
    const oldResponse = new Promise((resolve) => { resolveOld = resolve; });
    const newResponse = new Promise((resolve) => { resolveNew = resolve; });
    const world = makeWorld((url) => (url.indexOf("q=old") >= 0 ? oldResponse : newResponse));

    world.sandbox.loadProjectList("old");
    world.sandbox.loadProjectList("new");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "true");

    resolveOld({ ok: true, status: 200, json: () => Promise.resolve([{ id: "p-old", name: "Old project" }]) });
    await flush();
    await flush();
    assert.strictEqual(world.list.getAttribute("aria-busy"), "true", "the old request must not clear the busy state of the new one");
    assert.ok(world.list.textContent.indexOf("Old project") < 0, "the old rows must not replace the newer query");

    resolveNew({ ok: true, status: 200, json: () => Promise.resolve([{ id: "p-new", name: "New project" }]) });
    await flush();
    await flush();
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("New project") >= 0, world.list.textContent);
  });

  await step("closing Project leaves no completion on the next window's list", async () => {
    let resolveOld;
    const oldResponse = new Promise((resolve) => { resolveOld = resolve; });
    const world = makeWorld(() => oldResponse);

    world.sandbox.loadProjectList("old");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "true");

    world.list.remove();
    const nextList = world.doc.createElement("div");
    nextList.setAttribute("id", "project-list");
    nextList.setAttribute("aria-live", "polite");
    nextList.setAttribute("aria-busy", "true");
    world.doc.body.appendChild(nextList);

    resolveOld({ ok: true, status: 200, json: () => Promise.resolve(projects) });
    await flush();
    await flush();

    assert.strictEqual(nextList.getAttribute("aria-busy"), "true", "the closed window keeps its own initial busy state");
    assert.strictEqual(nextList.querySelectorAll(".project-list-item").length, 0);
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
