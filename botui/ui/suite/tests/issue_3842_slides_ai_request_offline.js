#!/usr/bin/env node
"use strict";

/*
 * #3842 — the Slides AI dialog sent the shell's `current_slide` while
 * `POST /api/slides/ai` (`SlidesAiRequest`) expects `slide_index`, so the model
 * saw "Slide index: unknown" for the slide on screen.
 *
 * This offline Node/VM regression drives the shipped request builder with the
 * htmx events the suite uses and proves:
 *   1. opening the dialog binds the active deck and slide;
 *   2. submitting emits `slide_index` (and no `current_slide`/`slide` alias);
 *   3. an unsaved text edit keeps the same slide identity;
 *   4. a reorder at the same index, a slide navigation and a deck switch
 *      refuse the stale dialog before transport;
 *   5. reopening after the switch binds the new slide/deck.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3842_slides_ai_request_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/slides/modules/04b_ai_request.js";
const EVENTS = "botui/ui/suite/slides/modules/04_events.js";
const RESULT = "botui/ui/suite/slides/modules/04b_ai_result.js";
const MODAL_PATH = "/suite/slides/modals/ai";
const REQUEST_PATH = "/api/slides/ai";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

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

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

// ---- static guards --------------------------------------------------------

const source = read(MODULE);
const shell = read("botui/ui/suite/slides/slides.html");
const formSource = read("botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs");
const modalSource = read("botserver/crates/botslides/src/ui_fragments/modals.rs");

check(source.includes("parameters.slide_index = snapshot.index"),
  "the builder emits the contract field slide_index");
check(source.includes("delete parameters.current_slide"),
  "the builder removes the shell's current_slide alias");
check(!/localStorage|sessionStorage/.test(source), "the builder stores no slide context");
check(shell.includes("/suite/slides/modules/04b_ai_request.js"),
  "the slides shell loads the request builder");
check(formSource.includes("slide_index(&payload)"),
  "the AI form binds the slide index at open");
check(formSource.includes("data-slide-index"),
  "the AI form carries its bound index for the stale check");
check(modalSource.includes("super::slide_index(&payload)"),
  "the AI modal forwards the slide index to the form");
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/ui-apps-runtime.ftl");
  check(catalog.includes("slides-ai-stale-slide ="),
    locale + " carries slides-ai-stale-slide");
}

// ---- minimal editor -------------------------------------------------------

function makeEnvironment() {
  const document = createDocument();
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
    Map,
    Set,
    parseInt,
    parseFloat,
    isFinite,
    document,
    gbT: (key, fallback) => fallback,
    __SLIDES_PRESENTATION_ID: "deck1",
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  // Load in the same order as slides.html: the editor's request/result
  // handlers run first, then the AI request builder (which stamps the bound
  // slide on the request), then the result renderer.
  vm.runInContext(read(EVENTS), sandbox, { filename: path.basename(EVENTS) });
  vm.runInContext(read(RESULT), sandbox, { filename: path.basename(RESULT) });
  vm.runInContext(read(MODULE), sandbox, { filename: path.basename(MODULE) });
  return { document, sandbox };
}

function addEditor(document) {
  const app = document.createElement("div");
  app.id = "slides-app";
  document.body.appendChild(app);

  const button = document.createElement("button");
  button.id = "slidesAiBtn";
  button.setAttribute("hx-post", MODAL_PATH);
  app.appendChild(button);

  const canvas = document.createElement("div");
  canvas.id = "slide-canvas";
  app.appendChild(canvas);

  const host = document.createElement("div");
  host.id = "slides-modal-container";
  app.appendChild(host);

  return { app, button, canvas, host };
}

function setSlide(canvas, index, elementId, title) {
  canvas.setAttribute("data-slide-id", String(index));
  canvas.innerHTML =
    '<div class="sl-element" data-id="' + elementId + '-title" data-type="title">' +
    "<h1>" + title + "</h1></div>" +
    '<div class="sl-element" data-id="' + elementId + '-body" data-type="text">' +
    "<p>Body for " + title + "</p></div>" +
    '<div class="sl-element" data-id="' + elementId + '-chart" data-type="chart">' +
    "Q1 Sales 42</div>";
}

function openDialog(editor) {
  editor.button.dispatchEvent({
    type: "htmx:beforeRequest",
    detail: {
      elt: editor.button,
      target: editor.host,
      pathInfo: { requestPath: MODAL_PATH },
    },
  });
  editor.host.innerHTML =
    '<div class="sl-modal" id="ai-modal">' +
    '<div class="sl-modal-body">' +
    '<form hx-post="/api/slides/ai" hx-vals=\'{"presentation_id":"deck1","slide_index":"2"}\' data-slide-index="2">' +
    '<textarea name="prompt">Explain Alpha</textarea>' +
    '<textarea name="notes">private note</textarea>' +
    '<button type="submit">Ask AI</button>' +
    "</form>" +
    "</div>" +
    '<div id="ai-result" role="status" aria-live="polite"></div>' +
    "</div>";
  editor.host.dispatchEvent({
    type: "htmx:afterSwap",
    detail: {
      target: editor.host,
      pathInfo: { requestPath: MODAL_PATH },
    },
  });
  const form = editor.host.querySelector("form");
  const prompt = form && form.querySelector('textarea[name="prompt"]');
  if (prompt) prompt.value = "Explain Alpha";
  return form;
}

function submit(form, overrides) {
  const parameters = Object.assign({
    presentation_id: "deck1",
    prompt: "Explain Alpha",
    // The generic /slides/ htmx bridge injects this legacy alias.
    current_slide: 2,
  }, overrides || {});
  const event = {
    type: "htmx:configRequest",
    defaultPrevented: false,
    detail: {
      elt: form,
      path: REQUEST_PATH,
      pathInfo: { requestPath: REQUEST_PATH },
      parameters,
    },
    preventDefault() {
      this.defaultPrevented = true;
    },
  };
  form.dispatchEvent(event);
  return { event, parameters };
}

function staleText(editor) {
  const node = editor.host.querySelector("#ai-result");
  return node ? node.textContent : "";
}

function respond(editor, request, payload) {
  editor.host.dispatchEvent({
    type: "htmx:afterRequest",
    detail: {
      pathInfo: { requestPath: REQUEST_PATH },
      successful: true,
      xhr: { responseText: JSON.stringify(payload) },
      requestConfig: request.event.detail,
    },
  });
  return staleText(editor);
}

// ---- runtime --------------------------------------------------------------

function main() {
  const env = makeEnvironment();
  const editor = addEditor(env.document);
  setSlide(editor.canvas, 2, "alpha", "Alpha");

  /* 1. The dialog binds the slide that was on screen when it opened. */
  let form = openDialog(editor);
  check(form && form.__slidesAiSnapshot && form.__slidesAiSnapshot.index === 2,
    "opening binds slide index 2",
    form && form.__slidesAiSnapshot && String(form.__slidesAiSnapshot.index));
  check(form && form.getAttribute("data-slide-index") === "2",
    "the form exposes the bound index",
    form && form.getAttribute("data-slide-index"));

  /* 2. The request uses the server contract, not the shell alias. */
  let request = submit(form);
  check(request.event.defaultPrevented === false, "a live dialog is allowed to submit");
  check(request.parameters.slide_index === 2,
    "request carries slide_index 2", String(request.parameters.slide_index));
  check(!Object.prototype.hasOwnProperty.call(request.parameters, "current_slide"),
    "request no longer carries current_slide");
  check(!Object.prototype.hasOwnProperty.call(request.parameters, "slide"),
    "request no longer carries the slide alias");
  check(request.parameters.presentation_id === "deck1",
    "request keeps the bound deck id", request.parameters.presentation_id);
  check(request.parameters.prompt === "Explain Alpha",
    "the live prompt is preserved", request.parameters.prompt);
  check(request.parameters.slide_title === "Alpha",
    "request carries the active slide title", String(request.parameters.slide_title));
  const content = String(request.parameters.slide_content || "");
  check(content.includes("Alpha") && content.includes("Body for Alpha"),
    "request carries the slide's title and bullets", content);
  check(content.includes("Q1 Sales 42"),
    "request carries chart labels", content);
  check(!content.includes("private note"),
    "speaker notes stay out of the snapshot until opted in", content);

  /* 2b. A result is bound to the slide the request named. */
  respond(editor, request, {
    response: "Generated notes",
    action: "slides.slide.notes",
    data: { notes: "Suggested speaker notes" },
  });
  const proposal = editor.host.querySelector("#slides-ai-notes-proposal");
  check(proposal && proposal.getAttribute("data-slide-index") === "2",
    "the notes proposal is bound to the requested slide",
    proposal && proposal.getAttribute("data-slide-index"));
  check(proposal && proposal.getAttribute("data-presentation-id") === "deck1",
    "the notes proposal is bound to the requested deck",
    proposal && proposal.getAttribute("data-presentation-id"));

  /* 2c. A result that arrives after a slide switch is rejected. */
  setSlide(editor.canvas, 2, "alpha", "Alpha");
  form = openDialog(editor);
  request = submit(form);
  setSlide(editor.canvas, 0, "beta", "Beta");
  const rejected = respond(editor, request, {
    response: "Generated answer for Alpha",
    action: "slides.slide.notes",
    data: { notes: "Suggested speaker notes" },
  });
  check(/changed|mudou/i.test(rejected),
    "a result after switching slides is rejected", rejected);
  check(!rejected.includes("Generated answer for Alpha"),
    "the stale answer is not rendered", rejected);
  check(editor.host.querySelector("#ai-result").getAttribute("data-ai-result") === "stale",
    "the rejected result is marked stale");
  check(!editor.host.querySelector("#slides-ai-notes-proposal"),
    "no proposal is offered for the wrong slide");

  /* 3. An unsaved text edit keeps the same slide identity. */
  setSlide(editor.canvas, 2, "alpha", "Alpha");
  form = openDialog(editor);
  const title = editor.canvas.querySelector(".sl-element[data-type='title'] h1");
  title.textContent = "Alpha revised";
  request = submit(form);
  check(request.event.defaultPrevented === false,
    "an unsaved text edit is not stale");
  check(request.parameters.slide_index === 2,
    "the edited slide still carries index 2", String(request.parameters.slide_index));

  /* 4a. A reorder can leave the same index pointing at another slide. */
  setSlide(editor.canvas, 2, "gamma", "Gamma");
  request = submit(form);
  check(request.event.defaultPrevented === true,
    "a reordered slide at the same index is refused");
  check(request.parameters.slide_index === undefined,
    "a refused request emits no slide_index");
  check(/changed|mudou/i.test(staleText(editor)),
    "the panel explains the stale selection", staleText(editor));

  /* 4b. Navigating to another slide refuses the open dialog. */
  setSlide(editor.canvas, 2, "alpha", "Alpha");
  form = openDialog(editor);
  setSlide(editor.canvas, 0, "beta", "Beta");
  request = submit(form);
  check(request.event.defaultPrevented === true,
    "a slide navigation is refused before transport");
  check(request.parameters.slide_index === undefined,
    "the navigated request emits no stale index");
  check(/changed|mudou/i.test(staleText(editor)),
    "the stale slide is reported", staleText(editor));

  /* 4c. Switching decks refuses the open dialog. */
  setSlide(editor.canvas, 2, "alpha", "Alpha");
  form = openDialog(editor);
  env.sandbox.__SLIDES_PRESENTATION_ID = "deck2";
  request = submit(form);
  check(request.event.defaultPrevented === true,
    "a deck switch is refused before transport");
  check(request.parameters.slide_index === undefined,
    "the switched request emits no stale index");

  /* 5. Reopening after the switch binds the new deck and slide. */
  form = openDialog(editor);
  request = submit(form, { presentation_id: "deck2", current_slide: 2 });
  check(request.event.defaultPrevented === false,
    "the reopened dialog submits against the new deck");
  check(request.parameters.presentation_id === "deck2",
    "the reopened request carries the live deck id", request.parameters.presentation_id);
  check(request.parameters.slide_index === 2,
    "the reopened request carries slide_index 2", String(request.parameters.slide_index));

  /* 6. A form that never saw the modal still binds the live slide. */
  const direct = env.document.createElement("form");
  direct.setAttribute("hx-post", REQUEST_PATH);
  const directPrompt = env.document.createElement("textarea");
  directPrompt.setAttribute("name", "prompt");
  directPrompt.value = "Explain Beta";
  direct.appendChild(directPrompt);
  editor.app.appendChild(direct);
  setSlide(editor.canvas, 0, "beta", "Beta");
  request = submit(direct, { presentation_id: "deck2", current_slide: 0 });
  check(request.event.defaultPrevented === false,
    "a form opened outside the modal still submits");
  check(request.parameters.slide_index === 0,
    "the fallback binds the live slide index", String(request.parameters.slide_index));

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
