#!/usr/bin/env node
"use strict";

/*
 * #3861 — changing the Docs AI action (Summarize/Expand/Improve/Simplify)
 * re-rendered the whole modal body from the server. The form came back with
 * the original selection, so edits vanished, and the action buttons were
 * removed because they lived inside the replaced body.
 *
 * This offline Node/VM regression proves:
 *   1. the action controls and source field stay mounted; action buttons no
 *      longer carry a request of their own;
 *   2. switching actions updates the existing form in place and keeps the
 *      exact textarea value, selection, caret and scroll;
 *   3. the submit request reads the live edited passage (not a seed), and a
 *      new document selection is the only thing that resets the source;
 *   4. two open assistants keep independent action state.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3861_docs_ai_actions_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/docs/modules/04c_ai_actions.js";
const MODAL_FRAGMENT = "botserver/crates/botdocs/src/ui_fragments/modals.rs";
const FORM_FRAGMENT = "botserver/crates/botdocs/src/ui_fragments/toolbar.rs";
const SHELL = "botui/ui/suite/docs/docs.html";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const ACTIONS = ["summarize", "expand", "improve", "simplify"];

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
const modalSource = read(MODAL_FRAGMENT);
const formSource = read(FORM_FRAGMENT);
const shell = read(SHELL);

check(shell.includes("/suite/docs/modules/04c_ai_actions.js"),
  "the Docs shell loads the AI action module");
check(!/hx-post="\/suite\/docs\/forms\/ai"[^>]*data-docs-ai-action/.test(modalSource),
  "action buttons no longer replace the modal body");
check((modalSource.match(/data-docs-ai-action="/g) || []).length === 4,
  "the modal keeps all four action controls mounted",
  String((modalSource.match(/data-docs-ai-action="/g) || []).length));
check(modalSource.includes('id="docs-ai-form-host"'),
  "the form load is scoped to its own host");
const actionButtons = modalSource.match(/<button[^>]*data-docs-ai-action="[^"]+"[^>]*>/g) || [];
check(actionButtons.length === 4,
  "the modal source carries exactly four action controls", String(actionButtons.length));
for (const tag of actionButtons) {
  const name = (tag.match(/data-docs-ai-action="([^"]+)"/) || [])[1] || "?";
  check(!/\bhx-(post|get|put|patch|delete|vals|target|swap|trigger)\b/.test(tag),
    "the " + name + " action control never carries an HTMX request of its own", tag);
}
check(formSource.includes('hx-target="#ai-result-modal"'),
  "the form targets only its own result region");
check(!formSource.includes('hx-target=".dc-modal-body"'),
  "the form never replaces the modal body that hosts the action controls");
check(!/data-docs-ai-action="/.test(formSource),
  "the action controls are not inside the fetched form");
check(formSource.includes("data-docs-ai-form") && formSource.includes("data-docs-ai-source"),
  "the form exposes stable action and source hooks");
check(!/hx-vals=.*selected_text|hx-vals=.*"text"/.test(formSource),
  "the form no longer seeds the source from hx-vals");
check(!/Executar \{action\}/.test(formSource),
  "the submit button never shows the internal action name");
for (const locale of LOCALES) {
  const catalog = read("botlib/locales/" + locale + "/docs-nav.ftl");
  for (const key of ["docs-ai-action-summarize", "docs-ai-preparing-summarize",
    "docs-ai-action-change-failed", "docs-ai-retry"]) {
    check(catalog.includes(key + " ="), locale + " carries " + key);
  }
}

// ---- runtime harness ------------------------------------------------------

function makeEnvironment(selectionText) {
  const document = createDocument();
  const selection = { text: selectionText || "" };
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
    parseInt,
    parseFloat,
    isFinite,
    document,
    getSelection: () => ({
      rangeCount: 1,
      toString: () => selection.text,
    }),
    gbT: (key, fallback) => "T[" + key + "]" || fallback,
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(source, sandbox, { filename: path.basename(MODULE) });
  return { document, sandbox, selection };
}

function markup() {
  return '<div class="dc-modal" id="ai-modal">' +
    '<div class="dc-modal-body">' +
    '<div class="docs-ai-actions" role="group">' +
    ACTIONS.map((action) =>
      '<button type="button" class="docs-ai-action" data-docs-ai-action="' + action +
      '" aria-pressed="' + (action === "improve" ? "true" : "false") + '">' +
      action + "</button>").join("") +
    "</div>" +
    '<div id="docs-ai-form-host"></div>' +
    "</div></div>";
}

function formMarkup(seed) {
  return '<form class="dc-form" data-docs-ai-form data-docs-ai-selected="improve" ' +
    'hx-post="/api/docs/ai/improve" hx-target="#ai-result-modal" hx-swap="none">' +
    '<input type="hidden" name="document_id" value="d1" />' +
    '<input type="hidden" name="action" value="improve" data-docs-ai-action-field />' +
    '<input type="hidden" name="prompt" value="improve" data-docs-ai-prompt-field />' +
    '<textarea name="selected_text" data-docs-ai-source>' + (seed || "") + "</textarea>" +
    '<div id="ai-result-modal" data-docs-ai-result role="status" aria-live="polite"></div>' +
    '<div data-docs-ai-status role="status" aria-live="polite"></div>' +
    '<button type="submit" data-docs-ai-submit>Improve</button>' +
    "</form>";
}

function openAssistant(document, modal, selection) {
  const opener = document.createElement("button");
  opener.id = "aiBtn";
  modal.parentNode.insertBefore(opener, modal);
  opener.dispatchEvent({
    type: "htmx:configRequest",
    detail: {
      elt: opener,
      target: modal,
      path: "/suite/docs/modals/ai",
      pathInfo: { requestPath: "/suite/docs/modals/ai" },
      parameters: { id: "d1" },
    },
  });
  modal.querySelector("#docs-ai-form-host").innerHTML = formMarkup(selection);
  modal.querySelector("#docs-ai-form-host").dispatchEvent({
    type: "htmx:afterSwap",
    detail: {
      target: modal.querySelector("#docs-ai-form-host"),
      path: "/suite/docs/forms/ai",
      pathInfo: { requestPath: "/suite/docs/forms/ai" },
    },
  });
  return modal.querySelector("form");
}

function setSource(source, value, start, end, top) {
  source.value = value;
  source.selectionStart = start;
  source.selectionEnd = end;
  source.scrollTop = top;
  source.setSelectionRange = function (from, to) {
    this.selectionStart = from;
    this.selectionEnd = to;
  };
}

function clickAction(modal, action) {
  modal.querySelector('[data-docs-ai-action="' + action + '"]').click();
}

function submit(form) {
  const parameters = {};
  const event = {
    type: "htmx:configRequest",
    defaultPrevented: false,
    detail: {
      elt: form,
      path: form.getAttribute("hx-post"),
      pathInfo: { requestPath: form.getAttribute("hx-post") },
      parameters,
    },
    preventDefault() { this.defaultPrevented = true; },
  };
  form.dispatchEvent(event);
  return parameters;
}

// ---- runtime --------------------------------------------------------------

function main() {
  const env = makeEnvironment("Original selection");
  let requests = 0;
  env.document.addEventListener("htmx:configRequest", function () { requests += 1; });
  const modal = env.document.createElement("div");
  modal.innerHTML = markup();
  env.document.body.appendChild(modal);

  let form = openAssistant(env.document, modal, "");
  let sourceField = form.querySelector("[data-docs-ai-source]");
  check(sourceField.value === "Original selection",
    "opening the assistant seeds the new selection", sourceField.value);

  const edited = 'QA-42\n"Preserved" passage — açúcar';
  setSource(sourceField, edited, 6, 15, 73);
  const beforeValue = sourceField.value;
  const beforeStart = sourceField.selectionStart;
  const beforeEnd = sourceField.selectionEnd;
  const beforeTop = sourceField.scrollTop;

  const mountedForm = form;
  for (const action of ACTIONS) {
    requests = 0;
    clickAction(modal, action);
    clickAction(modal, action);
    check(form === mountedForm && sourceField === form.querySelector("[data-docs-ai-source]"),
      "the form and source stay mounted after " + action);
    check(sourceField.value === beforeValue,
      "the edited passage survives " + action, sourceField.value);
    check(sourceField.selectionStart === beforeStart && sourceField.selectionEnd === beforeEnd,
      "the caret and selection survive " + action,
      sourceField.selectionStart + "-" + sourceField.selectionEnd);
    check(sourceField.scrollTop === beforeTop,
      "the scroll position survives " + action, String(sourceField.scrollTop));
    check(modal.querySelectorAll("[data-docs-ai-action]").length === 4,
      "all four action controls stay mounted after " + action);
    check(requests === 0,
      "selecting " + action + " issues no request", String(requests));
    const parameters = submit(form);
    check(parameters.action === action,
      "the " + action + " request carries the chosen action", parameters.action);
    check(parameters.selected_text === edited,
      "the " + action + " request carries the same edited passage",
      JSON.stringify(parameters.selected_text));
  }

  const formAction = form.getAttribute("data-docs-ai-selected");
  check(formAction === "simplify", "the form carries the last chosen action", formAction);
  check(form.getAttribute("hx-post") === "/api/docs/ai/simplify",
    "the form endpoint follows the last action", form.getAttribute("hx-post"));
  check(form.querySelector("[data-docs-ai-action-field]").value === "simplify",
    "the action field follows the last action");
  check(form.querySelector("[data-docs-ai-prompt-field]").value === "simplify",
    "the prompt field follows the last action");
  check(form.querySelector("[data-docs-ai-submit]").textContent === "T[docs-ai-action-simplify]",
    "the submit label is localized and never an internal name",
    form.querySelector("[data-docs-ai-submit]").textContent);
  check(modal.querySelector('[data-docs-ai-action="simplify"]').getAttribute("aria-pressed") === "true",
    "the chosen action is pressed");
  check(modal.querySelector('[data-docs-ai-action="summarize"]').getAttribute("aria-pressed") === "false",
    "the other actions are not pressed");
  check(form.querySelector("[data-docs-ai-status]").textContent === "T[docs-ai-preparing-simplify]",
    "the assistant announces the pending action",
    form.querySelector("[data-docs-ai-status]").textContent);
  check(form.querySelector("[data-docs-ai-submit]").textContent !== "summarize",
    "internal action names never reach the submit label");

  const parameters = submit(form);
  check(parameters.action === "simplify", "submit carries the chosen action", parameters.action);
  check(parameters.selected_text === edited,
    "submit reads the live edited passage, not a seed", JSON.stringify(parameters.selected_text));
  check(parameters.selected_text !== "", "the edited passage is not cleared before generation");

  // An empty passage must also stay empty and keep the four controls.
  setSource(sourceField, "", 0, 0, 0);
  for (const action of ACTIONS) {
    requests = 0;
    clickAction(modal, action);
    check(sourceField.value === "",
      "an empty passage stays empty after " + action, sourceField.value);
    check(modal.querySelectorAll("[data-docs-ai-action]").length === 4,
      "all four action controls stay mounted with an empty passage after " + action);
    check(requests === 0,
      "selecting " + action + " with an empty passage issues no request", String(requests));
    const parameters = submit(form);
    check(parameters.action === action,
      "an empty " + action + " request still carries its action", parameters.action);
    check(parameters.selected_text === "",
      "an empty " + action + " request stays empty", JSON.stringify(parameters.selected_text));
  }

  // A later document selection while the assistant is open is recorded for the
  // destination notice, but it must not replace the edited passage on a switch.
  env.selection.text = "Later selection";
  env.document.dispatchEvent({ type: "selectionchange", target: env.document });
  setSource(sourceField, "Edited again", 2, 4, 9);
  for (const action of ACTIONS) {
    requests = 0;
    clickAction(modal, action);
    check(sourceField.value === "Edited again",
      "a later document selection never replaces the passage on " + action,
      sourceField.value);
    check(modal.querySelectorAll("[data-docs-ai-action]").length === 4,
      "all four action controls stay mounted after a later document selection and " + action);
    check(requests === 0,
      "selecting " + action + " after a later document selection issues no request",
      String(requests));
    const parameters = submit(form);
    check(parameters.action === action,
      "the request still carries the chosen action after a later document selection",
      parameters.action);
    check(parameters.selected_text === "Edited again",
      "the request still carries the edited passage after a later document selection",
      JSON.stringify(parameters.selected_text));
  }

  // Reopening the assistant with a different selection resets the source.
  env.selection.text = "Fresh passage";
  form = openAssistant(env.document, modal, "stale seed");
  sourceField = form.querySelector("[data-docs-ai-source]");
  check(sourceField.value === "Fresh passage",
    "reopening on a new selection replaces the old passage", sourceField.value);

  // Two assistants keep independent action state.
  const second = env.document.createElement("div");
  second.innerHTML = markup();
  second.querySelector("#ai-modal").id = "ai-modal";
  env.document.body.appendChild(second);
  const secondForm = openAssistant(env.document, second, "Second document");
  clickAction(second, "summarize");
  check(secondForm.getAttribute("data-docs-ai-selected") === "summarize",
    "the second assistant changes its own action");
  check(form.getAttribute("data-docs-ai-selected") === "improve",
    "the first assistant keeps its action", form.getAttribute("data-docs-ai-selected"));

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
