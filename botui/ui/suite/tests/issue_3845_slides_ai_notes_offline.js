#!/usr/bin/env node
"use strict";

/*
 * #3845 — the Slides AI result dropped a typed `slides.slide.notes` proposal.
 * The shipped result consumer now keeps the proposal inert, previews the
 * proposed notes, applies them only on an explicit click and restores the
 * previous notes with Undo.
 *
 * Runs the real `slides/modules/04_events.js` and
 * `slides/modules/04b_ai_result.js` in the slides insert DOM harness.
 * No server, browser, database or cargo.
 *
 * Run: node botui/ui/suite/tests/issue_3845_slides_ai_notes_offline.js
 */

var vm = require("vm");
var h = require("./webtest-slides-insert/00_harness");

var test = h.test;
var asyncTest = h.asyncTest;
var assert = h.assert;
var env = h.env;
var doc = env.doc;

// The harness gbT returns a key marker; for this surface assert the shipped
// English fallbacks, which is what a missing catalog entry would render.
env.win.gbT = function (key, fallback, params) {
  var text = fallback == null ? key : String(fallback);
  if (params) {
    Object.keys(params).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
  }
  return text;
};

vm.runInContext(h.readSuite("slides/modules/04b_ai_result.js"), env.sandbox, {
  filename: "04b_ai_result.js",
});
vm.runInContext(h.readSuite("slides/modules/04_events.js"), env.sandbox, {
  filename: "04_events.js",
});
// Shipped together on the Slides page: binds the request to a slide snapshot
// and supplies the result context/rejection the events module consults.
vm.runInContext(h.readSuite("slides/modules/04b_ai_request.js"), env.sandbox, {
  filename: "04b_ai_request.js",
});

function setup(before) {
  env.reset();
  env.setFetchHandler(function () {
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({}); } });
  });
  doc.body.textContent = "";
  if (env.win && env.win.localStorage) env.win.localStorage.clear();
  env.win.__SLIDES_PRESENTATION_ID = "deck-A";
  env.sandbox.SlideCanvas = { attach: function () {} };

  var canvas = doc.createElement("div");
  canvas.id = "slide-canvas";
  canvas.setAttribute("data-slide-id", "2");
  doc.body.appendChild(canvas);

  var modal = doc.createElement("div");
  modal.id = "slides-modal-container";
  doc.body.appendChild(modal);

  var content = doc.createElement("div");
  content.id = "slides-content";
  doc.body.appendChild(content);

  var result = doc.createElement("div");
  result.id = "ai-result";
  modal.appendChild(result);

  var form = doc.createElement("form");
  modal.appendChild(form);
  var prompt = doc.createElement("textarea");
  prompt.setAttribute("name", "prompt");
  prompt.value = "draft the notes";
  form.appendChild(prompt);

  var notes = doc.createElement("textarea");
  notes.setAttribute("name", "notes");
  notes.value = before == null ? "" : before;
  modal.appendChild(notes);

  return { canvas: canvas, modal: modal, result: result, form: form,
    prompt: prompt, notes: notes };
}

function deliver(payload, before, mount) {
  var view = setup(before);
  if (typeof mount === "function") mount(view);
  var config = { path: "/api/slides/ai", elt: view.form, parameters: { prompt: "draft the notes" } };
  h.fire(doc, "htmx:configRequest", { detail: config });
  h.fire(doc, "htmx:afterRequest", {
    detail: {
      pathInfo: { requestPath: "/api/slides/ai" },
      requestConfig: config,
      successful: true,
      xhr: { responseText: JSON.stringify(payload) },
    },
  });
  return view;
}

function tick() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function flush() {
  return tick().then(tick);
}

function byId(id) {
  return doc.getElementById(id);
}

function writes() {
  return env.fetchCalls.filter(function (call) {
    return call.url === "/api/slides/slide/notes";
  });
}

function bodyOf(call) {
  return JSON.parse(call.init.body);
}

test("[RUNTIME] #3845 the bare afterRequest path also reviews notes", function () {
  var view = setup("");
  h.fire(doc, "htmx:afterRequest", {
    detail: {
      pathInfo: { requestPath: "/api/slides/ai" },
      successful: true,
      xhr: {
        responseText: JSON.stringify({
          response: "Review",
          action: "slides.slide.notes",
          data: { slide_index: 2, notes: "XYZ" },
        }),
      },
    },
  });
  assert(writes().length === 0, "receiving a proposal must not write the deck");
  assert(view.result.querySelector(".sl-ai-response").textContent === "Review",
    "the bare result path dropped the model prose");
  assert(byId("slides-ai-notes-preview").textContent === "XYZ",
    "the bare result path dropped the proposed notes");
});

asyncTest("[RUNTIME] #3845 a notes proposal is previewed, not applied on receipt", function () {
  var view = deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  });
  assert(writes().length === 0, "receiving a proposal must not write the deck");
  assert(view.result.querySelector(".sl-ai-response").textContent === "Review",
    "the model prose is kept");
  var card = byId("slides-ai-notes-proposal");
  assert(card, "notes review card missing");
  assert(card.querySelector(".sl-ai-notes-title").textContent === "Review notes for slide 3",
    "bound slide title missing");
  assert(byId("slides-ai-notes-preview").textContent === "XYZ",
    "proposal preview is missing the proposed text");
  assert(byId("slides-ai-notes-apply"), "Apply control missing");
  assert(byId("slides-ai-notes-discard"), "Discard control missing");
  assert(byId("slides-ai-notes-undo"), "Undo control missing");
  assert(byId("slides-ai-notes-undo").disabled === true, "Undo is enabled before any write");
  assert(byId("slides-ai-notes-status").getAttribute("role") === "status",
    "progress region is not announced");
});

asyncTest("[RUNTIME] #3845 Apply writes the bound slide once and Undo restores it", function () {
  var view = deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  }, "old notes");
  var apply = byId("slides-ai-notes-apply");
  h.fire(apply, "click", {});
  return flush().then(function () {
    assert(writes().length === 1, "Apply must write exactly once");
    var body = bodyOf(writes()[0]);
    assert(body.presentation_id === "deck-A", "Apply lost the bound deck");
    assert(body.slide_index === 2, "Apply lost the bound slide");
    assert(body.notes === "XYZ", "Apply did not send the proposed notes");
    assert(view.notes.value === "XYZ", "the open note editor was not updated");
    assert(byId("slides-ai-notes-apply").disabled === true, "Apply stayed enabled");
    assert(byId("slides-ai-notes-undo").disabled === false, "Undo was not enabled");
    assert(byId("slides-ai-notes-status").textContent === "Notes applied to slide 3.",
      "success status missing");
    h.fire(byId("slides-ai-notes-undo"), "click", {});
    return flush();
  }).then(function () {
    assert(writes().length === 2, "Undo must write the previous notes once");
    var body = bodyOf(writes()[1]);
    assert(body.slide_index === 2, "Undo changed the bound slide");
    assert(body.notes === "old notes", "Undo did not restore the previous notes");
    assert(view.notes.value === "old notes", "the note editor was not restored");
    assert(byId("slides-ai-notes-undo").disabled === true, "Undo stayed enabled");
    assert(byId("slides-ai-notes-status").textContent === "The previous notes were restored.",
      "undo status missing");
  });
});

asyncTest("[RUNTIME] #3845 Discard drops the proposal without a write", function () {
  var view = deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  });
  var discard = byId("slides-ai-notes-discard");
  discard.focus();
  h.fire(discard, "click", {});
  assert(writes().length === 0, "Discard wrote the deck");
  assert(!byId("slides-ai-notes-proposal"), "Discard kept the proposal");
  assert(doc.activeElement === view.prompt, "Discard did not restore focus to the prompt");
  assert(view.result.querySelector(".sl-ai-response").textContent === "Review",
    "Discard dropped the model prose");
});

test("[RUNTIME] #3845 a double activation while saving writes only once", function () {
  deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  });
  var release = null;
  env.setFetchHandler(function () {
    return new Promise(function (resolve) { release = resolve; });
  });
  var apply = byId("slides-ai-notes-apply");
  h.fire(apply, "click", {});
  h.fire(apply, "click", {});
  h.fire(apply, "click", {});
  assert(writes().length === 1, "double activation posted more than one write");
  assert(apply.disabled === true, "Apply is not disabled while saving");
  assert(release, "save request did not start");
  release({ ok: true, status: 200, json: function () { return Promise.resolve({}); } });
});

asyncTest("[RUNTIME] #3845 plain answers and malformed proposals have no controls", function () {
  var plain = deliver({ response: "Three ideas" });
  assert(plain.result.querySelector(".sl-ai-response").textContent === "Three ideas",
    "plain answer lost");
  assert(!byId("slides-ai-notes-proposal"), "plain answer rendered a proposal");
  assert(plain.result.getAttribute("data-ai-proposal") === "none",
    "plain answer was marked as a proposal");

  var missing = deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2 },
  });
  assert(missing.result.querySelector(".sl-ai-response").textContent === "Review",
    "malformed proposal lost its prose");
  assert(!byId("slides-ai-notes-proposal"), "proposal without notes rendered controls");

  var unsupported = deliver({
    response: "Review",
    action: "shell.exec",
    data: { notes: "XYZ" },
  });
  assert(!byId("slides-ai-notes-proposal"), "unsupported action rendered controls");
  assert(writes().length === 0, "unsupported action wrote the deck");
});

asyncTest("[RUNTIME] #3845 a failed save keeps the proposal actionable", function () {
  var view = deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  }, "old notes");
  env.setFetchHandler(function () {
    return Promise.resolve({ ok: false, status: 500, json: function () { return Promise.resolve({}); } });
  });
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  return flush().then(function () {
    assert(writes().length === 1, "failed save did not post once");
    assert(view.notes.value === "old notes", "failed save changed the note editor");
    assert(byId("slides-ai-notes-apply").disabled === false, "Apply stayed disabled after failure");
    assert(byId("slides-ai-notes-undo").disabled === true, "Undo enabled after a failed save");
    assert(byId("slides-ai-notes-status").textContent === "The notes could not be saved. Try again.",
      "failure status missing");
  });
});

var STALE = "The deck or slide changed. Check the selection and try again.";

function setSlide(index) {
  doc.getElementById("slide-canvas").setAttribute("data-slide-id", String(index));
}

function setElements(ids) {
  var canvas = doc.getElementById("slide-canvas");
  canvas.children.slice().forEach(function (child) { canvas.removeChild(child); });
  ids.forEach(function (id) {
    var el = doc.createElement("div");
    el.className = "sl-element";
    el.setAttribute("data-id", id);
    canvas.appendChild(el);
  });
}

function proposal() {
  return {
    response: "Review",
    action: "slides.slide.notes",
    data: { slide_index: 2, notes: "XYZ" },
  };
}

asyncTest("[RUNTIME] #3845 navigating away refuses Apply and Discard still cancels", function () {
  var view = deliver(proposal());
  setSlide(5);
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  assert(writes().length === 0, "Apply wrote the bound slide after navigating away");
  assert(byId("slides-ai-notes-apply").disabled === true, "Apply stayed enabled on a stale proposal");
  assert(byId("slides-ai-notes-status").textContent === STALE, "the stale refusal was not announced");
  assert(byId("slides-ai-notes-proposal").getAttribute("data-state") === "stale",
    "the proposal was not marked stale");
  assert(view.notes.value === "", "a refused apply touched the visible note editor");
  h.fire(byId("slides-ai-notes-discard"), "click", {});
  assert(!byId("slides-ai-notes-proposal"), "Discard did not dismiss a stale proposal");
  assert(doc.activeElement === view.prompt, "Discard did not restore focus");
});

test("[RUNTIME] #3845 a reorder at the same index refuses Apply", function () {
  deliver(proposal(), "", function () { setElements(["a", "b"]); });
  setElements(["c", "d"]);
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  assert(writes().length === 0, "Apply wrote a slide that was reordered under the proposal");
  assert(byId("slides-ai-notes-status").textContent === STALE, "the reorder was not announced");
});

test("[RUNTIME] #3845 a deck switch after receipt refuses Apply", function () {
  deliver(proposal());
  env.win.__SLIDES_PRESENTATION_ID = "deck-B";
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  assert(writes().length === 0, "Apply wrote the previous deck after a deck switch");
  assert(byId("slides-ai-notes-apply").disabled === true, "Apply stayed enabled after a deck switch");
});

test("[RUNTIME] #3845 a deck named by the model cannot redirect the apply", function () {
  deliver({
    response: "Review",
    action: "slides.slide.notes",
    data: { presentation_id: "deck-evil", slide_index: 2, notes: "XYZ" },
  });
  assert(byId("slides-ai-notes-proposal").getAttribute("data-presentation-id") === "deck-A",
    "the proposal was bound to the model-named deck");
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  assert(writes().length === 1, "Apply did not write once");
  assert(bodyOf(writes()[0]).presentation_id === "deck-A", "Apply wrote the model-named deck");
});

test("[RUNTIME] #3845 a slide swap marks the proposal stale before the click", function () {
  deliver(proposal());
  setSlide(4);
  h.fire(doc, "htmx:afterSwap", { detail: { target: doc.getElementById("slides-content") } });
  assert(byId("slides-ai-notes-apply").disabled === true,
    "the swap did not disable Apply before the click");
  assert(byId("slides-ai-notes-status").textContent === STALE, "the swap was not announced");
});

asyncTest("[RUNTIME] #3845 Undo restores the bound slide without touching another slide", function () {
  var view = deliver(proposal(), "old notes");
  h.fire(byId("slides-ai-notes-apply"), "click", {});
  return flush().then(function () {
    assert(view.notes.value === "XYZ", "the apply did not reach the bound editor");
    setSlide(5);
    h.fire(byId("slides-ai-notes-undo"), "click", {});
    return flush();
  }).then(function () {
    assert(writes().length === 2, "Undo after navigating wrote " + writes().length + " times");
    assert(bodyOf(writes()[1]).slide_index === 2, "Undo lost the bound slide");
    assert(bodyOf(writes()[1]).notes === "old notes", "Undo did not restore the previous notes");
    assert(view.notes.value === "XYZ", "Undo overwrote the notes editor of another slide");
  });
});

test("[STATIC] #3845 ships the result module on the Slides page", function () {
  var html = h.readSuite("slides/slides.html");
  assert(html.indexOf("/suite/slides/modules/04b_ai_result.js") >= 0,
    "slides.html does not load the AI result module");
  assert(html.indexOf("/suite/slides/slides-ai.css") >= 0,
    "slides.html does not load the AI result styles");
  var source = h.readSuite("slides/modules/04b_ai_result.js");
  ["slides-ai-notes-preview", "slides-ai-notes-apply", "slides-ai-notes-undo",
    "slides-ai-notes-discard", "/api/slides/slide/notes"].forEach(function (needle) {
    assert(source.indexOf(needle) >= 0, "result module missing " + needle);
  });
  ["slides-ai-notes-review", "slides-ai-notes-apply", "slides-ai-notes-discard",
    "slides-ai-notes-undo", "slides-ai-notes-failed", "slides-ai-stale-slide"]
    .forEach(function (key) {
      ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
        var catalog = h.readRepo("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
        assert(catalog.indexOf("\n" + key + " =") >= 0, locale + " is missing " + key);
      });
    });
});

h.finish();
