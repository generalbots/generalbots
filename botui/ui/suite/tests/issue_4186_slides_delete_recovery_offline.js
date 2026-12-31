#!/usr/bin/env node
"use strict";

/*
 * #4186 — offline element-delete recovery checks:
 *  - a 401/403 delete restores the object/selection and reports the honest
 *    read-only refusal instead of a generic failure
 *  - a 409 source-version conflict keeps the local deletion, marks the deck
 *    dirty and routes to the shared conflict dialog (never silently restored)
 *  - a generic failure still restores the object
 *
 * Run: node botui/ui/suite/tests/issue_4186_slides_delete_recovery_offline.js
 */

const path = require("path");
const H = require("./shared_ui_harness.js");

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
function tick(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms || 20); });
}
function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}
function conflictBody() {
  return {
    code: "source_version_conflict",
    message: "The Drive file changed after it was opened; this save was not written in place.",
    success: false,
    save: "not-saved",
    retryable: false,
    options: ["save_my_copy", "reload_from_drive", "review_changes"],
    conflict: {
      code: "source_version_conflict",
      message: "The Drive file changed after it was opened; this save was not written in place.",
      options: ["save_my_copy", "reload_from_drive", "review_changes"],
      pending_edits: true
    }
  };
}

function makeEnv(responseFactory) {
  const doc = H.makeDocument();
  doc.cookie = "csrf_token=csrf-4186";
  const root = doc.createElement("div");
  root.setAttribute("data-gb-app", "slides");
  doc.body.appendChild(root);
  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    return null;
  };
  doc.querySelectorAll = function () { return []; };

  const calls = { toasts: [], fetch: [], markDirty: 0, conflicts: [], recorded: 0 };
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;
  raw.getSlidesPresentationId = function () { return "deck-4186"; };
  raw.siT = function (key, fallback, params) {
    const catalog = { "slides-delete-failed": "Delete failed: {error}" };
    let text = Object.prototype.hasOwnProperty.call(catalog, key)
      ? catalog[key] : (fallback || key);
    if (params) Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  };
  raw.GBToasts = {
    show: function (title, body, kind) { calls.toasts.push({ title: title, body: body, kind: kind }); }
  };
  raw.GBSlidesClose = { markDirty: function () { calls.markDirty += 1; } };
  raw.GBSlidesConflict = {
    fromBody: function (body) {
      return body && (body.conflict || (body.code === "source_version_conflict" ? body : null));
    },
    noteMutation: function (conflict, context) {
      calls.conflicts.push({ conflict: conflict, context: context });
    }
  };
  raw.SlidesUndo = {
    isApplying: function () { return false; },
    recordDelete: function () { calls.recorded += 1; },
    updateButtons: function () {}
  };
  raw.recordSlidesEdit = function () {};
  raw.recordSlidesSnapshot = function () {};
  raw.fetch = function (input, init) {
    const url = typeof input === "string" ? input : (input && input.url) || "";
    calls.fetch.push({ url: url, method: (init && init.method) || "GET", body: init && init.body });
    return responseFactory(url, init, calls);
  };

  H.load(path.join("slides", "modules", "01_state.js"), sandbox);
  H.load(path.join("slides", "modules", "03_canvas.js"), sandbox);

  const canvas = doc.createElement("div");
  canvas.className = "sl-canvas";
  canvas.dataset.slideId = "0";
  const el = doc.createElement("div");
  el.className = "sl-element";
  el.dataset.id = "el-delete";
  el.dataset.type = "text";
  canvas.appendChild(el);
  raw.SlideCanvas.canvas = canvas;
  raw.SlideCanvas.selectedId = "el-delete";
  raw.SlideCanvas.removeHandles = function () {};
  raw.SlideCanvas.syncDeleteButton = function () {};
  raw.SlideCanvas.selectElement = function (target) {
    this.selectedId = target && target.dataset ? target.dataset.id : null;
  };
  return { doc: doc, raw: raw, calls: calls, canvas: canvas, el: el };
}

async function deniedDelete() {
  const env = makeEnv(function () {
    return jsonResponse(403, { error: "forbidden", code: "slides_acl_denied" });
  });
  env.raw.SlideCanvas.deleteElement(env.el);
  await tick(30);
  check(env.canvas.contains(env.el), "403 delete restores the element on the canvas");
  check(env.raw.SlideCanvas.selectedId === "el-delete",
    "403 delete restores the selection");
  check(env.calls.toasts.length === 1 &&
    env.calls.toasts[0].title === "Read-only" &&
    env.calls.toasts[0].body === "This share does not allow editing.",
    "403 delete reports the honest read-only refusal: " + JSON.stringify(env.calls.toasts));
  check(env.calls.fetch.length === 1 &&
    env.calls.fetch[0].url === "/api/slides/element/delete" &&
    env.calls.fetch[0].method === "POST",
    "403 delete posts once and performs no retry/reload");
  check(env.calls.conflicts.length === 0,
    "403 delete does not open the source-conflict dialog");
}

async function conflictDelete() {
  const env = makeEnv(function () {
    return jsonResponse(409, conflictBody());
  });
  env.raw.SlideCanvas.deleteElement(env.el);
  await tick(30);
  check(!env.canvas.contains(env.el),
    "409 delete keeps the local deletion instead of silently restoring the object");
  check(env.calls.markDirty === 1,
    "409 delete marks the deck dirty/unsaved");
  check(env.calls.conflicts.length === 1 &&
    env.calls.conflicts[0].conflict.code === "source_version_conflict" &&
    env.calls.conflicts[0].context.origin === "element" &&
    env.calls.conflicts[0].context.elementId === "el-delete" &&
    env.calls.conflicts[0].context.deckId === "deck-4186",
    "409 delete routes to the shared conflict dialog with the element context");
  check(env.calls.toasts.length === 0,
    "409 delete does not show a generic delete-failed toast over the conflict");
  check(env.calls.recorded === 0,
    "409 delete does not record an undo entry for an unaccepted server write");
}

async function genericFailure() {
  const env = makeEnv(function () {
    return jsonResponse(500, { error: "server_error" });
  });
  env.raw.SlideCanvas.deleteElement(env.el);
  await tick(30);
  check(env.canvas.contains(env.el), "500 delete restores the element");
  check(env.calls.toasts.length === 1 &&
    env.calls.toasts[0].title === "Delete failed",
    "500 delete keeps the generic failure toast: " + JSON.stringify(env.calls.toasts));
  check(env.calls.toasts.length === 1 &&
    env.calls.toasts[0].body.indexOf("{error}") < 0 &&
    env.calls.toasts[0].body.indexOf("HTTP 500") >= 0,
    "500 delete toast interpolates the actual error instead of literal {error}: " +
    JSON.stringify(env.calls.toasts));
}

async function successDelete() {
  const env = makeEnv(function () {
    return jsonResponse(200, { success: true });
  });
  env.raw.SlideCanvas.deleteElement(env.el);
  await tick(30);
  check(!env.canvas.contains(env.el), "200 delete keeps the element removed");
  check(env.calls.recorded === 1, "200 delete records the undo entry");
  check(env.calls.toasts.length === 0 && env.calls.conflicts.length === 0,
    "200 delete shows no failure or conflict");
}

async function main() {
  await deniedDelete();
  await conflictDelete();
  await genericFailure();
  await successDelete();
  if (failures.length) {
    console.error("#4186 delete recovery checks failed: " + failures.length +
      " (passed " + passed + ")");
    process.exit(1);
  }
  console.log("#4186 delete recovery checks passed: " + passed);
}

main().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
