#!/usr/bin/env node
"use strict";

/*
 * #4123 — a canceled invitation draft belongs to the item that owned it.
 *
 * Type a recipient, role and transfer fields for Alpha, cancel the dialog,
 * then open Share for Beta: Beta must start empty and no Alpha invitation may
 * be submitted. Switching items without closing resets the same fields, while
 * a failed invitation stays on its item so the draft can be retried.
 *
 * Offline Node/VM regression over the shipped collab-share.js with the
 * deterministic mini DOM and controlled fetch deferreds. No server, browser,
 * database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_4123_collab_share_reset_offline.js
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

function response(body) {
  return {
    ok: true,
    status: 200,
    statusText: "OK",
    json: () => Promise.resolve(body),
  };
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
    if (method === "POST" && String(url).indexOf("/api/collab/permissions") === 0) {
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

function values(app) {
  return {
    email: field(app, "gbs-email").value,
    role: field(app, "gbs-role").value,
    linkRole: field(app, "gbs-link-role").value,
    emailLinkTo: field(app, "gbs-email-link-to").value,
    newOwner: field(app, "gbs-new-owner").value,
  };
}

function assertEmpty(app, label) {
  const draft = values(app);
  check(draft.email === "", label + " starts with an empty recipient", draft.email);
  check(draft.role === "editor", label + " starts with the default role", draft.role);
  check(draft.linkRole === "viewer" && draft.emailLinkTo === "" && draft.newOwner === "",
    label + " starts with empty link and transfer fields", JSON.stringify(draft));
}

async function cancelResetsDraft() {
  const app = boot();
  app.share.open({ resourceType: "docs", resourceId: "alpha", title: "Share Alpha" });
  await tick();
  field(app, "gbs-email").value = "alpha@example.invalid";
  field(app, "gbs-role").value = "commenter";
  field(app, "gbs-link-role").value = "editor";
  field(app, "gbs-email-link-to").value = "mail@example.invalid";
  field(app, "gbs-new-owner").value = "owner@example.invalid";
  check(field(app, "gbs-email").value !== "", "Alpha staged a recipient before cancel");

  app.document.querySelector(".gbs-close").click();
  check(field(app, "gbs-email").value === "", "cancel clears the recipient immediately");
  check(field(app, "gbs-role").value === "editor", "cancel restores the default role");
  check(values(app).linkRole === "viewer" && values(app).emailLinkTo === "" &&
    values(app).newOwner === "", "cancel clears the independent transfer and link drafts");

  app.share.open({ resourceType: "docs", resourceId: "beta", title: "Share Beta" });
  await tick();
  assertEmpty(app, "Beta");
  check(app.posts.length === 0, "the canceled Alpha draft never submits an invitation");
}

async function switchingResetsDraft() {
  const app = boot();
  app.share.open({ resourceType: "slides", resourceId: "deck-a", title: "Share Deck A" });
  await tick();
  field(app, "gbs-email").value = "alpha@example.invalid";
  field(app, "gbs-role").value = "commenter";

  app.share.open({ resourceType: "slides", resourceId: "deck-b", title: "Share Deck B" });
  await tick();
  assertEmpty(app, "Deck B");
  check(app.posts.length === 0, "switching decks never submits the previous deck's draft");
}

async function cancelWhileInvitePending() {
  const app = boot();
  app.share.open({ resourceType: "task", resourceId: "task-a", title: "Share Task A" });
  await tick();
  field(app, "gbs-email").value = "alpha@example.invalid";
  field(app, "gbs-role").value = "commenter";
  field(app, "gbs-add").click();
  await tick();
  check(app.posts.length === 1, "Task A's invitation is in flight");

  app.share.open({ resourceType: "task", resourceId: "task-b", title: "Share Task B" });
  field(app, "gbs-email").value = "beta@example.invalid";
  await tick();
  app.posts[0].resolve(response({}));
  await tick();
  await tick();

  check(app.posts.length === 1, "no second invitation is submitted for Task B");
  check(app.posts[0].body.resource_id === "task-a", "the only request belongs to Task A");
  check(field(app, "gbs-email").value === "beta@example.invalid",
    "Task A's late result never clears Task B's deliberate draft");
}

async function failedInviteRetriesOnSameItem() {
  const app = boot();
  app.share.open({ resourceType: "note", resourceId: "note-1", title: "Share Note" });
  await tick();
  field(app, "gbs-email").value = "gamma@example.invalid";
  field(app, "gbs-role").value = "viewer";
  field(app, "gbs-add").click();
  await tick();
  check(app.posts.length === 1, "the invitation to Gamma is in flight");
  app.posts[0].resolve(failure("Invitation failed"));
  await tick();

  check(field(app, "gbs-email").value === "gamma@example.invalid",
    "a failed invitation keeps its recipient for retry");
  check(field(app, "gbs-role").value === "viewer", "a failed invitation keeps its role");
  check(field(app, "gbs-error").textContent.indexOf("Invitation failed") !== -1,
    "the failure is reported on its original item");

  field(app, "gbs-add").click();
  await tick();
  check(app.posts.length === 2, "retrying sends a second invitation");
  check(app.posts[1].body.resource_id === "note-1" &&
    app.posts[1].body.grantee_id === "gamma@example.invalid" &&
    app.posts[1].body.role === "viewer", "the retry uses the preserved draft on the same item");
  app.posts[1].resolve(response({}));
  await tick();
  await tick();
  check(field(app, "gbs-email").value === "", "a successful retry clears the recipient");
}

async function main() {
  await cancelResetsDraft();
  await switchingResetsDraft();
  await cancelWhileInvitePending();
  await failedInviteRetriesOnSameItem();

  console.log("\n" + passed + " passed, " + failed + " failed");
  if (failed) process.exit(1);
}

main().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
