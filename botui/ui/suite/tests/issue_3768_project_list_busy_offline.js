#!/usr/bin/env node
"use strict";

/*
 * #3768 — The Project sidebar list must not stay accessibility-busy after a
 * response, and a temporary failure must offer a working Retry.
 *
 * Runs the shipped project list loader (project-state_a.js + project-import.js)
 * in a Node vm against the suite mini_dom. The list starts exactly like
 * project.html: aria-busy="true". Asserts that every settled state clears the
 * flag, that failure renders Retry, that Retry reloads the same query, that a
 * stale query cannot settle a newer request or a reopened window, and that each
 * result is carried by exactly one live region (no nested double announcement).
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

const LIVE_ROLES = ["alert", "status", "log"];

/*
 * #3768 — a result must be carried by exactly one live region. Counts the
 * elements a screen reader would treat as live: an explicit polite/assertive
 * aria-live, or an implicit live role. aria-live="off" is not live, so the
 * list container being muted while its alert child renders counts once.
 */
function liveRegions(doc) {
  return doc.querySelectorAll("[aria-live],[role]").filter((el) => {
    const live = el.getAttribute("aria-live");
    if (live === "polite" || live === "assertive") return true;
    return LIVE_ROLES.indexOf(el.getAttribute("role")) !== -1;
  });
}

function liveRegionsContaining(doc, text) {
  return liveRegions(doc).filter((el) => el.textContent.indexOf(text) >= 0);
}

function assertAnnouncedOnce(doc, text, expected) {
  const live = liveRegionsContaining(doc, text);
  assert.strictEqual(live.length, 1, "exactly one live region may carry: " + text);
  if (expected) assert.strictEqual(live[0], expected, "the expected region carries: " + text);
  return live[0];
}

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
  await step("shipped markup has exactly one live region for the list", async () => {
    const html = read("botui/ui/suite/project/project.html");
    const match = /<div id="project-list"([^>]*)>([\s\S]*?)<\/div>/.exec(html);
    assert.ok(match, "project.html must ship #project-list");
    assert.ok(/aria-live="polite"/.test(match[1]), "the list container is the persistent polite live region");
    assert.ok(/aria-busy="true"/.test(match[1]), "the list still ships in its initial busy state");
    assert.ok(!/aria-live|role=/.test(match[2]), "the initial placeholder must not nest a second live region");
  });

  await step("success clears aria-busy and renders rows", async () => {
    const world = makeWorld(() =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(projects) })
    );
    await world.sandbox.loadProjectList("");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-item").length, 2);
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
    assert.strictEqual(world.list.getAttribute("aria-live"), "polite");
    assertAnnouncedOnce(world.doc, "Alpha", world.list);
  });

  await step("in-flight load is announced by the container alone", async () => {
    let resolve;
    const pending = new Promise((done) => { resolve = done; });
    const world = makeWorld(() => pending);
    const loading = world.sandbox.loadProjectList("alpha");

    assert.strictEqual(world.list.getAttribute("aria-busy"), "true");
    assert.strictEqual(world.list.getAttribute("aria-live"), "polite");
    assertAnnouncedOnce(world.doc, "Loading projects...", world.list);

    resolve({ ok: true, status: 200, json: () => Promise.resolve(projects) });
    await loading;
  });

  await step("empty account clears aria-busy and announces empty", async () => {
    const world = makeWorld(() =>
      Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve([]) })
    );
    await world.sandbox.loadProjectList("nothing");
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.ok(world.list.textContent.indexOf("No projects found") >= 0, world.list.textContent);
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
    assertAnnouncedOnce(world.doc, "No projects found", world.list);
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

    const failureLive = liveRegionsContaining(world.doc, "Failed to load projects");
    assert.strictEqual(failureLive.length, 1, "the failure text must be carried by exactly one live region");
    assert.strictEqual(failureLive[0].getAttribute("role"), "alert");
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-error[role=alert]").length, 1);
    assert.strictEqual(world.list.getAttribute("aria-live"), "off",
      "the container is muted while its alert carries the failure");

    fail = false;
    world.doc.querySelector(".project-list-retry").click();
    await flush();
    await flush();
    await flush();

    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.list.getAttribute("aria-live"), "polite");
    assert.strictEqual(world.doc.querySelector(".project-list-retry"), null);
    assert.strictEqual(world.doc.querySelectorAll("#project-list .project-list-item").length, 2);
    assert.strictEqual(world.requests[world.requests.length - 1], "/api/projects?q=alpha");
    assert.strictEqual(liveRegions(world.doc).length, 1,
      "the restored list is announced by the container alone");
    assert.strictEqual(liveRegions(world.doc)[0], world.list);
    assert.strictEqual(liveRegionsContaining(world.doc, "Failed to load projects").length, 0);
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

    const failureLive = liveRegionsContaining(world.doc, "Error loading projects");
    assert.strictEqual(failureLive.length, 1, "the network failure must be announced once");
    assert.strictEqual(failureLive[0].getAttribute("role"), "alert");
    assert.strictEqual(world.list.getAttribute("aria-live"), "off");

    fail = false;
    world.doc.querySelector(".project-list-retry").click();
    await flush();
    await flush();
    await flush();
    assert.strictEqual(world.list.getAttribute("aria-busy"), "false");
    assert.strictEqual(world.list.getAttribute("aria-live"), "polite");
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

    const expiredLive = liveRegionsContaining(world.doc, "session expired");
    assert.strictEqual(expiredLive.length, 1);
    assert.strictEqual(expiredLive[0].getAttribute("role"), "alert");
    assert.strictEqual(world.list.getAttribute("aria-live"), "off");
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
    assert.strictEqual(nextList.getAttribute("aria-live"), "polite", "the next window keeps its own live region");
    assert.strictEqual(nextList.querySelectorAll(".project-list-item").length, 0);
    assert.strictEqual(world.doc.querySelectorAll("[role=alert]").length, 0,
      "a request that outlived its window must not announce into the new one");
  });

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failures.length) {
    console.error("\nFailures:\n- " + failures.join("\n- "));
    process.exitCode = 1;
  }
})();
