#!/usr/bin/env node
"use strict";

/*
 * #3862 — the Slides AI dialog is a keyboard scope.
 *
 * The shipped fragment and modules run in a Node vm: no server, browser,
 * database or cargo. A fake shell registers the same handlers as the desktop
 * (window-manager/9x_keyboard_shortcuts.js asks GBKeyboard before closing the
 * active window; window-manager/04b_close_all.js closes every window on
 * Alt+Shift+W without asking). With the prompt open:
 *   - GBKeyboard sees the dialog (overlay registered, aria-modal markup);
 *   - Escape closes the dialog, never the shell window;
 *   - the shell close-all chord is trapped by the dialog;
 *   - closing unregisters the overlay, so the shell shortcut works again;
 *   - a failed form load offers a retry, a late reply is ignored.
 *
 * Run: node botui/ui/suite/tests/issue_3862_slides_ai_keyboard_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const fixture = require("./lib/slides_ai_fixture");

const El = fixture.El;
const key = fixture.key;

const SUITE = path.resolve(__dirname, "..");
const KEYBOARD = path.join(SUITE, "js", "gb-keyboard.js");
const AI_DIALOG = path.join(SUITE, "slides", "modules", "04b_ai_dialog.js");
const SLIDES_HTML = path.join(SUITE, "slides", "slides.html");
const AI_MODAL_RS = path.resolve(SUITE, "..", "..", "..", "botserver", "crates",
  "botslides", "src", "ui_fragments", "modals.rs");
const FORM_PATH = "/suite/slides/forms/ai";

let passed = 0;
let failed = 0;
let activeEnv = null;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL:", label, detail == null ? "" : JSON.stringify(detail));
}

function silent() {
  return { log: function () {}, warn: function () {}, error: function () {} };
}

function fire(node, type, init) {
  return fixture.fire(activeEnv, node, type, init);
}

/* ---- environment -------------------------------------------------------- */

function load() {
  const doc = fixture.makeDocument();
  const win = fixture.makeWindow();
  const sandbox = {
    window: win,
    document: doc,
    console: silent(),
    Date: Date,
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
  };
  const context = vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(KEYBOARD, "utf8"), context, { filename: "gb-keyboard.js" });
  vm.runInContext(fs.readFileSync(AI_DIALOG, "utf8"), context, { filename: "04b_ai_dialog.js" });

  const host = El("div");
  host.id = "slides-modal-container";
  doc.body.appendChild(host);

  const shell = { escaped: 0, closedAll: 0 };
  /* window-manager/04b_close_all.js — capture, no GBKeyboard check. */
  doc.addEventListener("keydown", function (event) {
    if (event.altKey && event.shiftKey && String(event.key).toLowerCase() === "w") {
      shell.closedAll += 1;
      event.preventDefault();
    }
  }, true);
  /* window-manager/9x_keyboard_shortcuts.js — the shell may close the window. */
  win.addEventListener("keydown", function (event) {
    if (event.key !== "Escape") return;
    const kb = win.GBKeyboard;
    if (kb && typeof kb.commandAllowed === "function" && !kb.commandAllowed(event, {})) return;
    shell.escaped += 1;
    event.preventDefault();
  }, false);

  activeEnv = { doc: doc, win: win, host: host, shell: shell };
  return activeEnv;
}

/*
 * Mirrors ui_fragments/modals.rs::handle_ai_modal: dialog semantics, the
 * labelled close control, the loading label inside the swap target and the
 * data attributes the module needs to retry a failed load.
 */
function openAiModal(env, opts) {
  const options = opts || {};
  const modal = El("div");
  modal.className = "sl-modal";
  modal.id = "ai-modal";
  modal.style.display = "flex";
  const header = El("div");
  header.className = "sl-modal-header";
  const closeBtn = El("button");
  closeBtn.setAttribute("data-slides-ai-close", "1");
  closeBtn.setAttribute("type", "button");
  closeBtn.setAttribute("aria-label", "Fechar assistente");
  const body = El("div");
  body.className = "sl-modal-body";
  body.id = "ai-modal-body";
  body.setAttribute("data-ai-form-url", FORM_PATH);
  body.setAttribute("data-ai-presentation-id", "deck-1");
  body.setAttribute("data-ai-slide-index", "2");
  body.setAttribute("data-ai-error", "Não foi possível abrir o assistente");
  body.setAttribute("data-ai-retry", "Tentar novamente");
  const loading = El("p");
  loading.id = "ai-modal-loading";
  loading.textContent = "Carregando formulário…";
  body.appendChild(loading);
  header.appendChild(closeBtn);
  modal.appendChild(header);
  modal.appendChild(body);
  env.host.appendChild(modal);
  fire(env.doc, "htmx:afterSwap", {
    detail: { target: env.host, pathInfo: { requestPath: "/suite/slides/modals/ai" } },
  });

  const view = { modal: modal, body: body, closeBtn: closeBtn, loading: loading };
  if (!options.pending) fillForm(view);
  return view;
}

/* The form body arrives in a second swap (hx-trigger="load"). */
function fillForm(view) {
  const form = El("form");
  const prompt = El("textarea");
  prompt.setAttribute("name", "prompt");
  const submit = El("button");
  submit.setAttribute("type", "submit");
  form.appendChild(prompt);
  form.appendChild(submit);
  view.body.appendChild(form);
  view.form = form;
  view.prompt = prompt;
  view.submit = submit;
  fire(view.body, "htmx:afterSwap", {
    detail: { target: view.body, pathInfo: { requestPath: FORM_PATH } },
  });
  return view;
}

function modalIn(env) {
  return env.host.querySelector("#ai-modal");
}

/* ---- run ---------------------------------------------------------------- */

function main() {
  const modalSource = fs.readFileSync(AI_MODAL_RS, "utf8");
  check(/id="ai-modal"[^>]*role="dialog"/.test(modalSource),
    "the AI fragment declares role=dialog");
  check(/id="ai-modal"[^>]*aria-modal="true"/.test(modalSource),
    "the AI fragment declares aria-modal=true");
  check(/data-slides-ai-close/.test(modalSource),
    "the fragment close button is wired to the dialog module");
  check(/aria-label="Fechar assistente"/.test(modalSource),
    "the close control is named Fechar assistente");
  check(/Criar com IA/.test(modalSource),
    "the dialog is named Criar com IA");
  check(/Carregando formulário…/.test(modalSource),
    "the fragment shows the loading label while the form loads");
  check(/id="ai-modal-body"[^>]*data-ai-form-url=/.test(modalSource),
    "the fragment exposes the retry contract on the swap target");
  check(/04b_ai_dialog\.js/.test(fs.readFileSync(SLIDES_HTML, "utf8")),
    "slides.html loads 04b_ai_dialog.js");

  const env = load();
  const kb = env.win.GBKeyboard;
  check(!!kb, "the real gb-keyboard precedence module is loaded");
  check(!!env.win.GBSlidesAiDialog, "the AI dialog module is loaded");
  check(typeof kb.registerOverlay === "function" && typeof kb.unregisterOverlay === "function",
    "GBKeyboard exposes the overlay registry");

  let view = openAiModal(env);
  check(view.modal.getAttribute("role") === "dialog", "opening marks the overlay as a dialog");
  check(view.modal.getAttribute("aria-modal") === "true", "opening marks the overlay modal");
  check(kb.isOverlayRegistered(view.modal) === true, "the dialog is registered with GBKeyboard");
  check(kb.topDialog() === view.modal, "the dialog is the topmost keyboard scope");
  check(env.doc.activeElement === view.prompt, "the prompt receives focus after the form loads",
    { active: env.doc.activeElement && env.doc.activeElement.tagName });

  const probe = key("Escape", { target: view.prompt });
  check(kb.classify(probe) === "dialog", "the dialog wins the key precedence");
  check(kb.commandAllowed(probe, {}) === false,
    "shell shortcuts are denied while the prompt is open");
  check(kb.commandAllowed(probe, { dialog: true, editor: true }) === true,
    "the dialog handler is still allowed to handle the key inside its prompt");

  /* Escape closes the dialog, not the shell window. */
  fire(view.prompt, "keydown", key("Escape"));
  check(!modalIn(env), "Escape removes the AI dialog");
  check(kb.topDialog() === null, "no keyboard scope is left after close");
  check(kb.isOverlayRegistered(view.modal) === false, "closing unregisters the overlay");
  check(env.shell.escaped === 0, "Escape never reached the shell window close");

  /* Alt+Shift+W (the shell close-all) is trapped while the prompt is open. */
  view = openAiModal(env);
  fire(view.prompt, "keydown", key("w", { altKey: true, shiftKey: true }));
  check(env.shell.closedAll === 0, "the shell close-all chord is trapped by the dialog");
  check(modalIn(env) === view.modal, "the trapped close-all leaves the dialog open");
  check(kb.isOverlayRegistered(view.modal), "the dialog stays registered after the trapped chord");

  /* Escape still closes only the dialog on the reopened instance. */
  fire(view.prompt, "keydown", key("Escape"));
  check(!modalIn(env), "Escape closes the reopened dialog");
  check(env.shell.escaped === 0, "the shell window survived both Escape presses");

  /* The header close button goes through the same unregister path. */
  view = openAiModal(env);
  fire(view.closeBtn, "click", {});
  check(!modalIn(env), "the close button removes the dialog");
  check(kb.isOverlayRegistered(view.modal) === false, "the close button unregisters the overlay");
  check(kb.topDialog() === null, "the close button clears the keyboard scope");

  /* Once the dialog is gone the shell owns Escape again (unregistered). */
  fire(env.doc.body, "keydown", key("Escape"));
  check(env.shell.escaped === 1, "after close the shell Escape shortcut works again",
    { escaped: env.shell.escaped });

  /* Tab stays inside the dialog and wraps at both ends. */
  view = openAiModal(env);
  view.submit.focus();
  fire(view.submit, "keydown", key("Tab"));
  check(env.doc.activeElement === view.closeBtn,
    "Tab from the last control wraps to the first",
    { active: env.doc.activeElement && env.doc.activeElement.tagName });
  fire(view.closeBtn, "keydown", key("Tab", { shiftKey: true }));
  check(env.doc.activeElement === view.submit,
    "Shift+Tab from the first control wraps to the last",
    { active: env.doc.activeElement && env.doc.activeElement.tagName });

  /* No leaked trap: one Escape closes once, a second press is the shell's. */
  fire(view.prompt, "keydown", key("Escape"));
  check(!modalIn(env), "the second instance closes on Escape");
  check(env.shell.escaped === 1, "the first press never duplicated into the shell");
  fire(env.doc.body, "keydown", key("Escape"));
  check(env.shell.escaped === 2, "a later Escape reaches the shell exactly once",
    { escaped: env.shell.escaped });

  /* Escape works before the form loads, and the shell never sees it. */
  const base = env.shell.escaped;
  view = openAiModal(env, { pending: true });
  check(env.doc.activeElement === view.closeBtn,
    "focus moves inside as soon as the dialog opens");
  check(view.loading.textContent === "Carregando formulário…",
    "the loading label is shown before the form arrives");
  fire(view.closeBtn, "keydown", key("Escape"));
  check(!modalIn(env), "Escape cancels the prompt before the form loads");
  check(env.shell.escaped === base, "the pre-load Escape never closed the shell window");

  /* Focus stays on a control the user reached before the prompt arrived. */
  view = openAiModal(env, { pending: true });
  const moved = El("button");
  moved.setAttribute("type", "button");
  view.modal.appendChild(moved);
  moved.focus();
  fillForm(view);
  check(env.doc.activeElement === moved,
    "the arriving prompt does not steal focus from a control the user reached",
    { active: env.doc.activeElement && env.doc.activeElement.tagName });
  fire(view.closeBtn, "click", {});

  /* A failed load offers a named alert and a retry that reissues the request. */
  view = openAiModal(env);
  let attempt = null;
  env.win.htmx = {
    ajax: function (verb, url, options) { attempt = { verb: verb, url: url, options: options }; },
  };
  fire(view.body, "htmx:responseError", {
    detail: { target: view.body, pathInfo: { requestPath: FORM_PATH } },
  });
  const alert = view.body.querySelector("[role='alert']");
  const retry = view.body.querySelector("button");
  check(alert && alert.textContent === "Não foi possível abrir o assistente",
    "a failed load explains that the assistant did not open");
  check(retry && retry.textContent === "Tentar novamente",
    "a failed load offers Tentar novamente");
  fire(retry, "click", {});
  check(attempt && attempt.verb === "POST" && attempt.url === FORM_PATH &&
    attempt.options.values.presentation_id === "deck-1" &&
    attempt.options.values.slide_index === "2",
    "retry reissues the form request for the bound deck and slide", attempt);
  fire(view.closeBtn, "click", {});

  /* A late form reply after dismissal never reopens the dialog. */
  view = openAiModal(env, { pending: true });
  fire(view.closeBtn, "keydown", key("Escape"));
  const closed = view;
  fillForm(closed);
  check(!modalIn(env), "a late form reply after dismissal does not reopen the dialog");
  check(env.win.GBSlidesAiDialog.isOpen() === false,
    "the dismissed dialog does not become a keyboard scope again");
  fire(closed.body, "htmx:responseError", {
    detail: { target: closed.body, pathInfo: { requestPath: FORM_PATH } },
  });
  check(!modalIn(env), "a late failure after dismissal is ignored");

  /* A dialog stacked above the assistant owns Escape first. */
  view = openAiModal(env);
  const nested = El("div");
  nested.setAttribute("role", "dialog");
  nested.setAttribute("aria-modal", "true");
  env.host.appendChild(nested);
  kb.registerOverlay(nested);
  fire(view.prompt, "keydown", key("Escape"));
  check(modalIn(env) === view.modal, "a nested dialog keeps Escape from the assistant");
  check(env.shell.escaped === base, "the nested Escape never closed the shell window");
  kb.unregisterOverlay(nested);
  fire(view.prompt, "keydown", key("Escape"));
  check(!modalIn(env), "Escape closes the assistant once the nested dialog is gone");

  /* Normal shell shortcuts come back after dismissal. */
  fire(env.doc.body, "keydown", key("w", { altKey: true, shiftKey: true }));
  check(env.shell.closedAll === 1, "the shell close-all works again after dismissal");

  console.log("issue_3862_slides_ai_keyboard_offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
}

main();
