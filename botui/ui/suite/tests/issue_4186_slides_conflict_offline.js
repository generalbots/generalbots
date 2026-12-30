#!/usr/bin/env node
"use strict";
/*
 * #4186 — offline regression for stale Drive source conflict on Slides canvas
 * element updates. Run with:
 *   node botui/ui/suite/tests/issue_4186_slides_conflict_offline.js
 */

const fs = require("fs");
const path = require("path");
const H = require("./shared_ui_harness.js");

let passed = 0;
const failures = [];
function check(condition, label) {
  if (condition) { passed += 1; return; }
  failures.push(label);
  console.error("FAIL " + label);
}

const REPO = path.join(__dirname, "..", "..", "..", "..");
function read(rel) {
  return fs.readFileSync(path.join(REPO, rel), "utf8");
}

function tick(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms || 15); });
}

function findNodes(node, predicate, out) {
  const list = out || [];
  if (!node) return list;
  if (predicate(node)) list.push(node);
  (node.children || []).forEach(function (child) { findNodes(child, predicate, list); });
  return list;
}

function conflictBody(overrides) {
  const conflict = Object.assign({
    code: "source_version_conflict",
    message: "The Drive file changed after it was opened; this save was not written in place. Save a copy or reload the file.",
    options: ["save_my_copy", "reload_from_drive", "review_changes"],
    presentation_id: "deck-4186",
    bucket: "test-bucket",
    path: "users/user-a/deck-4186.pptx",
    stored_digest: "v5:opened",
    incoming_digest: "v5:external",
    model_revision: 100,
    baseline_revision: 100,
    pending_edits: true
  }, overrides || {});
  return Object.assign({
    error: conflict.message,
    code: conflict.code,
    success: false,
    save: "not-saved",
    retryable: false,
    conflict: conflict
  }, conflict);
}

function makeSlidesSandbox(fetchImpl, options) {
  const opts = options || {};
  const doc = H.makeDocument();
  const root = doc.createElement("div");
  root.setAttribute("data-gb-app", "slides");
  root.setAttribute("id", "slides-app");
  doc.body.appendChild(root);

  const title = doc.createElement("input");
  title.id = "presTitle";
  title.value = opts.title || "Deck 4186";
  root.appendChild(title);

  doc.querySelector = function (selector) {
    if (selector === '[data-gb-app="slides"]') return root;
    if (selector === "[data-slides-conflict-dialog]") {
      return findNodes(root, function (node) {
        return node.getAttribute && node.getAttribute("data-slides-conflict-dialog") === "1";
      })[0] || null;
    }
    if (selector === "#presTitle") return title;
    if (selector === "#saveStatus" || selector === "#slides-tools-status") return null;
    return null;
  };
  doc.querySelectorAll = function () { return []; };

  const calls = { fetch: [], opened: [], prompts: [] };
  const sandbox = H.makeSandbox(doc);
  const raw = sandbox.raw;

  raw.getSlidesPresentationId = function () { return opts.deckId || "deck-4186"; };
  raw.slidesScope = function () { return root; };
  raw.gbSlidesDeckMeta = function () {
    return {
      id: opts.deckId || "deck-4186",
      persisted: true,
      source: { kind: "drive", file: "users/user-a/deck-4186.pptx" },
      saveTarget: { bucket: "test-bucket", path: "users/user-a/deck-4186.pptx", in_place: true }
    };
  };
  raw.gbSlidesCaptureDeckPayload = function (id, name) {
    return opts.capture ? opts.capture(id, name) : {
      id: id,
      name: name || "Deck 4186",
      slides: [{
        id: "slide-1",
        elements: [{
          id: "el-4186",
          element_type: "text",
          x: 321,
          y: 40,
          width: 200,
          height: 60,
          rotation: 0,
          content: { text: "Local edit" },
          style: {},
          animations: [],
          z_index: 0,
          locked: false
        }]
      }]
    };
  };
  raw.gbSlidesOpenDeck = function (id) { calls.opened.push(id); };
  raw.openedDeckStatus = function () {};
  raw.recordSlidesEdit = function () {};
  raw.recordSlidesSnapshot = function () {};
  raw.siT = function (key, fallback) { return fallback || key; };
  raw.GBToasts = { show: function () {} };
  raw.fetch = function (input, init) {
    const url = typeof input === "string" ? input : (input && input.url) || "";
    const method = String((init && init.method) || "GET").toUpperCase();
    let body = null;
    try { body = init && init.body ? JSON.parse(init.body) : null; } catch (_) { body = init && init.body; }
    calls.fetch.push({ url: url, method: method, body: body });
    return fetchImpl(url, init, calls);
  };
  if (opts.modal) raw.GBModal = opts.modal;

  H.load(path.join("slides", "modules", "01b_save_close.js"), sandbox);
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
  raw.__el = el;
  raw.__canvas = canvas;
  return { doc: doc, root: root, el: el, canvas: canvas, sb: sandbox, raw: raw, calls: calls };
}

function jsonResponse(status, body) {
  return Promise.resolve({
    ok: status >= 200 && status < 300,
    status: status,
    json: function () { return Promise.resolve(body); }
  });
}

async function main() {
  // 1. Backend: canvas element update path has the source-version guard and
  // refuses before model persistence without writing the external source.
  const elementOps = read(path.join("botserver", "crates",
    "botslides", "src", "handlers", "slides", "element_ops.rs"));
  const guard = read(path.join("botserver", "crates",
    "botslides", "src", "handlers", "slides", "source_guard.rs"));
  const rustTests = read(path.join("botserver", "crates",
    "botslides", "src", "handlers", "slides", "element_ops_tests.rs"));
  check(elementOps.indexOf("guard_source_version(&state, &user_id, &presentation).await?;") >= 0 &&
    elementOps.split("guard_source_version(&state, &user_id, &presentation).await?;").length >= 4,
    "element add/update/delete handlers call the Drive source-version guard");
  check(guard.indexOf("get_object_versioned(bucket, path)") >= 0 &&
    guard.indexOf("SourceConflict::for_save_conflict") >= 0 &&
    guard.indexOf("SOURCE_VERSION_CONFLICT") >= 0 &&
    guard.indexOf("put_object") < 0,
    "source guard compares the opened binding with the current Drive source without writing source bytes");
  check(guard.indexOf("if !expected.differs_from(&current)") >= 0 &&
    guard.indexOf("return Err(conflict_rejection(conflict))") >= 0,
    "stale source versions return a typed conflict before mutation");
  check(guard.indexOf("Ok(None) => return Ok(())") >= 0 &&
    guard.indexOf("if !expected.is_known()") >= 0,
    "offline/local decks without a version binding keep existing behavior");
  check(rustTests.indexOf("stale_drive_source_refuses_element_update_and_keeps_both_sides_untouched") >= 0 &&
    rustTests.indexOf("matching_drive_source_still_updates_and_persists_the_element") >= 0 &&
    rustTests.indexOf("local_deck_without_drive_source_keeps_the_existing_update_behavior") >= 0,
    "Rust regressions cover conflict refusal, non-conflict persistence and local decks");

  // 2. UI: an element/update conflict keeps the local edit, renders the existing
  // conflict options, and leaves the save state not saved.
  const conflicts = [];
  let deckReadCount = 0;
  let saveCopyBody = null;
  const conflictSb = makeSlidesSandbox(function (url, init) {
    if (url.indexOf("/api/slides/element/update") === 0) {
      return jsonResponse(409, conflictBody());
    }
    if (url.indexOf("/api/slides/") === 0 && String((init && init.method) || "GET").toUpperCase() === "GET") {
      deckReadCount += 1;
      return jsonResponse(200, {
        id: "deck-4186",
        name: "Deck 4186",
        theme: { name: "default" },
        slides: [{
          id: "slide-1",
          elements: [{
            id: "el-4186", element_type: "text", x: 10, y: 40, width: 200, height: 60,
            rotation: 0, content: { text: "Server edit" }, style: {}, animations: [], z_index: 0, locked: false
          }]
        }]
      });
    }
    if (url === "/api/slides/save") {
      saveCopyBody = JSON.parse(init.body);
      return jsonResponse(200, {
        id: saveCopyBody.id,
        success: true,
        target: { bucket: "gbo", path: "users/user-a/presentations/" + saveCopyBody.id + ".json", in_place: true },
        fidelity: "model_only"
      });
    }
    return jsonResponse(200, { success: true });
  }, {
    modal: {
      confirm: function (message, options, onOk, onCancel) {
        conflicts.push({ message: message, options: options });
        onCancel();
        return Promise.resolve(false);
      }
    }
  });
  const conflictRequest = conflictSb.raw.SlideCanvas.persistElement(
    conflictSb.el,
    null,
    { x: true },
    { left: "10px" }
  );
  await conflictRequest;
  await tick(25);

  const dialog = conflictSb.doc.querySelector("[data-slides-conflict-dialog]");
  check(!!dialog, "element/update 409 renders the existing conflict modal");
  check(dialog && dialog.getAttribute("data-conflict-code") === "source_version_conflict",
    "conflict modal carries the typed source_version_conflict code");
  const buttons = findNodes(dialog, function (node) {
    return String(node.tagName || "").toUpperCase() === "BUTTON";
  });
  const actions = buttons.map(function (button) { return button.getAttribute("data-conflict-action"); });
  ["save_my_copy", "reload_from_drive", "review_changes", "dismiss"].forEach(function (action) {
    check(actions.indexOf(action) >= 0, "conflict modal offers " + action);
  });
  check(conflictSb.el.style.left === "321px",
    "the local canvas edit is preserved (not restored) while the conflict is unresolved");
  check(conflictSb.raw.GBSlidesClose.conflict() === true &&
    conflictSb.raw.GBSlidesClose.notPersisted() === true &&
    conflictSb.raw.GBSlidesClose.hasUnsaved() === true,
    "conflict marks the deck not persisted and unsaved");
  check(conflictSb.raw.GBSlidesConflict.fromBody(conflictBody()).code === "source_version_conflict",
    "GBSlidesConflict.fromBody accepts the element/update conflict body");

  // 2b. reload_from_drive prompts before downloading/importing anything.
  const reloadButton = buttons.filter(function (button) {
    return button.getAttribute("data-conflict-action") === "reload_from_drive";
  })[0];
  reloadButton.click();
  await tick(25);
  check(conflicts.length === 1,
    "reload_from_drive asks for confirmation while local edits are pending");
  check(!conflictSb.calls.fetch.some(function (call) {
    return call.url.indexOf("/api/files/download-inline") === 0 || call.url === "/api/slides/import";
  }), "declining the reload prompt does not reload or import the Drive file");
  check(!!conflictSb.doc.querySelector("[data-slides-conflict-dialog]"),
    "declining the reload prompt keeps the conflict modal and local draft");

  // 2c. save_my_copy saves the preserved local edit (not the stale server copy).
  const copyButton = buttons.filter(function (button) {
    return button.getAttribute("data-conflict-action") === "save_my_copy";
  })[0];
  copyButton.click();
  await tick(60);
  check(deckReadCount === 1, "save_my_copy reads the source presentation before copying");
  check(saveCopyBody && saveCopyBody.id && saveCopyBody.id !== "deck-4186" &&
    saveCopyBody.name.indexOf("(copy)") >= 0,
    "save_my_copy creates a new presentation copy with a unique id and copy suffix");
  const copiedElement = saveCopyBody && saveCopyBody.slides &&
    saveCopyBody.slides[0] && saveCopyBody.slides[0].elements[0];
  check(copiedElement && copiedElement.x === 321 && copiedElement.content &&
    copiedElement.content.text === "Local edit",
    "save_my_copy includes the local unsaved element edit");
  check(conflictSb.calls.opened.length === 1 &&
    conflictSb.calls.opened[0] === saveCopyBody.id,
    "save_my_copy opens the saved copy instead of claiming the original was saved");

  // 3. Toolbar save state reflects the conflict as not saved and clears when
  // the conflict is resolved.
  const stateDoc = H.makeDocument();
  const saveState = stateDoc.createElement("span");
  saveState.id = "slidesSaveState";
  saveState.setAttribute("data-state", "saved");
  stateDoc.body.appendChild(saveState);
  const destination = stateDoc.createElement("span");
  destination.id = "slidesDestination";
  const destinationLabel = stateDoc.createElement("span");
  destinationLabel.setAttribute("data-destination-label", "1");
  destination._map["[data-destination-label]"] = destinationLabel;
  stateDoc.body.appendChild(destination);
  const stateSandbox = H.makeSandbox(stateDoc);
  const stateRaw = stateSandbox.raw;
  stateRaw.fetch = function () { return Promise.resolve({ ok: true, status: 200 }); };
  stateRaw.gbSlidesDeckMeta = function () {
    return { id: "deck-4186", persisted: true, saveTarget: { path: "users/user-a/deck-4186.pptx" } };
  };
  stateRaw.GBSlidesClose = {
    conflict: function () { return true; },
    notPersisted: function () { return true; },
    pending: function () { return 0; }
  };
  H.load(path.join("slides", "modules", "08_toolbar_overflow.js"), stateSandbox);
  check(saveState.getAttribute("data-state") === "failed",
    "save state is not saved while an element conflict is unresolved");
  check(destination.getAttribute("data-destination") === "local",
    "destination does not claim Saved to Drive while the conflict is unresolved");
  stateRaw.GBSlidesClose.conflict = function () { return false; };
  stateRaw.GBSlidesClose.notPersisted = function () { return false; };
  stateRaw.gbSlidesRefreshShellState();
  check(saveState.getAttribute("data-state") === "saved",
    "save state returns to saved after the conflict is resolved");

  // 4. Non-conflict element edit still updates the model and reports success.
  const okSb = makeSlidesSandbox(function (url) {
    if (url.indexOf("/api/slides/element/update") === 0) {
      return jsonResponse(200, {
        id: "deck-4186",
        success: true,
        message: "Element updated",
        model_revision: 200
      });
    }
    return jsonResponse(200, { success: true });
  });
  let revision = null;
  okSb.raw.GBSlidesFormattedRangeUi = {
    rememberRevision: function (body) { revision = body && body.model_revision; }
  };
  okSb.el.style.left = "245px";
  await okSb.raw.SlideCanvas.persistElement(okSb.el, null, { x: true }, { left: "10px" });
  await tick(20);
  check(okSb.el.style.left === "245px",
    "a non-conflict element edit keeps the updated geometry");
  check(revision === 200, "a non-conflict element edit accepts the server revision");
  check(!okSb.doc.querySelector("[data-slides-conflict-dialog]"),
    "a non-conflict element edit opens no conflict modal");
  check(okSb.raw.GBSlidesClose.conflict() === false &&
    okSb.raw.GBSlidesClose.notPersisted() === false,
    "a non-conflict element edit does not mark the deck conflicted or unsaved");
  check(okSb.calls.fetch.filter(function (call) {
    return call.url.indexOf("/api/slides/element/update") === 0;
  }).length === 1, "a non-conflict element edit posts to /api/slides/element/update once");

  if (failures.length) {
    console.error("\n" + failures.length + " failed, " + passed + " passed");
    process.exit(1);
  }
  console.log("issue_4186_slides_conflict_offline.js: " + passed + " passed");
}

main().catch(function (error) {
  console.error(error);
  process.exit(1);
});
