"use strict";
// #4132 — a late invitation response must not erase the next recipient.
// Run: node botui/tests/issue_4132_invite_draft.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..");
const SOURCE = path.join(ROOT, "ui", "suite", "js", "collab-share.js");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function settle() {
  return new Promise((resolve) => setImmediate(resolve));
}

function deferred() {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
}

function ok(body) {
  return { ok: true, status: 200, statusText: "OK", json: () => Promise.resolve(body) };
}

function failure(message) {
  return { ok: false, status: 500, statusText: "Server Error", json: () => Promise.resolve({ error: message }) };
}

function createServer() {
  const resources = new Map();
  const posts = [];

  function bucket(type, id) {
    const key = type + ":" + id;
    if (!resources.has(key)) resources.set(key, { grants: [], links: [] });
    return resources.get(key);
  }

  function fetchImpl(endpoint, options) {
    const method = (options && options.method) || "GET";
    const url = new URL(endpoint, "http://localhost");
    const type = url.searchParams.get("resource_type");
    const id = url.searchParams.get("resource_id");
    if (method === "GET" && url.pathname === "/api/collab/permissions") {
      return Promise.resolve(ok(bucket(type, id).grants.slice()));
    }
    if (method === "GET" && url.pathname === "/api/collab/links") {
      return Promise.resolve(ok(bucket(type, id).links.slice()));
    }
    if (method === "POST" && url.pathname === "/api/collab/permissions") {
      const post = deferred();
      posts.push({ body: JSON.parse(options.body), resolve: post.resolve });
      return post.promise;
    }
    return Promise.resolve(ok([]));
  }

  return { bucket, posts, fetch: fetchImpl };
}

function createHarness() {
  const document = createDocument();
  const server = createServer();
  const sandbox = {
    document,
    console,
    JSON,
    Object,
    Array,
    String,
    Math,
    Date,
    Number,
    Promise,
    URL,
    setTimeout,
    clearTimeout,
    localStorage: { getItem: () => null },
    sessionStorage: { getItem: () => null },
    navigator: {},
    fetch: server.fetch,
    location: { hostname: "localhost", origin: "http://localhost" }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, { filename: SOURCE });
  check(!!sandbox.GBCollabShare, "module exposes GBCollabShare");
  return { window: sandbox, document, server };
}

function text(harness, id) {
  const node = harness.document.getElementById(id);
  return node ? node.textContent : "";
}

function invite(harness, email, role) {
  const input = harness.document.getElementById("gbs-email");
  input.value = email;
  if (role) harness.document.getElementById("gbs-role").value = role;
  harness.document.getElementById("gbs-add").click();
  return input;
}

function type(harness, value) {
  const input = harness.document.getElementById("gbs-email");
  input.value = value;
  input.dispatchEvent({ type: "input", target: input });
  return input;
}

async function main() {
  // A late success for A leaves the recipient B being typed untouched and A's
  // row visible in the list.
  {
    const harness = createHarness();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-1", title: "Doc" });
    await settle();
    invite(harness, "a@example.com", "editor");
    await settle();
    check(harness.server.posts.length === 1, "submitting A sends one request");
    const typed = type(harness, "b@example.com");
    harness.server.bucket("docs", "doc-1").grants.push(
      { grantee_id: "a@example.com", grantee_type: "user", role: "editor" }
    );
    harness.server.posts[0].resolve(ok({ notification: { in_app: "created", email: "sent" } }));
    await settle();
    await settle();
    check(typed.value === "b@example.com", "a late response for A keeps B in the field", typed.value);
    const list = text(harness, "gbs-list");
    check(list.includes("a@example.com"), "A's row is rendered after the response", list);
    check(list.split("a@example.com").length - 1 === 1, "A appears exactly once", list);
    check(harness.document.getElementById("gbs-error").style.display === "none", "no error is shown");
  }

  // An unchanged draft is still cleared when its own response arrives.
  {
    const harness = createHarness();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-2", title: "Doc" });
    await settle();
    const input = invite(harness, "c@example.com", "viewer");
    await settle();
    harness.server.bucket("docs", "doc-2").grants.push(
      { grantee_id: "c@example.com", grantee_type: "user", role: "viewer" }
    );
    harness.server.posts[0].resolve(ok({}));
    await settle();
    await settle();
    check(input.value === "", "an untouched draft is cleared by its own response", input.value);
    check(text(harness, "gbs-list").includes("c@example.com"), "C's row is rendered");
  }

  // A role change after submitting A still keeps B.
  {
    const harness = createHarness();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-3", title: "Doc" });
    await settle();
    invite(harness, "d@example.com", "editor");
    await settle();
    const typed = type(harness, "e@example.com");
    harness.document.getElementById("gbs-role").value = "commenter";
    harness.server.posts[0].resolve(ok({}));
    await settle();
    await settle();
    check(typed.value === "e@example.com", "a role change keeps the next recipient");
  }

  // A failure for A must not erase B.
  {
    const harness = createHarness();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-4", title: "Doc" });
    await settle();
    invite(harness, "f@example.com", "editor");
    await settle();
    const typed = type(harness, "g@example.com");
    harness.server.posts[0].resolve(failure("Invitation failed"));
    await settle();
    check(typed.value === "g@example.com", "an error for A keeps B in the field", typed.value);
    check(text(harness, "gbs-error").includes("Invitation failed"), "A's error is still reported");
  }

  // Reopening the dialog on another item makes A's response stale.
  {
    const harness = createHarness();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-5", title: "One" });
    await settle();
    invite(harness, "h@example.com", "editor");
    await settle();
    harness.window.GBCollabShare.open({ resourceType: "docs", resourceId: "doc-6", title: "Two" });
    const typed = type(harness, "i@example.com");
    await settle();
    const before = text(harness, "gbs-list");
    harness.server.bucket("docs", "doc-5").grants.push(
      { grantee_id: "h@example.com", grantee_type: "user", role: "editor" }
    );
    harness.server.posts[0].resolve(ok({}));
    await settle();
    await settle();
    check(typed.value === "i@example.com", "a response for the previous dialog keeps the new draft");
    check(text(harness, "gbs-list") === before, "the previous dialog's result does not replace the new list");
  }

  if (failed) {
    console.error("\n" + failed + " check(s) failed, " + passed + " passed");
    process.exit(1);
  }
  console.log(passed + " checks passed");
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
