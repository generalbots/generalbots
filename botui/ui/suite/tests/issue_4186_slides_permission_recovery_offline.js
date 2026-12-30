#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline permission-change / revocation recovery contracts for Slides.
 *
 * Covers: a 403 element write keeps the local draft and never reloads/replaces
 * the open deck; a 403 save/rename reports the honest permission refusal (not
 * "no server copy yet") while keeping the title/draft dirty; shared-link
 * revocation clears the reader on 401/403/404/410; the server only lets owners
 * and editors write, protects the owner grant from revoke, transfers ownership
 * atomically, and upserts role changes; the share dialog revokes/updates
 * without optimistic mutation and surfaces failures.
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_permission_recovery_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const H = require("./shared_ui_harness.js");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(SUITE, "..", "..", "..");
let passed = 0;
const failures = [];

function check(condition, label) {
  if (condition) {
    passed += 1;
    return;
  }
  failures.push(label);
  console.error("FAIL " + label);
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function tick(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms || 20); });
}

function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); },
    text: function () { return Promise.resolve(JSON.stringify(body)); },
  });
}

function findNodes(node, predicate, out) {
  const list = out || [];
  if (!node) return list;
  if (predicate(node)) list.push(node);
  (node.children || []).forEach(function (child) { findNodes(child, predicate, list); });
  return list;
}

async function testElementDeniedKeepsDraft() {
  const doc = H.makeDocument();
  const root = doc.createElement("div");
  root.setAttribute("data-gb-app", "slides");
  doc.body.appendChild(root);
  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    return null;
  };
  doc.querySelectorAll = function () { return []; };

  const calls = { toasts: [], markDirty: 0, reloads: [], fetch: [] };
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  raw.getSlidesPresentationId = function () { return "deck-4186"; };
  raw.siT = function (key, fallback) { return fallback || key; };
  raw.GBToasts = {
    show: function (title, body, kind) { calls.toasts.push({ title: title, body: body, kind: kind }); },
  };
  raw.GBSlidesClose = { markDirty: function () { calls.markDirty += 1; } };
  raw.loadDeckById = function (id) { calls.reloads.push(id); return Promise.resolve({ ok: true }); };
  raw.recordSlidesEdit = function () {};
  raw.recordSlidesSnapshot = function () {};
  raw.fetch = function (input, init) {
    const url = typeof input === "string" ? input : (input && input.url) || "";
    const method = String((init && init.method) || "GET").toUpperCase();
    calls.fetch.push({ url: url, method: method, body: init && init.body });
    if (url.indexOf("/api/slides/element/update") === 0) {
      return jsonResponse(403, {
        error: "This share does not allow this action",
        code: "slides_acl_denied",
        reason: "insufficient-role",
      });
    }
    return jsonResponse(200, { success: true });
  };

  H.load(path.join("slides", "modules", "01_state.js"), sandbox);
  H.load(path.join("slides", "modules", "03_canvas.js"), sandbox);

  const canvas = doc.createElement("div");
  canvas.className = "sl-canvas";
  canvas.dataset.slideId = "0";
  const el = doc.createElement("div");
  el.className = "sl-element";
  el.dataset.id = "el-4186";
  el.dataset.type = "text";
  el.style.left = "321px";
  el.style.top = "40px";
  el.style.width = "200px";
  el.style.height = "60px";
  canvas.appendChild(el);
  raw.SlideCanvas.canvas = canvas;
  raw.SlideCanvas.selectedId = "el-4186";

  const result = await raw.SlideCanvas.persistElement(el, null, { x: true }, { left: "10px" });
  await tick(10);

  check(!!result && result.denied === true && result.status === 403,
    "element 403 returns a typed denied result");
  check(el.style.left === "321px",
    "element 403 keeps the local canvas edit instead of restoring/discarding it");
  check(calls.reloads.length === 0,
    "element 403 never reloads the deck over the local draft");
  check(calls.fetch.length === 1 &&
    calls.fetch[0].url === "/api/slides/element/update" &&
    calls.fetch[0].method === "POST",
    "element 403 makes no follow-up mutation or read request");
  check(calls.markDirty === 1,
    "element 403 marks the deck dirty so close/copy paths retain the draft");
  check(calls.toasts.length === 1 &&
    calls.toasts[0].title === "Read-only" &&
    calls.toasts[0].body === "This share does not allow editing.",
    "element 403 reports the honest read-only refusal");
}

async function testSaveDeniedHonestError() {
  const doc = H.makeDocument();
  const root = doc.createElement("div");
  root.setAttribute("data-gb-app", "slides");
  doc.body.appendChild(root);
  const title = doc.createElement("input");
  title.id = "presTitle";
  title.value = "Renamed deck";
  const status = doc.createElement("span");
  status.id = "saveStatus";
  root._map["#presTitle"] = title;
  root._map["#saveStatus"] = status;
  root.appendChild(title);
  root.appendChild(status);
  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    return null;
  };
  doc.querySelectorAll = function () { return []; };

  const calls = { fetch: [] };
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  raw.getSlidesPresentationId = function () { return "deck-4186"; };
  raw.gbSlidesDeckMeta = function () {
    return {
      id: "deck-4186",
      persisted: true,
      saveTarget: { bucket: "gbo", path: "users/u1/presentations/deck-4186.pptx", in_place: true },
    };
  };
  raw.fetch = function (input, init) {
    const url = typeof input === "string" ? input : (input && input.url) || "";
    calls.fetch.push({ url: url, method: (init && init.method) || "GET", body: init && init.body });
    if (url === "/api/slides/save") {
      return jsonResponse(403, {
        error: "This share does not allow this action",
        code: "slides_acl_denied",
        reason: "insufficient-role",
      });
    }
    return jsonResponse(200, { success: true });
  };

  H.load(path.join("slides", "modules", "01b_save_close.js"), sandbox);
  const close = raw.GBSlidesClose;
  check(!!close && typeof close.flush === "function", "GBSlidesClose is available");

  title._listeners.input.forEach(function (handler) {
    handler({ target: title });
  });
  await close.flush();
  await tick(10);

  check(title.value === "Renamed deck",
    "denied save keeps the edited title/draft in place");
  check(close.notPersisted() === true && close.hasUnsaved() === true,
    "denied save remains marked unsaved");
  const statusText = String(status.textContent || "");
  check(statusText === "You do not have permission to save this presentation. Nothing was overwritten.",
    "denied save reports the honest permission refusal: " + statusText);
  check(statusText.indexOf("no server copy yet") < 0,
    "denied save never claims the deck is local-only");
  check(calls.fetch.filter(function (call) {
    return call.url === "/api/slides/save" && call.method === "POST";
  }).length === 1,
    "denied save posts once and does not silently retry");
}

async function testSharedLinkRevocation() {
  const doc = H.makeDocument();
  const node = {
    hidden: false,
    children: [{ tagName: "SPAN" }],
    get firstChild() { return this.children[0] || null; },
    removeChild: function (child) {
      const index = this.children.indexOf(child);
      if (index >= 0) this.children.splice(index, 1);
    },
  };
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  H.load(path.join("js", "shared-link-guard.js"), sandbox);

  const guard = raw.GBSharedLink;
  check(!!guard && typeof guard.check === "function" && typeof guard.watch === "function",
    "shared-link guard exposes check/watch");

  const token = guard.tokenFromSearch("?link=abc%20def&x=1");
  check(token === "abc def", "share token is extracted and decoded");
  check(guard.tokenFromSearch("?x=1") === "", "missing share token yields empty");

  for (const code of [401, 403, 404, 410]) {
    let revoked = 0;
    let rendered = 0;
    const ok = await guard.check({
      token: "share-token",
      endpoint: "/api/slides/shared/",
      fetch: function () { return jsonResponse(code, { error: "gone" }); },
      onRevoked: function () { revoked += 1; guard.clear(node); },
      onDocument: function () { rendered += 1; },
    });
    check(ok === false && revoked === 1 && rendered === 0,
      "share status " + code + " revokes and never renders content");
    check(node.hidden === true && node.children.length === 0,
      "share status " + code + " clears the visible deck");
  }
  {
    let revoked = 0;
    const ok = await guard.check({
      token: "live-token",
      endpoint: "/api/slides/shared/",
      fetch: function () { return jsonResponse(200, { name: "Deck", slides: [] }); },
      onRevoked: function () { revoked += 1; },
    });
    check(ok === true && revoked === 0, "a live share link stays readable");
  }
  check(read("botui/ui/suite/slides/shared.html").indexOf("shared-link-guard.js") >= 0 &&
    read("botui/ui/suite/slides/slides-shared.js").indexOf("GBSharedLink.watch") >= 0,
    "Slides shared reader wires revocation revalidation");
}

async function testShareDialogFailureContracts() {
  const sandbox = H.makeSandbox(H.makeDocument());
  const raw = sandbox.raw;
  // Loading the module defines GBCollabShare without touching the DOM.
  H.load(path.join("js", "collab-share.js"), sandbox);
  const share = raw.GBCollabShare;
  check(!!share && typeof share.open === "function" && typeof share.links === "function",
    "collab-share exposes open/close/links");

  raw.fetch = function () { return jsonResponse(403, { error: "Not allowed" }); };
  const denied = await share.links("slides", "deck-4186");
  check(Array.isArray(denied) && denied.length === 0,
    "share link revalidation returns an empty list on permission failure");
  raw.fetch = function () {
    return jsonResponse(200, [{ token: "tok-1", role: "viewer" }]);
  };
  const listed = await share.links("slides", "deck-4186");
  check(listed.length === 1 && listed[0].token === "tok-1",
    "share link revalidation returns the owner's active links");

  const src = read("botui/ui/suite/js/collab-share.js");
  check(src.indexOf("function addGrant()") >= 0 &&
    src.indexOf("role: role") >= 0 &&
    src.indexOf('api("/api/collab/permissions", {') >= 0 &&
    src.indexOf("if (draftRevision === submitted.revision && input.value.trim() === submitted.email)") >= 0,
    "grant add/role change posts the chosen role and preserves a newer draft on late responses");
  check(src.indexOf("function revoke(gtype, gid)") >= 0 &&
    src.indexOf('method: "DELETE"') >= 0 &&
    src.indexOf("grantee_type: gtype") >= 0 &&
    src.indexOf("grantee_id: gid") >= 0 &&
    src.indexOf(".then(refresh)") >= 0 &&
    src.indexOf(".catch(function (e) { err(e.message); })") >= 0,
    "grant revoke sends DELETE and surfaces failures without optimistic mutation");
  check(src.indexOf("function revokeLink(tok)") >= 0 &&
    src.indexOf('api("/api/collab/links/" + encodeURIComponent(tok), { method: "DELETE" })') >= 0 &&
    /function revokeLink[\s\S]*?\.catch\(function \(e\) \{ err\(e\.message\); \}\)/.test(src),
    "share link revoke sends DELETE and surfaces failures");
  check(src.indexOf("isOwner ? \"\" : '<button class=\"gbs-item-remove\"") >= 0,
    "the owner grant is not revocable from the share dialog");
  check(src.indexOf("function transfer()") >= 0 &&
    src.indexOf("new_owner_id: email") >= 0 &&
    /function transfer[\s\S]*?\.catch\(function \(e\) \{ err\(e\.message\); \}\)/.test(src),
    "ownership transfer keeps errors visible and does not clear fields on failure");
  check(src.indexOf("!isCurrent(submitted)") >= 0 &&
    src.indexOf("if (!current()) return;") >= 0,
    "late permission/link responses from a previous item cannot mutate the current dialog");
}

function testServerAclContracts() {
  const access = read("botserver/crates/botslides/src/access.rs");
  const handlers = read("botserver/crates/botslides/src/handlers/mod.rs");
  const slidesMod = read("botserver/crates/botslides/src/handlers/slides/mod.rs");
  const save = read("botserver/crates/botslides/src/handlers/presentations/save.rs");
  const permissions = read("botserver/src/main_module/routes/collab_routes/permissions.rs");
  const transfer = read("botserver/src/main_module/routes/collab_routes/transfer.rs");
  const presenter = read("botserver/crates/botslides/src/handlers/presenter.rs");

  check(/pub fn can_write\(&self\) -> bool \{[\s\S]*?matches!\([\s\S]*?"owner" \| "editor"/.test(access) &&
    /pub fn can_read\(&self\) -> bool \{[\s\S]*?"owner" \| "editor" \| "commenter" \| "viewer"/.test(access),
    "server DeckScope allows writes only for owner/editor and reads for all four roles");
  check(access.indexOf("fn only_owner_and_editor_can_write()") >= 0 &&
    access.indexOf('("commenter", false)') >= 0 &&
    access.indexOf('("viewer", false)') >= 0 &&
    access.indexOf("fn viewer_and_commenter_can_read_but_not_write()") >= 0,
    "server ACL regressions keep commenter/viewer read-only");
  check(handlers.indexOf('"code": "slides_acl_denied"') >= 0 &&
    handlers.indexOf("StatusCode::FORBIDDEN") >= 0 &&
    slidesMod.indexOf("if !scope.can_write()") >= 0 &&
    slidesMod.indexOf("return Err($crate::handlers::slides_acl_denied());") >= 0,
    "mutations refuse non-writers with typed 403 slides_acl_denied before loading/saving");
  check(save.indexOf("if !scope.can_write()") >= 0 &&
    save.indexOf("return Err(crate::handlers::slides_acl_denied());") >= 0,
    "save/rename refuses viewer/commenter writes before touching storage");
  check(presenter.indexOf("if !scope.can_write()") >= 0,
    "presenter mutations enforce the same write role gate");
  check(permissions.indexOf("ON CONFLICT (resource_type, resource_id, grantee_type, grantee_id) \\") >= 0 &&
    permissions.indexOf("DO UPDATE SET role = $5, updated_at = NOW()") >= 0,
    "re-granting the same person updates their role atomically");
  check(permissions.indexOf("AND NOT (lower(btrim(grantee_type)) = 'user' AND lower(btrim(role)) = 'owner')") >= 0 &&
    permissions.indexOf('"error-collab-grant-not-found"') >= 0 &&
    permissions.indexOf("StatusCode::NOT_FOUND") >= 0,
    "revoke refuses to remove the owner grant and reports a missing grant honestly");
  check(permissions.indexOf("if !owner_or_admin(&mut conn, &user, &req.resource_type, &req.resource_id)") >= 0,
    "only owner/admin may revoke grants");
  check(transfer.indexOf("DELETE FROM resource_permissions") >= 0 &&
    transfer.indexOf("INSERT INTO resource_permissions") >= 0 &&
    transfer.indexOf("conn.transaction::<(), diesel::result::Error, _>") >= 0 &&
    transfer.indexOf('authorize_transfer(true, &caller, &target)') >= 0,
    "ownership transfer replaces only the owner grant atomically after authorization");
  check(permissions.indexOf("pub async fn my_role(") >= 0 &&
    permissions.indexOf('"role": role') >= 0,
    "callers can re-read their effective role after a permission change");
}

async function main() {
  await testElementDeniedKeepsDraft();
  await testSaveDeniedHonestError();
  await testSharedLinkRevocation();
  await testShareDialogFailureContracts();
  testServerAclContracts();

  if (failures.length) {
    console.error(passed + " passed, " + failures.length + " failed");
    process.exit(1);
  }
  console.log(passed + " passed");
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
