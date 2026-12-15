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
 *   - closing unregisters the overlay, so the shell shortcut works again.
 *
 * Run: node botui/ui/suite/tests/issue_3862_slides_ai_keyboard_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const KEYBOARD = path.join(SUITE, "js", "gb-keyboard.js");
const AI_DIALOG = path.join(SUITE, "slides", "modules", "04b_ai_dialog.js");
const SLIDES_HTML = path.join(SUITE, "slides", "slides.html");
const AI_MODAL_RS = path.resolve(SUITE, "..", "..", "..", "botserver", "crates",
  "botslides", "src", "ui_fragments", "modals.rs");

let passed = 0;
let failed = 0;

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

/* ---- tiny DOM with a real capture/bubble event path ---------------------- */

const COMPOUND = /([#.]?[\w-]+)|(\[[^\]]+\])/g;

function matches(node, compound) {
  const tokens = compound.match(COMPOUND) || [];
  return tokens.every(function (token) {
    if (token[0] === "#") return node.getAttribute("id") === token.slice(1);
    if (token[0] === ".") {
      return String(node.className || "").split(/\s+/).indexOf(token.slice(1)) >= 0;
    }
    if (token[0] === "[") {
      const body = token.slice(1, -1);
      const eq = body.indexOf("=");
      const name = eq < 0 ? body : body.slice(0, eq);
      const raw = eq < 0 ? null : body.slice(eq + 1).trim().replace(/^["']|["']$/g, "");
      const value = node.getAttribute(name);
      return value !== null && (eq < 0 || value === raw);
    }
    return String(node.tagName || "").toUpperCase() === token.toUpperCase();
  });
}

function splitSelector(selector) {
  return String(selector).split(",").map(function (part) { return part.trim(); });
}

function descendants(node, out) {
  (node.children || []).forEach(function (child) {
    out.push(child);
    descendants(child, out);
  });
  return out;
}

function queryAll(root, selector) {
  const wanted = splitSelector(selector);
  return descendants(root, []).filter(function (node) {
    return wanted.some(function (compound) { return matches(node, compound); });
  });
}

let activeDoc = null;

function El(tag) {
  const node = {
    nodeType: 1,
    tagName: String(tag || "").toUpperCase(),
    attrs: {},
    children: [],
    parentNode: null,
    className: "",
    style: {},
    hidden: false,
    disabled: false,
    textContent: "",
    value: "",
    _listeners: { capture: {}, bubble: {} },
    getAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
    },
    setAttribute: function (name, value) { node.attrs[name] = String(value); },
    removeAttribute: function (name) { delete node.attrs[name]; },
    hasAttribute: function (name) { return node.getAttribute(name) !== null; },
    appendChild: function (child) {
      if (child.parentNode) child.parentNode.removeChild(child);
      node.children.push(child);
      child.parentNode = node;
      return child;
    },
    removeChild: function (child) {
      const at = node.children.indexOf(child);
      if (at >= 0) node.children.splice(at, 1);
      if (child.parentNode === node) child.parentNode = null;
      return child;
    },
    remove: function () { if (node.parentNode) node.parentNode.removeChild(node); },
    contains: function (other) {
      let current = other;
      while (current) {
        if (current === node) return true;
        current = current.parentNode;
      }
      return false;
    },
    closest: function (selector) {
      const compounds = splitSelector(selector);
      let current = node;
      while (current && current.nodeType === 1) {
        if (compounds.some(function (compound) { return matches(current, compound); })) {
          return current;
        }
        current = current.parentNode;
      }
      return null;
    },
    querySelectorAll: function (selector) { return queryAll(node, selector); },
    querySelector: function (selector) { return queryAll(node, selector)[0] || null; },
    focus: function () { if (activeDoc) activeDoc.activeElement = node; },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? node._listeners.capture : node._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? node._listeners.capture : node._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  Object.defineProperty(node, "id", {
    get: function () { return node.getAttribute("id") || ""; },
    set: function (value) { node.setAttribute("id", value); },
  });
  return node;
}

function makeDocument() {
  const body = El("body");
  const doc = {
    nodeType: 9,
    readyState: "complete",
    activeElement: null,
    body: body,
    documentElement: body,
    _listeners: { capture: {}, bubble: {} },
    createElement: function (tag) { return El(tag); },
    getElementById: function (id) { return queryAll(body, "#" + id)[0] || null; },
    querySelectorAll: function (selector) { return queryAll(body, selector); },
    querySelector: function (selector) { return queryAll(body, selector)[0] || null; },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? doc._listeners.capture : doc._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? doc._listeners.capture : doc._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  body.parentNode = doc;
  activeDoc = doc;
  return doc;
}

function makeWindow() {
  const win = {
    _listeners: { capture: {}, bubble: {} },
    setTimeout: function (fn, ms) { return setTimeout(fn, ms); },
    clearTimeout: function (id) { clearTimeout(id); },
    addEventListener: function (type, fn, capture) {
      const bucket = capture ? win._listeners.capture : win._listeners.bubble;
      (bucket[type] = bucket[type] || []).push(fn);
    },
    removeEventListener: function (type, fn, capture) {
      const bucket = capture ? win._listeners.capture : win._listeners.bubble;
      const list = bucket[type] || [];
      const at = list.indexOf(fn);
      if (at >= 0) list.splice(at, 1);
    },
  };
  return win;
}

function runListeners(nodes, type, capture, event) {
  nodes.forEach(function (node) {
    if (!node || !node._listeners) return;
    const bucket = node._listeners[capture ? "capture" : "bubble"];
    const list = (bucket[type] || []).slice();
    list.forEach(function (fn) {
      if (event.__immediate) return;
      fn(event);
    });
  });
}

function fire(node, type, init) {
  const event = Object.assign({ type: type, target: node, defaultPrevented: false }, init || {});
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () { event.__stopped = true; };
  event.stopImmediatePropagation = function () {
    event.__stopped = true;
    event.__immediate = true;
  };
  const path = [];
  for (let current = node; current; current = current.parentNode) path.push(current);
  const win = activeEnv.win;
  const captureChain = [win].concat(path.slice().reverse());
  runListeners(captureChain, type, true, event);
  if (!event.__immediate) runListeners(path, type, false, event);
  if (!event.__immediate) runListeners([win], type, false, event);
  return event;
}

function key(key, extra) {
  return Object.assign({ key: key, keyCode: 0, which: 0, isComposing: false }, extra || {});
}

/* ---- environment -------------------------------------------------------- */

let activeEnv = null;

function load() {
  const doc = makeDocument();
  const win = makeWindow();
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

function openAiModal(env) {
  const modal = El("div");
  modal.className = "sl-modal";
  modal.id = "ai-modal";
  modal.style.display = "flex";
  const header = El("div");
  header.className = "sl-modal-header";
  const closeBtn = El("button");
  closeBtn.setAttribute("data-slides-ai-close", "1");
  closeBtn.setAttribute("type", "button");
  const body = El("div");
  body.className = "sl-modal-body";
  header.appendChild(closeBtn);
  modal.appendChild(header);
  modal.appendChild(body);
  env.host.appendChild(modal);
  fire(env.doc, "htmx:afterSwap", {
    detail: { target: env.host, pathInfo: { requestPath: "/suite/slides/modals/ai" } },
  });

  /* The form body arrives in a second swap (hx-trigger="load"). */
  const form = El("form");
  const prompt = El("textarea");
  prompt.setAttribute("name", "prompt");
  const submit = El("button");
  submit.setAttribute("type", "submit");
  form.appendChild(prompt);
  form.appendChild(submit);
  body.appendChild(form);
  fire(env.doc, "htmx:afterSwap", {
    detail: { target: body, pathInfo: { requestPath: "/suite/slides/forms/ai" } },
  });

  return { modal: modal, body: body, prompt: prompt, closeBtn: closeBtn, submit: submit };
}

function modalIn(env) {
  return env.host.querySelector("#ai-modal");
}

/* ---- run ---------------------------------------------------------------- */

function main() {
  /* Markup ships dialog semantics and loads the module. */
  const modalSource = fs.readFileSync(AI_MODAL_RS, "utf8");
  check(/id="ai-modal"[^>]*role="dialog"/.test(modalSource),
    "the AI fragment declares role=dialog");
  check(/id="ai-modal"[^>]*aria-modal="true"/.test(modalSource),
    "the AI fragment declares aria-modal=true");
  check(/data-slides-ai-close/.test(modalSource),
    "the fragment close button is wired to the dialog module");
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

  console.log("issue_3862_slides_ai_keyboard_offline: " + passed + " passed, " + failed + " failed");
  process.exit(failed === 0 ? 0 : 1);
}

main();
