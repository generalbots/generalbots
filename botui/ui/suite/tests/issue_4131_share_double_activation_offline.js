#!/usr/bin/env node
"use strict";

/*
 * #4131 — Add submits one invitation, once.
 *
 * A slow response used to leave Add active: a double click, or Enter and a
 * click on the same Add, produced two identical POST bodies for the same
 * recipient, resource and role while the dialog showed no progress.
 *
 * This offline Node/VM regression loads the shipped collab-share.js over the
 * deterministic mini DOM and controlled fetch deferreds. It proves that a
 * repeated activation of the same invitation is a no-op, that Add is disabled
 * while the request is outstanding, that a failure restores the control and
 * keeps the draft for a deliberate retry, and that a late result for another
 * item neither re-enables nor blocks the current dialog.
 *
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4131_share_double_activation_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/js/collab-share.js";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail ? " — " + detail : ""));
}

function tick() {
  return new Promise((resolve) => setImmediate(resolve));
}

async function settle() {
  await tick();
  await tick();
}

function response(body) {
  return { ok: true, status: 200, statusText: "OK", json: () => Promise.resolve(body) };
}

function failure(message) {
  return {
    ok: false,
    status: 500,
    statusText: "Server Error",
    json: () => Promise.resolve({ error: message }),
  };
}

function boot() {
  const document = createDocument();
  const posts = [];
  function fetchImpl(url, options) {
    const method = (options && options.method) || "GET";
    if (method === "POST" && String(url) === "/api/collab/permissions") {
      let resolve;
      const promise = new Promise((done) => { resolve = done; });
      posts.push({ body: JSON.parse(options.body), resolve });
      return promise;
    }
    return Promise.resolve(response([]));
  }
  const window = {
    document,
    fetch: fetchImpl,
    location: { origin: "http://localhost:3000", hostname: "localhost", href: "" },
    localStorage: { getItem: () => null },
    sessionStorage: { getItem: () => null },
    productConfig: {},
    gbT: (key, fallback) => fallback || key,
  };
  const context = {
    window,
    document,
    fetch: fetchImpl,
    console,
    localStorage: window.localStorage,
    sessionStorage: window.sessionStorage,
    navigator: { clipboard: { writeText() {} } },
    setTimeout,
    clearTimeout,
  };
  vm.runInNewContext(fs.readFileSync(path.join(ROOT, MODULE), "utf8"), context, {
    filename: MODULE,
  });
  return { document, posts, share: window.GBCollabShare };
}

function field(app, id) {
  return app.document.getElementById(id);
}

function stage(app, email, role) {
  field(app, "gbs-email").value = email;
  if (role) field(app, "gbs-role").value = role;
}

function add(app) {
  return field(app, "gbs-add");
}

async function doubleActivationSendsOnePost() {
  const app = boot();
  app.share.open({ resourceType: "docs", resourceId: "doc-1", title: "Share Doc" });
  await settle();

  stage(app, "owner@example.invalid", "editor");
  const button = add(app);
  button.click();
  button.click();
  await tick();

  check(app.posts.length === 1, "a double activation sends exactly one POST", String(app.posts.length));
  check(button.disabled === true, "Add is disabled while the invitation is outstanding");
  const body = app.posts.length ? app.posts[0].body : {};
  check(body.grantee_id === "owner@example.invalid" && body.resource_id === "doc-1" &&
    body.role === "editor", "the single POST carries the staged invitation", JSON.stringify(body));
  check(field(app, "gbs-error").textContent === "",
    "the repeated activation never announces a second result");

  app.posts[0].resolve(response({ notification: { in_app: "created", email: "sent" } }));
  await settle();

  check(button.disabled === false, "Add is restored after the invitation succeeds");
  check(field(app, "gbs-email").value === "", "one success clears the recipient once");
  check(app.posts.length === 1, "settling the invitation sends no extra request");
}

async function failureRestoresControlAndAllowsRetry() {
  const app = boot();
  app.share.open({ resourceType: "slides", resourceId: "deck-1", title: "Share Deck" });
  await settle();

  stage(app, "retry@example.invalid", "viewer");
  const button = add(app);
  button.click();
  button.click();
  await tick();
  check(app.posts.length === 1, "the activation is guarded before the first answer arrives");

  app.posts[0].resolve(failure("Invitation failed"));
  await settle();

  check(button.disabled === false, "a failure restores Add for a deliberate retry");
  check(field(app, "gbs-email").value === "retry@example.invalid",
    "a failure keeps the entered address");
  check(field(app, "gbs-role").value === "viewer", "a failure keeps the chosen role");
  check(field(app, "gbs-error").textContent.indexOf("Invitation failed") !== -1,
    "the failure is reported once on its own dialog");

  button.click();
  button.click();
  await tick();
  check(app.posts.length === 2, "the retry sends exactly one new POST", String(app.posts.length));
  check(app.posts[1].body.grantee_id === "retry@example.invalid" &&
    app.posts[1].body.role === "viewer" && app.posts[1].body.resource_id === "deck-1",
    "the retry reuses the preserved draft", JSON.stringify(app.posts[1].body));

  app.posts[1].resolve(response({}));
  await settle();
  check(field(app, "gbs-email").value === "", "a successful retry clears the recipient once");
  check(button.disabled === false, "the control is usable after the retry settles");
}

async function anotherItemStaysUsableWhilePending() {
  const app = boot();
  app.share.open({ resourceType: "note", resourceId: "note-1", title: "Share Note One" });
  await settle();
  stage(app, "one@example.invalid", "editor");
  const button = add(app);
  button.click();
  await tick();
  check(app.posts.length === 1 && button.disabled === true, "Note One's invitation is outstanding");

  app.share.open({ resourceType: "note", resourceId: "note-2", title: "Share Note Two" });
  await settle();
  check(button.disabled === false, "another note's Share dialog can submit while One is pending");
  check(field(app, "gbs-email").value === "", "the pending note does not leak its recipient");

  stage(app, "two@example.invalid", "viewer");
  button.click();
  button.click();
  await tick();
  check(app.posts.length === 2, "Note Two sends its own single POST", String(app.posts.length));

  app.posts[0].resolve(response({}));
  await settle();
  check(button.disabled === true,
    "Note One's late result does not re-enable Add while Note Two is outstanding");

  app.posts[1].resolve(response({}));
  await settle();
  check(button.disabled === false, "Note Two's own settlement restores Add");
  check(field(app, "gbs-email").value === "", "Note Two clears its own recipient only");
}

async function reopeningSameItemDoesNotResubmit() {
  const app = boot();
  app.share.open({ resourceType: "task", resourceId: "task-1", title: "Share Task" });
  await settle();
  stage(app, "same@example.invalid", "editor");
  add(app).click();
  add(app).click();
  await tick();
  check(app.posts.length === 1, "the first activation starts the only request");

  app.share.open({ resourceType: "task", resourceId: "task-1", title: "Share Task" });
  await settle();
  check(field(app, "gbs-email").value === "same@example.invalid",
    "reopening the same task keeps the pending draft");
  add(app).click();
  await tick();
  check(app.posts.length === 1,
    "reopening the same task cannot resubmit the invitation still in flight",
    String(app.posts.length));

  app.posts[0].resolve(response({}));
  await settle();
  check(app.posts.length === 1, "the pending invitation settles without a duplicate");
  check(field(app, "gbs-error").textContent === "", "settling after reopen reports no error");
}

async function main() {
  await doubleActivationSendsOnePost();
  await failureRestoresControlAndAllowsRetry();
  await anotherItemStaysUsableWhilePending();
  await reopeningSameItemDoesNotResubmit();

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exit(1);
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
