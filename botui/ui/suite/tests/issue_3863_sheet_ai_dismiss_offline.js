#!/usr/bin/env node
"use strict";

/*
 * #3863 — the Sheets AI panel had no dismissal path and covered the toolbar
 * button that opened it. The panel was a plain block inside the fixed,
 * full-viewport `.modal-host`, Escape in the prompt was swallowed by the typing
 * guard of the window shortcut, and focus stayed in the panel.
 *
 * This offline regression drives the shipped `01d_ai_dismiss.js` in the tiny
 * DOM and proves:
 *   1. the panel is positioned below its launcher at desktop width and at
 *      390x844, and the two rectangles never intersect;
 *   2. a short viewport puts the card above the launcher instead of over it;
 *   3. the 44px Close button removes only the assistant and returns focus to
 *      the launcher;
 *   4. Escape in the prompt and on the submit button closes the assistant,
 *      prevents the window shortcut and returns focus;
 *   5. the open-only keydown/resize listeners are removed again on close;
 *   6. Escape outside the panel and a closed panel never block the shortcut;
 *   7. repeated opens keep a single panel.
 *
 * No server, browser, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3863_sheet_ai_dismiss_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("../../../tests/lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MODULE = "botui/ui/suite/sheet/sheet-inline/01d_ai_dismiss.js";
const CSS = "botui/ui/suite/sheet/css/20_ai_panel.css";
const SHEET = "botui/ui/suite/sheet/sheet.html";
const FRAGMENT = "botserver/crates/botsheet/src/ui_fragments/modals.rs";
const MODAL_PATH = "/suite/sheet/modals/ai";

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail === undefined ? "" : " — " + detail));
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

const PANEL =
  '<div class="ss-panel sheet-ai-panel" id="ai-panel" role="region" ' +
  'aria-label="Sheet assistant" data-sheet-ai-panel="1">' +
  '<div class="sheet-ai-header"><span class="sheet-ai-mark" aria-hidden="true">✨</span>' +
  '<h3 class="sheet-ai-title" id="ai-panel-title">AI Assistant</h3>' +
  '<button type="button" class="sheet-ai-close" data-sheet-ai-close="1" ' +
  'aria-label="Close assistant" title="Close assistant"><span aria-hidden="true">×</span></button></div>' +
  '<form hx-post="/api/sheet/ai" hx-swap="none">' +
  '<textarea class="sheet-ai-prompt" name="command" rows="3" required>QA-42</textarea>' +
  '<button type="submit" class="sheet-ai-submit">Ask AI</button></form>' +
  '<div id="ai-response" class="sheet-ai-response" role="status" aria-live="polite"></div></div>';

function makeEnvironment() {
  const document = createDocument();
  const listeners = { resize: [] };
  const sandbox = {
    console,
    JSON,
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
    gbT: (key, fallback) => fallback,
    innerWidth: 1366,
    innerHeight: 768,
    addEventListener(type, listener) {
      (listeners[type] || (listeners[type] = [])).push(listener);
    },
    removeEventListener(type, listener) {
      listeners[type] = (listeners[type] || []).filter((item) => item !== listener);
    },
    SheetAI: { pending: {} },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MODULE), sandbox, { filename: path.basename(MODULE) });

  const trigger = document.createElement("button");
  trigger.id = "sheetAiBtn";
  trigger.setAttribute("aria-label", "AI assistant");
  setRect(trigger, { left: 1138, top: 6, width: 32, height: 28 });
  document.body.appendChild(trigger);

  const host = document.createElement("div");
  host.className = "modal-host";
  host.id = "sheet-modal-container";
  document.body.appendChild(host);

  return { document, sandbox, trigger, host, listeners };
}

function viewport(env, width, height) {
  env.sandbox.innerWidth = width;
  env.sandbox.innerHeight = height;
}

function setRect(element, rect) {
  element._rect = {
    left: rect.left,
    top: rect.top,
    width: rect.width,
    height: rect.height,
    right: rect.left + rect.width,
    bottom: rect.top + rect.height,
  };
  return element;
}

function open(env) {
  env.trigger.focus();
  env.trigger.dispatchEvent({
    type: "htmx:beforeRequest",
    detail: { elt: env.trigger, target: env.host, pathInfo: { requestPath: MODAL_PATH } },
  });
  env.host.innerHTML = PANEL;
  env.host.dispatchEvent({
    type: "htmx:afterSwap",
    detail: { target: env.host, pathInfo: { requestPath: MODAL_PATH } },
  });
  return env.host.querySelector("#ai-panel");
}

function escape(target) {
  const event = {
    type: "keydown",
    key: "Escape",
    target,
    defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    stopPropagation() { this.stopped = true; },
    stopImmediatePropagation() { this.stopped = true; },
  };
  target.dispatchEvent(event);
  return event;
}

function panelRect(box) {
  return {
    left: box.left,
    top: box.top,
    right: box.left + box.width,
    bottom: box.top + Math.min(box.maxHeight, 320),
  };
}

function intersects(a, b) {
  return a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
}

function assertClearOfTrigger(env, label) {
  const panel = env.host.querySelector("#ai-panel");
  const box = panel && panel.__sheetAiBox;
  const trigger = env.trigger._rect;
  check(box !== undefined, label + ": panel received a placement", JSON.stringify(box));
  if (!box) return;
  const rect = panelRect(box);
  const triggerRect = { left: trigger.left, top: trigger.top, right: trigger.right, bottom: trigger.bottom };
  check(!intersects(rect, triggerRect), label + ": panel never covers the launcher",
    JSON.stringify({ panel: rect, trigger: triggerRect }));
  check(box.top >= triggerRect.bottom || rect.bottom <= triggerRect.top,
    label + ": panel is docked on one side of the launcher",
    JSON.stringify({ placement: box.placement, panel: rect, trigger: triggerRect }));
  check(rect.left >= 12, label + ": panel keeps the left margin", String(rect.left));
  check(rect.right <= env.sandbox.innerWidth - 12, label + ": panel keeps the right margin", String(rect.right));
  check(rect.top >= 0 && rect.bottom <= env.sandbox.innerHeight, label + ": panel stays in the viewport",
    JSON.stringify({ panel: rect, height: env.sandbox.innerHeight }));
}

function main() {
  /* Static contract: shipped CSS, loader and server fragment carry the panel. */
  const css = read(CSS);
  const sheet = read(SHEET);
  const fragment = read(FRAGMENT);
  check(/\.sheet-ai-close\s*\{[^}]*min-inline-size:\s*44px/.test(css), "Close control has a 44px target");
  check(/\.sheet-ai-close\s*\{[^}]*min-block-size:\s*44px/.test(css), "Close control has a 44px height");
  check(sheet.includes("sheet-inline/01d_ai_dismiss.js"), "sheet.html loads the dismiss module");
  check(sheet.includes("/suite/sheet/css/20_ai_panel.css"), "sheet.html loads the panel CSS");
  check(fragment.includes("data-sheet-ai-close"), "server fragment renders the Close control");
  check(fragment.includes('role="region"'), "server fragment renders a named region");
  check(fragment.includes('role="status" aria-live="polite"'), "response region is announced politely");

  /* Desktop 1366x768. */
  const env = makeEnvironment();
  let panel = open(env);
  check(!!panel, "opening the assistant mounts one panel");
  check(env.document.activeElement === panel.querySelector("textarea"), "focus moves into the prompt");
  check(env.trigger.getAttribute("aria-expanded") === "true", "launcher reports the open panel");
  assertClearOfTrigger(env, "desktop");
  check(panel.__sheetAiBox.placement === "below", "desktop card sits below the launcher", panel.__sheetAiBox.placement);
  check(panel.__sheetAiBox.width <= 380, "desktop card keeps the 380px cap", String(panel.__sheetAiBox.width));

  /* Close button: only the panel is removed, focus returns to the launcher. */
  const baselineKeys = (env.document._listeners.keydown || []).length;
  panel.querySelector("[data-sheet-ai-close]").click();
  check(env.host.querySelector("#ai-panel") === null, "Close removes the assistant");
  check(env.document.activeElement === env.trigger, "Close returns focus to the launcher",
    env.document.activeElement && env.document.activeElement.id);
  check(env.trigger.getAttribute("aria-expanded") === "false", "launcher reports the closed panel");
  check((env.document._listeners.keydown || []).length === 0,
    "Close removes the open-only keydown listener",
    JSON.stringify({ before: baselineKeys, after: (env.document._listeners.keydown || []).length }));
  check((env.listeners.resize || []).length === 0, "Close removes the resize listener");

  /* Escape in the prompt: closes only the assistant, blocks the window shortcut. */
  panel = open(env);
  const prompt = panel.querySelector("textarea");
  const promptEscape = escape(prompt);
  check(promptEscape.defaultPrevented === true, "Escape in the prompt prevents the default action");
  check(promptEscape.stopped === true, "Escape in the prompt does not reach the window shortcut");
  check(env.host.querySelector("#ai-panel") === null, "Escape in the prompt closes the assistant");
  check(env.document.activeElement === env.trigger, "Escape returns focus to the launcher");

  /* Escape on the submit button. */
  panel = open(env);
  const submitEscape = escape(panel.querySelector("button[type='submit']"));
  check(submitEscape.defaultPrevented === true, "Escape on submit prevents the default action");
  check(env.host.querySelector("#ai-panel") === null, "Escape on submit closes the assistant");

  /* Escape outside the panel belongs to the rest of the app. */
  panel = open(env);
  const outside = escape(env.trigger);
  check(outside.defaultPrevented === false, "Escape outside the panel is not consumed");
  check(env.host.querySelector("#ai-panel") === panel, "Escape outside the panel leaves it open");
  escape(panel.querySelector("textarea"));

  /* Nothing open: Escape stays a no-op. */
  const idle = escape(env.trigger);
  check(idle.defaultPrevented === false, "Escape with no assistant is not consumed");
  check((env.listeners.resize || []).length === 0, "no listener outlives the closed assistant");

  /* Repeated opens replace the panel instead of stacking copies. */
  open(env);
  panel = open(env);
  check(env.document.querySelectorAll("#ai-panel").length === 1, "repeated opens keep one panel");
  escape(panel.querySelector("textarea"));

  /* Another dialog reuses the modal host: dormant listeners are released. */
  open(env);
  env.host.innerHTML = '<div class="ss-modal">Share</div>';
  env.host.dispatchEvent({
    type: "htmx:afterSwap",
    detail: { target: env.host, pathInfo: { requestPath: "/suite/sheet/modals/share" } },
  });
  check((env.document._listeners.keydown || []).length === 0, "a replaced panel releases the keydown listener");
  check((env.listeners.resize || []).length === 0, "a replaced panel releases the resize listener");

  /* 390x844 phone viewport. */
  viewport(env, 390, 844);
  setRect(env.trigger, { left: 330, top: 6, width: 40, height: 40 });
  panel = open(env);
  assertClearOfTrigger(env, "390x844");
  check(panel.__sheetAiBox.width === 366, "phone card uses the narrow viewport", String(panel.__sheetAiBox.width));
  check(panel.__sheetAiBox.left === 12, "phone card keeps a 12px gutter", String(panel.__sheetAiBox.left));
  escape(panel.querySelector("textarea"));

  /* Short viewport: not enough room below, so the card ends above the launcher. */
  viewport(env, 1366, 300);
  setRect(env.trigger, { left: 1130, top: 200, width: 36, height: 32 });
  panel = open(env);
  assertClearOfTrigger(env, "short viewport");
  check(panel.__sheetAiBox.placement === "above", "short viewport flips the card above", panel.__sheetAiBox.placement);
  escape(panel.querySelector("textarea"));

  /* Windowed host: offsets are host-relative, so a transformed/anchored modal
     host cannot push the card back over its launcher. */
  viewport(env, 1366, 768);
  setRect(env.host, { left: 120, top: 80, width: 1100, height: 600 });
  setRect(env.trigger, { left: 1020, top: 100, width: 32, height: 28 });
  panel = open(env);
  const offsetBox = panel.__sheetAiBox;
  const localTriggerBottom = 100 - 80 + 28;
  check(panel.style.position === "absolute", "card is positioned inside the modal host");
  check(offsetBox.top >= localTriggerBottom, "windowed host keeps the card below the launcher",
    JSON.stringify({ box: offsetBox, triggerBottom: localTriggerBottom }));
  check(offsetBox.left + offsetBox.width <= 1100 - 12, "windowed host keeps the right gutter",
    String(offsetBox.left + offsetBox.width));
  check(offsetBox.top + Math.min(offsetBox.maxHeight, 320) <= 600, "windowed host keeps the card inside",
    String(offsetBox.top + Math.min(offsetBox.maxHeight, 320)));
  escape(panel.querySelector("textarea"));

  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
}

main();
