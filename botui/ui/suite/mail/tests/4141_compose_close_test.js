#!/usr/bin/env node
"use strict";

/*
 * #4141 — the new-message composer must always expose a reachable Close.
 *
 * The template-based composer (mailTplSlot2) had no header at all: the only
 * close path was the action row at the very bottom of a dialog that clipped
 * its overflow, and Escape closed natively without asking about the work in
 * progress. This offline regression pins:
 *   1. the shipped markup: a header with a Close button outside the form;
 *   2. the geometry: a 44px target, inside the dialog at 1366x768/1024x768;
 *   3. the stylesheet: header fixed, form the scroll owner, sticky actions;
 *   4. the catalogues: the four new keys exist in all ten locales;
 *   5. the behaviour: Escape/Close with work asks discard-or-keep, and only a
 *      confirmed discard clears the composer and the local snapshot.
 *
 * It runs the shipped modules in a MiniNode document with a controllable
 * GBModal and storage: no browser, server or cargo.
 *
 * Run: node botui/ui/suite/mail/tests/4141_compose_close_test.js
 */

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { createDocument, MiniNode } = require("../../../../tests/lib/mini_dom.js");

/* MiniNode covers the module surface; discard() also clears a chip list. */
MiniNode.prototype.replaceChildren = function (...nodes) {
  for (const child of this.children) child.parentNode = null;
  this.children = [];
  this._text = null;
  nodes.forEach((node) => this.appendChild(node));
};

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const HTML = read("botui/ui/suite/mail/mail.html");
const TEMPLATES = read("botui/ui/suite/mail/mail-templates.js");
const CSS = read("botui/ui/suite/mail/mail/05_compose_status.css");
const TOKENS = read("botui/ui/suite/css/identity-tokens.css");
const LAYOUT = read("botui/ui/suite/mail/mail-layout.js");
const DRAFTS = read("botui/ui/suite/mail/modules/02b_drafts.js");
const RESTORE = read("botui/ui/suite/mail/modules/02b_drafts_restore.js");
const COMPOSE_PANELS = read("botui/ui/suite/mail/modules/02_panels_compose.js");

let passed = 0;
let failed = 0;
function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function declarations(css, selector) {
  const at = css.indexOf(selector + " {");
  if (at === -1) return "";
  const open = css.indexOf("{", at);
  const close = css.indexOf("}", open);
  return css.slice(open + 1, close).replace(/\s+/g, " ").trim();
}

function token(name) {
  const match = new RegExp("--" + name + "\\s*:\\s*(\\d+)px").exec(TOKENS);
  return match ? Number(match[1]) : NaN;
}

function px(value) {
  const match = /(-?\d+(?:\.\d+)?)px/.exec(String(value || ""));
  return match ? Number(match[1]) : NaN;
}

/* ── 1. shipped markup ─────────────────────────────────────────────── */
const dialogOpen = declarations(CSS, "#compose-modal[open]");
check(/display:\s*flex/.test(dialogOpen), "the dialog is a flex shell");
check(/flex-direction:\s*column/.test(dialogOpen), "the dialog stacks header and form");
check(/align-items:\s*stretch/.test(dialogOpen), "the slot fills the dialog height");
check(/max-height:\s*calc\(100dvh - 16px\)/.test(dialogOpen),
  "the dialog never exceeds the visual viewport");

const slot = declarations(CSS, "#compose-modal #mailTplSlot2");
check(/flex-direction:\s*column/.test(slot), "the slot stacks header over form");
check(/flex:\s*1 1 auto/.test(slot), "the slot owns the dialog's remaining height");
check(/min-height:\s*0/.test(slot), "the slot may shrink below its content");

const header = declarations(CSS, "#compose-modal .compose-header");
check(/flex:\s*0 0 auto/.test(header), "the header never shrinks or scrolls");
check(/justify-content:\s*space-between/.test(header), "the title and Close split the header");
check(/border-bottom:\s*1px solid var\(--id-border\)/.test(header),
  "the fixed header is visually separated from the scrolling form");

const close = declarations(CSS, "#compose-modal .compose-close");
check(/width:\s*44px/.test(close), "the Close button is 44px wide");
check(/height:\s*44px/.test(close), "the Close button is 44px tall");
check(/min-width:\s*44px/.test(close) && /min-height:\s*44px/.test(close),
  "the Close target never shrinks below 44px");
check(/flex:\s*0 0 44px/.test(close), "the Close button keeps its box in the flex header");
check(/box-shadow:\s*var\(--id-focus\)/.test(declarations(CSS, "#compose-modal .compose-close:focus-visible")),
  "the Close button has a visible focus ring");

const form = declarations(CSS, "#compose-modal .compose-form");
check(/flex:\s*1 1 auto/.test(form), "the form takes the space under the header");
check(/min-height:\s*0/.test(form), "the form can shrink so it can scroll");
check(/overflow-y:\s*auto/.test(form), "the form is the vertical scroll owner");
check(/overscroll-behavior:\s*contain/.test(form), "scrolling stays inside the composer");
check(/padding:\s*var\(--id-space-4\) var\(--id-space-4\) 0/.test(form),
  "the form has no bottom padding so the sticky footer sits flush");

const actions = declarations(CSS, "#compose-modal .compose-actions");
check(/position:\s*sticky/.test(actions), "the Send row is sticky");
check(/inset-block-end:\s*0/.test(actions), "the Send row sticks to the bottom edge");
check(/background:\s*var\(--id-surface-solid\)/.test(actions), "the sticky row hides content behind it");
check(/border-top:\s*1px solid var\(--id-border\)/.test(actions),
  "the sticky row is visually separated from the scrolling form");

/* ── 2. rendered markup: header outside the form ───────────────────── */
function render() {
  const doc = createDocument();
  doc.body.innerHTML = [
    '<div id="mailTplSlot1"></div>',
    '<div id="mailTplSlot2"></div>',
    '<div id="mailTplSlot3"></div>',
    '<div id="mailTplSlot4"></div>',
    '<dialog id="compose-modal" class="modal" aria-labelledby="compose-title"></dialog>',
  ].join("");
  doc.getElementById("compose-modal").appendChild(doc.getElementById("mailTplSlot2"));
  const store = new Map();
  const sandbox = {
    document: doc,
    console,
    Promise,
    Object,
    Array,
    Math,
    String,
    Number,
    Boolean,
    JSON,
    RegExp,
    Error,
    Date,
    setTimeout,
    location: { origin: "http://mail.test" },
    localStorage: {
      getItem: (key) => (store.has(key) ? store.get(key) : null),
      setItem: (key, value) => store.set(key, String(value)),
      removeItem: (key) => store.delete(key),
    },
    confirmCalls: [],
    pendingConfirm: null,
    discardCalls: 0,
    removeCalls: [],
  };
  sandbox.window = sandbox;
  sandbox.GBModal = {
    confirm: function (message, options) {
      sandbox.confirmCalls.push({ message: message, options: options || {} });
      return new Promise(function (resolve) { sandbox.pendingConfirm = resolve; });
    },
  };
  sandbox.GBMailDraftRecipients = {
    capture: () => ({ to: {}, cc: {}, bcc: {} }),
    project: () => ({ to: "", cc: "", bcc: "" }),
    restore: () => {},
    canRestore: () => false,
    hasPending: () => false,
  };
  sandbox.GBMailDraftAttachments = {
    reset: () => {},
    restore: () => {},
    meta: () => Promise.resolve([]),
    files: () => [],
    claim: () => [],
  };
  sandbox.GBMailDraftsServer = {
    headers: () => ({}),
    save: () => Promise.resolve({}),
    remove: (id) => { sandbox.removeCalls.push(id); return Promise.resolve(true); },
  };
  vm.createContext(sandbox);
  vm.runInContext(LAYOUT, sandbox, { filename: "mail-layout.js" });
  vm.runInContext(TEMPLATES, sandbox, { filename: "mail-templates.js" });
  vm.runInContext(RESTORE, sandbox, { filename: "02b_drafts_restore.js" });
  vm.runInContext(DRAFTS, sandbox, { filename: "02b_drafts.js" });
  // closeCompose lives in 01_compose.js; its two-line body is all this test needs.
  sandbox.closeCompose = function () {
    const modal = doc.getElementById("compose-modal");
    if (modal && typeof modal.close === "function") modal.close();
  };
  vm.runInContext(COMPOSE_PANELS, sandbox, { filename: "02_panels_compose.js" });
  const modal = doc.getElementById("compose-modal");
  modal.open = false;
  modal.showModal = function () { this.open = true; this.setAttribute("open", ""); };
  modal.close = function () {
    if (!this.open) return;
    this.open = false;
    this.removeAttribute("open");
    this.dispatchEvent({ type: "close", target: this, preventDefault() {}, stopPropagation() {} });
  };
  return { doc, sandbox, modal };
}

const rendered = render();
const dialog = rendered.doc.getElementById("compose-modal");
const formEl = rendered.doc.getElementById("compose-form");
const closeBtn = rendered.doc.querySelector(".compose-close");
const composeHeader = rendered.doc.querySelector(".compose-header");
const opener = rendered.doc.getElementById("compose-btn");

check(dialog.getAttribute("aria-labelledby") === "compose-title",
  "the dialog is labelled by the header title");
check(!!composeHeader && !!closeBtn && !!formEl, "the header, Close and form render");
check(!formEl.contains(composeHeader) && !formEl.contains(closeBtn),
  "Close lives outside the scrolling form");
check(rendered.doc.getElementById("compose-title").getAttribute("data-i18n") === "mail-new-message",
  "the title reuses the existing New Message key");
check(closeBtn.getAttribute("type") === "button", "Close never submits the form");
check(closeBtn.getAttribute("data-i18n-title") === "action-close" &&
  closeBtn.getAttribute("data-i18n-aria-label") === "action-close",
  "Close reuses the existing action-close key");
check(closeBtn.getAttribute("aria-label") === "Close", "Close has an accessible name before translation");
check(/requestCloseCompose\(\)/.test(closeBtn.getAttribute("onclick") || ""),
  "the header button routes through the guarded close");
check(/aria-labelledby="compose-title"/.test(HTML), "mail.html labels the real dialog");
check(/compose-header/.test(TEMPLATES) && /compose-close/.test(TEMPLATES),
  "the shipped template owns the header markup");

/* ── 3. geometry at both desktop viewports ─────────────────────────── */
const space2 = token("id-space-2");
const space4 = token("id-space-4");
check(space2 === 8 && space4 === 16, "identity spacing tokens are 8px / 16px");
// Header = 44px target + 8px padding on each side.
const headerHeight = 44 + space2 * 2;

[[1366, 768], [1024, 768], [390, 844]].forEach(([width, height]) => {
  const dialogHeight = Math.min(40 * 16, height * 0.88);
  const dialogWidth = Math.min(46 * 16, width * 0.94);
  const top = (height - dialogHeight) / 2;
  const left = (width - dialogWidth) / 2;
  const closeTop = top + space2;
  const closeBottom = closeTop + 44;
  const closeRight = left + dialogWidth - space2;
  check(closeTop >= 0 && closeBottom <= height,
    width + "x" + height + ": the Close target is inside the viewport (" + closeTop + "–" + closeBottom + ")");
  check(closeBottom <= top + dialogHeight,
    width + "x" + height + ": Close ends inside the dialog");
  check(closeRight <= width,
    width + "x" + height + ": the 44px Close box stays inside the frame (" + closeRight + ")");
  check(headerHeight < dialogHeight,
    width + "x" + height + ": the fixed header never consumes the whole dialog");
  check(dialogHeight - headerHeight > 200,
    width + "x" + height + ": a usable scroll area remains under the header");
});

/* ── 4. catalogues ─────────────────────────────────────────────────── */
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = [
  "mail-compose-discard-title",
  "mail-compose-discard-message",
  "mail-compose-discard-confirm",
  "mail-compose-discard-cancel",
];
LOCALES.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/email.ftl");
  NEW_KEYS.forEach((key) => {
    const match = new RegExp("^" + key + "\\s*=\\s*(.+)$", "m").exec(catalog);
    check(!!match && match[1].trim().length > 0, locale + ": " + key + " is translated");
  });
});

/* ── 5. behaviour: Escape, Close and the unsaved-content choice ────── */
function flush() {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

(async function behaviour() {
  const { doc, sandbox, modal } = rendered;
  const subject = doc.getElementById("compose-subject");
  const body = doc.getElementById("compose-body");

  /* Empty composer: Escape closes without a question. */
  modal.showModal();
  sandbox.__mailComposeOpener = opener;
  opener.focus();
  let prevented = false;
  modal.open = true;
  modal.dispatchEvent({
    type: "cancel",
    target: modal,
    preventDefault() { prevented = true; },
    stopPropagation() {},
  });
  await flush();
  check(prevented, "Escape is intercepted instead of closing the native dialog");
  check(modal.open === false, "an empty composer closes on Escape");
  check(sandbox.confirmCalls.length === 0, "an empty composer never asks about discarding");
  check(doc.activeElement === opener, "closing returns focus to the New message button");

  /* Dirty composer: Escape asks, and Keep editing leaves everything intact. */
  modal.showModal();
  subject.value = "Quarterly numbers";
  body.innerHTML = "First draft";
  modal.dispatchEvent({
    type: "cancel",
    target: modal,
    preventDefault() { prevented = true; },
    stopPropagation() {},
  });
  await flush();
  check(modal.open === true, "a dirty composer stays open while the choice is pending");
  check(sandbox.confirmCalls.length === 1, "a dirty composer asks once");
  const question = sandbox.confirmCalls[0] || {};
  check(question.options && question.options.destructive === true,
    "the discard choice is marked destructive");
  check(question.options && question.options.title === "Discard this draft?",
    "the question uses the new catalogue title");
  check(question.options && question.options.confirmLabel === "Discard draft" &&
    question.options.cancelLabel === "Keep editing",
    "both choices are labelled");
  sandbox.pendingConfirm(false);
  await flush();
  check(modal.open === true, "Keep editing returns to the composer");
  check(subject.value === "Quarterly numbers" && body.innerHTML === "First draft",
    "Keep editing preserves every field");

  /* An inner layer (link/image form or recipient menu) owns Escape. */
  const layer = doc.createElement("div");
  layer.id = "mail-insert-dialog";
  dialog.appendChild(layer);
  let nestedPrevented = false;
  const nestedBefore = sandbox.confirmCalls.length;
  modal.dispatchEvent({
    type: "cancel",
    target: modal,
    preventDefault() { nestedPrevented = true; },
    stopPropagation() {},
  });
  await flush();
  check(nestedPrevented === false && sandbox.confirmCalls.length === nestedBefore,
    "a nested form keeps Escape instead of the composer asking");
  check(modal.open === true, "a nested form does not close the composer");
  layer.remove();

  /* A second Escape while the question is open must not stack dialogs. */
  subject.value = "Quarterly numbers";
  sandbox.pendingConfirm = null;
  const before = sandbox.confirmCalls.length;
  const closeBtnEl = doc.querySelector(".compose-close");
  check(!!closeBtnEl, "the rendered composer still exposes Close");
  sandbox.window.requestCloseCompose();
  sandbox.window.requestCloseCompose();
  await flush();
  check(sandbox.confirmCalls.length === before + 1,
    "a repeated close cannot stack confirmation dialogs");
  sandbox.pendingConfirm(true);
  await flush();
  check(modal.open === false, "Discard draft closes the composer");
  check(subject.value === "" && body.innerHTML === "",
    "Discard draft clears the fields instead of dropping them silently");
  check(sandbox.removeCalls.length >= 1, "Discard draft removes the stored draft row");

  console.log("PASS mail-compose-close: " + passed + " checks, " + failed + " failed");
  if (failed) process.exitCode = 1;
})().catch((error) => {
  console.error("FAIL mail-compose-close " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
