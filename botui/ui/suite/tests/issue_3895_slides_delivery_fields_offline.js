#!/usr/bin/env node
"use strict";
/*
 * #3895 — the five Delivery tools stopped rendering before their first input.
 *
 * Custom shows, Sections, Captions, Rehearsal and Handouts all died inside
 * D.field: `label.control = input` throws "Cannot set property control of
 * #<HTMLLabelElement> which has only a getter" in strict mode, so each panel
 * aborted after its local-only notice with zero form fields. Handouts wrote the
 * same read-only property a second time while swapping in a select.
 *
 * Modules 51-59 run over a DOM stub whose `control` is getter only — the shape
 * the browser exposes — and every command opens through the shipped menu. Each
 * dialog is checked for its fields, caption span, label association, dismissal,
 * Escape focus return and the 44px target contract. Offline, no server/browser.
 *
 * Run: node botui/ui/suite/tests/issue_3895_slides_delivery_fields_offline.js
 */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const SUITE = path.resolve(__dirname, "..");
const MODULE_DIR = path.join(SUITE, "slides", "modules");
const CSS_PATH = path.join(SUITE, "slides", "slides-delivery.css");
const MODULES = [
  "51_delivery_state.js", "52_delivery_console.js", "53_delivery_shows.js",
  "54_delivery_sections.js", "55_delivery_captions.js", "56_delivery_rehearsal.js",
  "57_delivery_handouts.js", "58_delivery_recording.js", "59_delivery_init.js"
];
const LABELABLE = ["INPUT", "SELECT", "TEXTAREA"];
let passed = 0;
let failed = 0;
function check(condition, label, detail) {
  if (!condition) {
    throw new Error(label + (detail === undefined ? "" : " :: " + JSON.stringify(detail)));
  }
}
function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.error("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}
/* ---------- minimal DOM, with a getter-only label.control ---------- */
function Element(tag) {
  this.nodeType = 1;
  this.tagName = String(tag || "div").toUpperCase();
  this.className = "";
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this.listeners = {};
  this.style = {};
  this.value = "";
  this.type = "";
  this.min = "";
  this.max = "";
}
Object.defineProperty(Element.prototype, "control", {
  // Read-only, exactly like HTMLLabelElement.control. Any strict-mode write
  // throws, which is the regression this test locks down.
  get: function () {
    for (const child of this.children) {
      if (child.nodeType === 1 && LABELABLE.indexOf(child.tagName) >= 0) return child;
    }
    return null;
  }
});
Object.defineProperty(Element.prototype, "textContent", {
  get: function () {
    return this.children.map(function (child) {
      return child.nodeType === 3 ? child.data : child.textContent;
    }).join("");
  },
  set: function (value) {
    this.children = [];
    const text = String(value === null || value === undefined ? "" : value);
    if (text) this.children.push({ nodeType: 3, data: text });
  }
});
Object.defineProperty(Element.prototype, "id", {
  get: function () { return this.getAttribute("id") || ""; },
  set: function (value) { this.setAttribute("id", value); }
});
function proto(name, fn) { Element.prototype[name] = fn; }
proto("appendChild", function (child) {
  child.parentNode = this;
  this.children.push(child);
  return child;
});
proto("removeChild", function (child) {
  const at = this.children.indexOf(child);
  if (at >= 0) this.children.splice(at, 1);
  child.parentNode = null;
  return child;
});
proto("setAttribute", function (name, value) { this.attributes[name] = String(value); });
proto("getAttribute", function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null;
});
proto("hasAttribute", function (name) {
  return Object.prototype.hasOwnProperty.call(this.attributes, name);
});
proto("addEventListener", function (type, fn) {
  (this.listeners[type] = this.listeners[type] || []).push(fn);
});
proto("removeEventListener", function (type, fn) {
  const rows = this.listeners[type] || [];
  const at = rows.indexOf(fn);
  if (at >= 0) rows.splice(at, 1);
});
proto("focus", function () { document.activeElement = this; });
proto("elements", function () {
  const out = [];
  (function walk(node) {
    for (const child of node.children) {
      if (child.nodeType !== 1) continue;
      out.push(child);
      walk(child);
    }
  })(this);
  return out;
});
proto("querySelectorAll", function (selector) { return queryAll(this, selector); });
proto("querySelector", function (selector) { return queryAll(this, selector)[0] || null; });
function attrMatches(el, cond) {
  const match = cond.match(/^([a-zA-Z-]+)(?:="([^"]*)")?$/);
  if (!match) return false;
  return match[2] === undefined
    ? el.hasAttribute(match[1])
    : el.getAttribute(match[1]) === match[2];
}
function matchesSimple(el, part) {
  if (part[0] === ".") {
    return String(el.className || "").split(/\s+/).indexOf(part.slice(1)) >= 0;
  }
  const tag = (part.match(/^[a-z]+/i) || [null])[0];
  if (tag && el.tagName !== tag.toUpperCase()) return false;
  const nots = [];
  const stripped = part.replace(/:not\(\[([^\]]+)\]\)/g, function (all, cond) {
    nots.push(cond);
    return "";
  });
  const conds = [];
  stripped.replace(/\[([^\]]+)\]/g, function (all, cond) {
    conds.push(cond);
    return all;
  });
  for (const cond of conds) if (!attrMatches(el, cond)) return false;
  for (const cond of nots) if (attrMatches(el, cond)) return false;
  return true;
}
function queryAll(root, selector) {
  const parts = String(selector).split(",").map(function (part) { return part.trim(); });
  return root.elements().filter(function (el) {
    return parts.some(function (part) { return matchesSimple(el, part); });
  });
}
const document = {
  readyState: "complete",
  activeElement: null,
  body: new Element("body"),
  _listeners: {},
  createElement: function (tag) { return new Element(tag); },
  getElementById: function (id) {
    const all = document.body.elements();
    return all.filter(function (el) { return el.getAttribute("id") === id; })[0] || null;
  },
  querySelectorAll: function (selector) { return queryAll(document.body, selector); },
  addEventListener: function (type, fn) {
    (document._listeners[type] = document._listeners[type] || []).push(fn);
  },
  removeEventListener: function (type, fn) {
    const rows = document._listeners[type] || [];
    const at = rows.indexOf(fn);
    if (at >= 0) rows.splice(at, 1);
  }
};
document.body.parentNode = document;
function fire(target, type, init) {
  const event = Object.assign({ type: type, target: target, defaultPrevented: false }, init || {});
  event.preventDefault = function () { event.defaultPrevented = true; };
  event.stopPropagation = function () { event.stopped = true; };
  const path = [];
  for (let current = target; current; current = current.parentNode) path.push(current);
  // Capture phase (document first), then bubble back to the target.
  (document._listeners[type] || []).slice().forEach(function (fn) { fn(event); });
  for (const node of path) {
    (node.listeners && node.listeners[type] ? node.listeners[type] : []).slice()
      .forEach(function (fn) { fn(event); });
  }
  return event;
}
/* ---------- load the shipped modules ---------- */
function makeWorld() {
  const thumbs = new Element("div");
  thumbs.id = "thumbs";
  for (let index = 0; index < 6; index += 1) {
    const thumb = new Element("div");
    thumb.className = "sl-thumb";
    thumbs.appendChild(thumb);
  }
  document.body.appendChild(thumbs);
  const toolsButton = new Element("button");
  toolsButton.id = "slDeliveryToolsBtn";
  document.body.appendChild(toolsButton);
  const store = {};
  const sandbox = {
    window: {
      document: document,
      localStorage: {
        getItem: function (key) {
          return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null;
        },
        setItem: function (key, value) { store[key] = String(value); }
      },
      gbT: function (key, fallback) { return fallback; },
      setInterval: function () { return 0; },
      clearInterval: function () {}
    },
    document: document,
    console: { log: function () {}, warn: function () {}, error: function () {} }
  };
  const context = vm.createContext(sandbox);
  MODULES.forEach(function (rel) {
    vm.runInContext(fs.readFileSync(path.join(MODULE_DIR, rel), "utf8"), context, { filename: rel });
  });
  return { D: sandbox.window.GBSlidesDelivery, toolsButton: toolsButton };
}
const world = makeWorld();
function overlays() {
  return document.body.elements().filter(function (el) { return el.className === "sd-overlay"; });
}
function dialogRoot() {
  const all = overlays();
  const overlay = all[all.length - 1];
  return overlay ? overlay.children[0] : null;
}
function controlsOf(root) {
  return root.elements().filter(function (el) { return LABELABLE.indexOf(el.tagName) >= 0; });
}
function byKey(root, key) {
  return root.elements().filter(function (el) {
    return el.getAttribute("data-i18n") === key;
  })[0] || null;
}
function byTag(root, tag) {
  return root.elements().filter(function (el) { return el.tagName === tag; });
}
const MENU = [
  ["slides-delivery-section-shows", "Custom shows"],
  ["slides-delivery-section-sections", "Sections"],
  ["slides-delivery-section-captions", "Captions"],
  ["slides-delivery-section-rehearsal", "Rehearsal"],
  ["slides-delivery-section-handouts", "Handouts"]
];
function openTool(menuKey) {
  world.toolsButton.focus();
  fire(world.toolsButton, "click");
  const menu = dialogRoot();
  check(menu, "Delivery tools did not open for " + menuKey);
  const entry = byKey(menu, menuKey);
  check(entry, "Delivery tools has no entry " + menuKey);
  fire(entry, "click");
  return dialogRoot();
}
function closeDialog(root) {
  const button = byKey(root, "slides-delivery-close");
  check(button, "dialog has no footer Close");
  fire(button, "click");
  check(overlays().length === 0, "footer Close left a stale overlay");
}
function assertFieldWrappers(root, tool) {
  const controls = controlsOf(root);
  check(controls.length > 0, tool + " rendered a shell with no controls");
  const captions = [];
  for (const control of controls) {
    const wrapper = control.parentNode;
    check(wrapper && wrapper.tagName === "LABEL" && wrapper.className === "sd-field",
      tool + " control is not inside a sd-field label", wrapper && wrapper.className);
    check(wrapper.control === control,
      tool + " native label.control does not resolve the control", control.tagName);
    check(wrapper.controlNode === control,
      tool + " label.controlNode is not the control", control.tagName);
    check(wrapper.getAttribute("data-i18n") === null,
      tool + " puts data-i18n on the label (would wipe the control)");
    const caption = wrapper.children[0];
    check(caption && caption.tagName === "SPAN" && caption.className === "sd-field-label",
      tool + " caption span is missing", control.tagName);
    const captionKey = caption.getAttribute("data-i18n");
    const text = caption.textContent.replace(/\s+/g, " ").trim();
    check(captionKey && text.length > 0, tool + " caption is empty", control.tagName);
    captions.push(captionKey);
  }
  check(new Set(captions).size === captions.length,
    tool + " controls share a caption", captions);
  return controls;
}
/* ---------- tests ---------- */
test("no delivery module assigns the read-only label.control property", function () {
  MODULES.slice(0, 8).forEach(function (rel) {
    const src = fs.readFileSync(path.join(MODULE_DIR, rel), "utf8");
    check(!/\.control\s*=(?!=)/.test(src), rel + " still assigns label.control");
  });
});
test("Custom shows renders name and play-order fields", function () {
  const root = openTool("slides-delivery-section-shows");
  const controls = assertFieldWrappers(root, "Custom shows");
  check(controls.length === 2, "Custom shows should render 2 fields", controls.length);
  check(byTag(root, "INPUT").length === 2, "Custom shows fields are not text inputs");
  const keys = controls.map(function (el) {
    return el.parentNode.children[0].getAttribute("data-i18n");
  });
  check(keys.join(",") === "slides-delivery-name,slides-delivery-shows-order",
    "Custom shows caption keys are wrong", keys);
  check(controls[1].getAttribute("data-i18n-placeholder") ===
    "slides-delivery-shows-order-placeholder", "play-order input has no placeholder key");
  closeDialog(root);
});
test("Sections renders name and start-slide fields", function () {
  const root = openTool("slides-delivery-section-sections");
  const controls = assertFieldWrappers(root, "Sections");
  check(controls.length === 2, "Sections should render 2 fields", controls.length);
  const start = controls[1];
  check(start.type === "number", "start-slide field is not a number input", start.type);
  check(start.min === "1" && start.max === "6",
    "start-slide field has the wrong bounds", [start.min, start.max]);
  check(byKey(root, "slides-delivery-sections-jump"), "Sections jump list heading is missing");
  closeDialog(root);
});
test("Captions renders colour, background and size fields", function () {
  const root = openTool("slides-delivery-section-captions");
  const controls = assertFieldWrappers(root, "Captions");
  check(controls.length === 3, "Captions should render 3 fields", controls.length);
  check(controls[0].type === "color" && controls[1].type === "color",
    "caption colour fields are not colour inputs", [controls[0].type, controls[1].type]);
  const size = controls[2];
  check(size.type === "number" && size.min === "10" && size.max === "48",
    "caption size field has the wrong type or bounds", [size.type, size.min, size.max]);
  check(byTag(root, "BUTTON").some(function (button) {
    return button.getAttribute("data-i18n") === "slides-delivery-captions-toggle";
  }), "Captions toggle button is missing");
  closeDialog(root);
});
test("Rehearsal renders the target field and practice timer", function () {
  const root = openTool("slides-delivery-section-rehearsal");
  const controls = assertFieldWrappers(root, "Rehearsal");
  check(controls.length === 1, "Rehearsal should render its target field", controls.length);
  const target = controls[0];
  check(target.type === "number" && target.min === "0",
    "rehearsal target is not a non-negative number input", [target.type, target.min]);
  check(target.getAttribute("data-i18n-placeholder") ===
    "slides-delivery-rehearsal-target-placeholder", "rehearsal target has no placeholder key");
  check(root.elements().some(function (el) { return el.className === "sd-rehearsal-timer"; }),
    "rehearsal practice timer is missing");
  check(root.elements().some(function (el) {
    return el.getAttribute("data-i18n") === "slides-delivery-rehearsal-none";
  }), "rehearsal timing summary is missing");
  closeDialog(root);
});
test("Handouts renders the slides-per-page select without a duplicate write", function () {
  const root = openTool("slides-delivery-section-handouts");
  const controls = assertFieldWrappers(root, "Handouts");
  check(controls.length === 1, "Handouts should render one select", controls.length);
  const select = controls[0];
  check(select.tagName === "SELECT", "Handouts control is not a select", select.tagName);
  const values = byTag(select, "OPTION").map(function (option) { return option.value; });
  check(values.join(",") === "1,2,4,6", "Handouts select options are wrong", values);
  check(select.value === "4", "Handouts select does not start at 4", select.value);
  check(select.getAttribute("data-i18n-aria-label") === "slides-delivery-handouts-per-page",
    "Handouts select has no accessible name");
  check(root.elements().some(function (el) { return el.id === "sd-handout-count"; }),
    "Handouts page count is missing");
  closeDialog(root);
});
test("opening every Delivery command leaves no stale overlay or page error", function () {
  MENU.forEach(function (entry) {
    const root = openTool(entry[0]);
    check(root.getAttribute("role") === "dialog", entry[1] + " root is not a dialog");
    check(root.getAttribute("aria-modal") === "true", entry[1] + " root is not modal");
    check(root.getAttribute("aria-labelledby"), entry[1] + " has no aria-labelledby");
    const title = byTag(root, "H2")[0];
    check(title && title.textContent.trim().length > 0, entry[1] + " dialog title is empty");
    closeDialog(root);
  });
  check(overlays().length === 0, "a Delivery command left an overlay open");
});
test("#4202 present actions are discoverable in Delivery tools", function () {
  world.toolsButton.focus();
  fire(world.toolsButton, "click");
  const root = dialogRoot();
  check(root, "Delivery tools did not open");
  ["slides-present-from-beginning", "slides-present-from-current",
    "slides-present-view", "slides-present-exit"].forEach(function (key) {
    check(byKey(root, key), "Delivery tools has no " + key + " entry");
  });
  closeDialog(root);
});
test("Escape dismisses a Delivery dialog and restores focus", function () {
  world.toolsButton.focus();
  fire(world.toolsButton, "click");
  check(dialogRoot(), "Delivery tools did not open");
  check(document.activeElement && document.activeElement.tagName === "BUTTON",
    "the dialog did not focus its first control");
  fire(document.body, "keydown", { key: "Escape" });
  check(overlays().length === 0, "Escape did not dismiss the dialog");
  check(document.activeElement === world.toolsButton,
    "Escape did not restore focus to the trigger",
    document.activeElement && document.activeElement.id);
});
test("44px touch targets are declared for every delivery field", function () {
  const css = fs.readFileSync(CSS_PATH, "utf8");
  check(/\.sd-field\{[^}]*display:\s*grid/.test(css), "delivery fields are not a grid");
  check(/\.sd-field :is\(input,select,textarea\)\{[^}]*min-height:\s*44px/.test(css),
    "delivery controls have no 44px min-height");
  check(/\.sd-field :is\(input,select,textarea\)\{[^}]*max-width:\s*100%/.test(css),
    "delivery controls can overflow the dialog");
  check(/\.sd-caption-controls \.sd-field input\[type=color\]\{[^}]*height:\s*44px/.test(css),
    "caption colour swatch is shorter than 44px");
  check(/\.sd-field-label\{/.test(css), "caption span has no style hook");
});
console.log("\nTOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
process.exitCode = failed > 0 ? 1 : 0;
