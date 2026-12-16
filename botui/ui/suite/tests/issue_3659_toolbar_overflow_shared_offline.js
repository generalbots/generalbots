#!/usr/bin/env node
"use strict";

/*
 * #3659 — Docs and Slides share one toolbar overflow implementation.
 *
 * The test boots the shipped `js/toolbar-overflow.js` plus each app adapter in
 * a Node vm with the same synthetic toolbar command list. It proves both apps
 * detect the same hidden commands, render the same menu labels, dispatch a
 * command exactly once, close on a document click and keep the chevron hidden
 * when nothing overflows. It also pins the existing 44px touch targets, the
 * localized keys in all ten catalogs and the local-only (no CDN) module.
 *
 * No browser, server, database or cargo.
 * Run: node botui/ui/suite/tests/issue_3659_toolbar_overflow_shared_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const COMMAND = path.join(SUITE, "js/toolbar-command.js");
const SHARED = path.join(SUITE, "js/toolbar-overflow.js");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = [
  "docs-overflow-more",
  "docs-overflow-empty",
  "slides-overflow-more",
  "slides-overflow-empty",
  "toolbar-overflow-command"
];
const LABELS = ["Undo", "Bold", "Align left", "Insert table", "Share"];
const APPS = {
  docs: {
    adapter: "docs/modules/18_toolbar_overflow.js",
    containerClass: "docs-toolbar-row docs-toolbar-row-main",
    moreKey: "docs-overflow-more"
  },
  slides: {
    adapter: "slides/modules/08_toolbar_overflow.js",
    containerClass: "slides-toolbar-row slides-toolbar-row-main",
    moreKey: "slides-overflow-more"
  }
};

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("PASS " + name);
  } catch (error) {
    failed += 1;
    console.error("FAIL " + name + " — " + (error && error.message ? error.message : error));
  }
}

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function matchCompound(el, compound) {
  let rest = compound;
  const tag = /^[a-zA-Z][\w-]*/.exec(rest);
  if (tag) {
    if (String(el.tagName).toLowerCase() !== tag[0].toLowerCase()) return false;
    rest = rest.slice(tag[0].length);
  }
  const token = /([.#])([\w-]+)|\[([\w-]+)(?:=(?:"([^"]*)"|'([^']*)'))?\]/g;
  let match;
  let consumed = 0;
  while ((match = token.exec(rest))) {
    consumed += match[0].length;
    if (match[1] === ".") {
      if (!el.classList.contains(match[2])) return false;
    } else if (match[1] === "#") {
      if (el.id !== match[2]) return false;
    } else {
      if (!el.hasAttribute(match[3])) return false;
      const value = match[4] !== undefined ? match[4] : match[5];
      if (value !== undefined && el.getAttribute(match[3]) !== value) return false;
    }
  }
  return consumed === rest.length;
}

function matchesSelector(el, selector) {
  return selector.split(",").some(function (part) {
    const tokens = part.trim().split(/\s+/).filter(Boolean);
    if (!tokens.length || !matchCompound(el, tokens[tokens.length - 1])) return false;
    let node = el.parentNode;
    for (let index = tokens.length - 2; index >= 0; index -= 1) {
      while (node && !matchCompound(node, tokens[index])) node = node.parentNode;
      if (!node) return false;
      node = node.parentNode;
    }
    return true;
  });
}

class Element {
  constructor(document, tagName) {
    this.ownerDocument = document;
    this.tagName = String(tagName).toUpperCase();
    this.parentNode = null;
    this.children = [];
    this.attributes = Object.create(null);
    this.listeners = Object.create(null);
    this.style = {};
    this.className = "";
    this.id = "";
    this.type = "";
    this.value = "";
    this.disabled = false;
    this.hidden = false;
    this._text = "";
    this._rect = { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 };
    this._scrollWidth = 0;
    this._clientWidth = 0;
    this._clicks = 0;
  }

  get classList() {
    const self = this;
    const list = function () {
      return self.className.split(/\s+/).filter(Boolean);
    };
    return {
      contains: function (name) { return list().indexOf(name) !== -1; },
      add: function (name) {
        if (list().indexOf(name) !== -1) return;
        self.className = (self.className + " " + name).trim();
      },
      remove: function (name) {
        self.className = list().filter(function (item) { return item !== name; }).join(" ");
      },
      toggle: function (name, force) {
        const on = force === undefined ? list().indexOf(name) === -1 : !!force;
        if (on) this.add(name); else this.remove(name);
        return on;
      }
    };
  }

  get textContent() {
    return this._text + this.children.map(function (child) { return child.textContent; }).join("");
  }

  set textContent(value) {
    this._text = String(value == null ? "" : value);
    this.children = [];
  }

  get innerHTML() { return this._html || ""; }

  set innerHTML(value) {
    this._html = String(value == null ? "" : value);
    if (this._html === "") this.children = [];
  }

  get scrollWidth() { return this._scrollWidth; }
  set scrollWidth(value) { this._scrollWidth = value; }
  get clientWidth() { return this._clientWidth; }
  set clientWidth(value) { this._clientWidth = value; }
  get offsetWidth() { return this._rect.width; }

  getBoundingClientRect() { return this._rect; }
  scrollIntoView() {}
  focus() { if (this.ownerDocument) this.ownerDocument.activeElement = this; }

  appendChild(child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    return child;
  }

  insertBefore(child, reference) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    const index = reference ? this.children.indexOf(reference) : -1;
    if (index === -1) this.children.push(child);
    else this.children.splice(index, 0, child);
    return child;
  }

  removeChild(child) {
    const index = this.children.indexOf(child);
    if (index !== -1) this.children.splice(index, 1);
    child.parentNode = null;
    return child;
  }

  setAttribute(name, value) {
    const key = String(name).toLowerCase();
    this.attributes[key] = String(value);
    if (key === "id") this.id = String(value);
  }

  getAttribute(name) {
    const key = String(name).toLowerCase();
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
  }

  hasAttribute(name) {
    return Object.prototype.hasOwnProperty.call(this.attributes, String(name).toLowerCase());
  }

  removeAttribute(name) { delete this.attributes[String(name).toLowerCase()]; }

  addEventListener(type, listener) {
    (this.listeners[type] || (this.listeners[type] = [])).push(listener);
  }

  dispatchEvent(event) {
    if (!event.target) event.target = this;
    let node = this;
    while (node) {
      event.currentTarget = node;
      const list = node.listeners && node.listeners[event.type];
      if (list) list.slice().forEach(function (listener) { listener.call(node, event); });
      node = node.parentNode;
    }
    return true;
  }

  click() {
    this._clicks += 1;
    this.dispatchEvent({
      type: "click",
      target: this,
      preventDefault: function () {},
      stopPropagation: function () {}
    });
  }

  querySelectorAll(selector) {
    const out = [];
    const walk = (node) => {
      node.children.forEach((child) => {
        if (matchesSelector(child, selector)) out.push(child);
        walk(child);
      });
    };
    walk(this);
    return out;
  }

  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
}

function createDocument() {
  const document = {
    readyState: "complete",
    activeElement: null,
    listeners: Object.create(null),
    body: null,
    documentElement: null,
    createElement: function (tag) { return new Element(document, tag); },
    addEventListener: function (type, listener) {
      (document.listeners[type] || (document.listeners[type] = [])).push(listener);
    },
    dispatchEvent: function (event) {
      if (!event.target) event.target = document;
      (document.listeners[event.type] || []).slice().forEach(function (listener) {
        listener.call(document, event);
      });
      return true;
    },
    querySelectorAll: function (selector) { return document.body.querySelectorAll(selector); },
    querySelector: function (selector) { return document.body.querySelector(selector); }
  };
  document.body = new Element(document, "body");
  document.documentElement = new Element(document, "html");
  document.documentElement.appendChild(document.body);
  return document;
}

function buildToolbar(document, app, wide) {
  const container = document.createElement("div");
  container.className = APPS[app].containerClass;
  container._rect = { left: 0, right: 200, top: 10, bottom: 50, width: 200, height: 40 };
  container.scrollWidth = wide ? 800 : 420;
  container.clientWidth = wide ? 800 : 200;
  document.body.appendChild(container);

  const commands = LABELS.map(function (label, index) {
    const command = document.createElement("button");
    command.setAttribute("aria-label", label);
    const visible = wide || index < 2;
    const left = visible ? index * 70 : 210 + (index - 2) * 70;
    command._rect = { left: left, right: left + 60, top: 12, bottom: 48, width: 60, height: 36 };
    container.appendChild(command);
    return { el: command, label: label };
  });

  const storage = document.createElement("input");
  storage.setAttribute("type", "hidden");
  storage.id = "fmtColor";
  storage._rect = { left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 };
  container.appendChild(storage);

  return { container: container, commands: commands };
}

function boot(app, wide) {
  const document = createDocument();
  const toolbar = buildToolbar(document, app, wide);
  const tCalls = [];
  const window = {
    document: document,
    console: console,
    innerWidth: 1280,
    innerHeight: 800,
    gbT: function (key, fallback) { tCalls.push(key); return fallback; },
    gbLogError: function () {},
    addEventListener: function () {},
    setTimeout: function () { return 0; },
    getComputedStyle: function (element) {
      return { position: element.style.position || "static" };
    }
  };
  window.window = window;
  window.globalThis = window;
  vm.createContext(window);
  vm.runInContext(fs.readFileSync(COMMAND, "utf8"), window, { filename: "js/toolbar-command.js" });
  vm.runInContext(fs.readFileSync(SHARED, "utf8"), window, { filename: "js/toolbar-overflow.js" });
  vm.runInContext(readSuite(APPS[app].adapter), window, { filename: APPS[app].adapter });

  const buttons = toolbar.container.children.filter(function (child) {
    return child.classList.contains("toolbar-overflow-btn");
  });
  assert.strictEqual(buttons.length, 1, app + " must inject one chevron");
  const menu = document.body.querySelectorAll(".toolbar-overflow-menu")[0];
  assert.ok(menu, app + " must create one menu");
  return {
    document: document,
    container: toolbar.container,
    commands: toolbar.commands,
    btn: buttons[0],
    menu: menu,
    tCalls: tCalls
  };
}

function exercise(app, wide) {
  const env = boot(app, wide);
  if (wide) {
    assert.strictEqual(env.btn.classList.contains("visible"), false, app + " wide chevron hidden");
    assert.strictEqual(env.menu.hidden, true, app + " wide menu hidden");
    return { overflow: false, expanded: env.btn.getAttribute("aria-expanded") };
  }

  assert.strictEqual(env.btn.classList.contains("visible"), true, app + " chevron visible");
  assert.strictEqual(env.menu.hidden, true, app + " menu starts hidden");
  assert.strictEqual(env.btn.getAttribute("aria-expanded"), "false", app + " expanded starts false");

  env.btn.click();
  assert.strictEqual(env.menu.hidden, false, app + " menu opens");
  assert.strictEqual(env.btn.getAttribute("aria-expanded"), "true", app + " expanded opens");

  const entries = env.menu.querySelectorAll(".tb-overflow-item");
  const labels = entries.map(function (entry) { return entry.textContent; });
  assert.deepStrictEqual(labels, ["Align left", "Insert table", "Share"], app + " hidden commands");

  entries[1].click();
  assert.strictEqual(env.commands[3].el._clicks, 1, app + " dispatches the command once");
  assert.strictEqual(env.menu.hidden, true, app + " menu closes after dispatch");
  assert.strictEqual(env.btn.getAttribute("aria-expanded"), "false", app + " expanded closes");

  env.btn.click();
  assert.strictEqual(env.menu.hidden, false, app + " menu reopens");
  env.document.dispatchEvent({ type: "click", target: env.document });
  assert.strictEqual(env.menu.hidden, true, app + " document click closes");

  assert.ok(env.tCalls.indexOf(APPS[app].moreKey) !== -1, app + " uses its catalog key");
  return {
    overflow: true,
    labels: labels,
    expanded: env.btn.getAttribute("aria-expanded"),
    dispatched: env.commands[3].el._clicks,
    documentClosed: env.menu.hidden
  };
}

test("Docs and Slides produce the same overflow behaviour", function () {
  assert.deepStrictEqual(exercise("docs"), exercise("slides"));
});

test("Docs and Slides keep the chevron hidden without overflow", function () {
  assert.deepStrictEqual(exercise("docs", true), exercise("slides", true));
});

test("shared modules are local, token-only and below 450 lines", function () {
  [COMMAND, SHARED].forEach(function (file) {
    const source = fs.readFileSync(file, "utf8");
    assert.ok(!/https?:\/\//.test(source), file + " must not load a CDN");
    assert.ok(!/#[0-9a-f]{3,8}\b/i.test(source), file + " must not add hex colours");
    assert.ok(!/rgba?\(/i.test(source), file + " must not add rgb colours");
    const lines = source.split(/\r?\n/).length;
    assert.ok(lines < 450, file + " has " + lines + " lines");
  });
});

test("both apps load the shared module before their adapter", function () {
  const docs = readSuite("docs/docs.html");
  const slides = readSuite("slides/slides.html");
  assert.ok(docs.indexOf("/suite/js/toolbar-command.js") !== -1);
  assert.ok(docs.indexOf("/suite/js/toolbar-command.js") < docs.indexOf("/suite/js/toolbar-overflow.js"));
  assert.ok(docs.indexOf("/suite/js/toolbar-overflow.js") < docs.indexOf("/suite/docs/modules/18_toolbar_overflow.js"));
  assert.ok(slides.indexOf("/suite/js/toolbar-command.js") !== -1);
  assert.ok(slides.indexOf("/suite/js/toolbar-command.js") < slides.indexOf("/suite/js/toolbar-overflow.js"));
  assert.ok(slides.indexOf("/suite/js/toolbar-overflow.js") < slides.indexOf("/suite/slides/modules/08_toolbar_overflow.js"));
});

test("44px overflow targets are preserved in both apps", function () {
  const docs = readSuite("docs/docs-mobile.css");
  const slides = readSuite("slides/slides.css");
  assert.ok(/\.toolbar-overflow-btn\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;/.test(docs));
  assert.ok(/\.toolbar-overflow-menu \.tb-overflow-item\s*\{[^}]*min-height:\s*44px;/.test(docs));
  assert.ok(/\.toolbar-overflow-btn\s*\{\s*min-width:\s*44px;\s*min-height:\s*44px;/.test(slides));
  assert.ok(/\.toolbar-overflow-menu \.tb-overflow-item\s*\{[^}]*min-height:\s*44px;/.test(slides));
});

test("overflow keys exist in all ten locale catalogs", function () {
  LOCALES.forEach(function (locale) {
    const dir = path.join(ROOT, "botlib", "locales", locale);
    const catalog = fs.readdirSync(dir)
      .filter(function (file) { return file.endsWith(".ftl"); })
      .map(function (file) { return fs.readFileSync(path.join(dir, file), "utf8"); })
      .join("\n");
    KEYS.forEach(function (key) {
      assert.ok(new RegExp("^" + key + "\\s*=", "m").test(catalog), locale + " is missing " + key);
    });
  });
});

if (failed) {
  console.error("FAILED " + failed + " of " + (passed + failed));
  process.exit(1);
}
console.log("PASSED " + passed + " / " + passed);
