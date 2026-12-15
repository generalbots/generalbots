#!/usr/bin/env node
"use strict";

/*
 * #3746 — the folder rail is re-rendered by htmx, so a late folder must still
 * select itself. The shipped `mail/modules/04_search_accounts.js` now delegates
 * clicks from the document; the old code bound `.nav-item[data-folder]` nodes
 * once at boot and left every folder rendered afterwards inert, pinning
 * currentFolder to "inbox".
 *
 * This test boots the module against a deliberately EMPTY #mail-folders rail,
 * injects the folders afterwards, and dispatches a real click through the
 * document listener. It asserts the model, the active class, the title, the
 * chip and the next search request all follow the clicked folder.
 *
 * The shared harness returns null from El.closest() and has a no-op
 * document.dispatchEvent(), so this file builds a tiny local DOM instead of
 * changing the harness for the other offline tests.
 *
 * Run: node botui/ui/suite/tests/issue_3746_mail_folder_delegation_offline.js
 *
 * Proof the test catches the old binding (expected to FAIL):
 *   GB_SIMULATE_OLD_FOLDER_BINDING=1 node botui/ui/suite/tests/issue_3746_mail_folder_delegation_offline.js
 */

var h = require("./shared_ui_harness");
var fs = require("fs");
var path = require("path");

var test = h.test;
var assert = h.assert;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "../../../..");

/* The folder chip label comes from the locale catalog; use the real pt-BR
 * entry so "Pasta: sent" is evidence, not a hardcoded string. */
function readCatalog(rel) {
  var map = {};
  fs.readFileSync(path.join(ROOT, rel), "utf8").split(/\r?\n/).forEach(function (line) {
    var match = line.match(/^\s*([A-Za-z0-9_-]+)\s*=\s*(.*)$/);
    if (match) map[match[1]] = match[2].trim();
  });
  return map;
}

var PT_BR = readCatalog("botlib/locales/pt-BR/email.ftl");

function localeT(key, fallback) {
  if (Object.prototype.hasOwnProperty.call(PT_BR, key)) return PT_BR[key];
  return fallback == null ? key : String(fallback);
}

function camel(key) {
  return String(key).replace(/-([a-z])/g, function (_, letter) { return letter.toUpperCase(); });
}

function LocalElement(tag, doc) {
  this.tagName = String(tag || "div").toUpperCase();
  this.ownerDocument = doc;
  this.id = "";
  this.className = "";
  this.dataset = {};
  this.attributes = {};
  this.children = [];
  this.parentNode = null;
  this._text = "";
  this._listeners = {};
  this.hidden = false;
  this.style = {};
  this.value = "";
  this.checked = false;
  this.type = "";
  var owner = this;
  this.classList = {
    add: function (name) {
      if (!this.contains(name)) owner.className = (owner.className ? owner.className + " " : "") + name;
    },
    remove: function (name) {
      owner.className = (" " + owner.className + " ").replace(" " + name + " ", " ").trim();
    },
    contains: function (name) {
      return (" " + owner.className + " ").indexOf(" " + name + " ") >= 0;
    },
    toggle: function (name, force) {
      if (force === false) this.remove(name); else this.add(name);
    },
  };
}

Object.defineProperty(LocalElement.prototype, "textContent", {
  get: function () {
    if (this._text !== "") return this._text;
    return this.children.map(function (child) { return child.textContent; }).join("");
  },
  set: function (value) {
    this._text = String(value);
    this.children = [];
  },
});
Object.defineProperty(LocalElement.prototype, "firstChild", {
  get: function () { return this.children.length ? this.children[0] : null; },
});
LocalElement.prototype.setAttribute = function (key, value) {
  this.attributes[key] = String(value);
  if (key === "id") this.id = String(value);
  if (key === "class") this.className = String(value);
  if (key.indexOf("data-") === 0) this.dataset[camel(key.slice(5))] = String(value);
};
LocalElement.prototype.getAttribute = function (key) {
  if (key.indexOf("data-") === 0 && Object.prototype.hasOwnProperty.call(this.dataset, camel(key.slice(5)))) {
    return String(this.dataset[camel(key.slice(5))]);
  }
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
LocalElement.prototype.removeAttribute = function (key) {
  delete this.attributes[key];
  if (key.indexOf("data-") === 0) delete this.dataset[camel(key.slice(5))];
};
LocalElement.prototype.appendChild = function (child) {
  child.parentNode = this;
  this.children.push(child);
  if (child.id && this.ownerDocument) this.ownerDocument._ids[child.id] = child;
  return child;
};
LocalElement.prototype.removeChild = function (child) {
  var index = this.children.indexOf(child);
  if (index >= 0) this.children.splice(index, 1);
  child.parentNode = null;
  return child;
};
LocalElement.prototype.addEventListener = function (type, handler) {
  this._listeners[type] = this._listeners[type] || [];
  this._listeners[type].push(handler);
};
LocalElement.prototype.removeEventListener = function (type, handler) {
  var list = this._listeners[type] || [];
  var index = list.indexOf(handler);
  if (index >= 0) list.splice(index, 1);
};
LocalElement.prototype.closest = function (selector) {
  var node = this;
  while (node) {
    if (node.matches && node.matches(selector)) return node;
    node = node.parentNode;
  }
  return null;
};
LocalElement.prototype.matches = function (selector) {
  return matchesSelector(this, selector);
};

function matchCompound(element, compound) {
  var rest = String(compound);
  var tag = rest.match(/^([a-zA-Z][\w-]*)/);
  if (tag) {
    if (element.tagName !== tag[1].toUpperCase()) return false;
    rest = rest.slice(tag[0].length);
  }
  var token = /([#.])([\w-]+)|\[([\w-]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\]]*)))?\]/g;
  var match;
  while ((match = token.exec(rest))) {
    if (match[1] === "#") {
      if (element.id !== match[2]) return false;
    } else if (match[1] === ".") {
      if (!element.classList.contains(match[2])) return false;
    } else {
      var name = match[3];
      var expected = match[4] !== undefined ? match[4] : (match[5] !== undefined ? match[5] : match[6]);
      var actual = element.getAttribute(name);
      if (actual == null) return false;
      if (expected !== undefined && actual !== expected) return false;
    }
  }
  return true;
}

function matchesSelector(element, selector) {
  var parts = String(selector).trim().split(/\s+/);
  if (!matchCompound(element, parts[parts.length - 1])) return false;
  var ancestor = element.parentNode;
  for (var i = parts.length - 2; i >= 0; i -= 1) {
    while (ancestor && !matchCompound(ancestor, parts[i])) ancestor = ancestor.parentNode;
    if (!ancestor) return false;
    ancestor = ancestor.parentNode;
  }
  return true;
}

function walk(node, out) {
  (node.children || []).forEach(function (child) {
    out.push(child);
    walk(child, out);
  });
}

function makeLocalDocument() {
  var doc = {
    _ids: {},
    _listeners: {},
    activeElement: null,
  };
  doc.createElement = function (tag) { return new LocalElement(tag, doc); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.addEventListener = function (type, handler) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(handler);
  };
  doc.removeEventListener = function (type, handler) {
    var list = doc._listeners[type] || [];
    var index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.dispatchEvent = function (event) {
    (doc._listeners[event.type] || []).slice().forEach(function (handler) {
      handler(event);
    });
    return true;
  };
  doc.querySelectorAll = function (selector) {
    var all = [];
    walk(doc.body, all);
    return all.filter(function (element) { return matchesSelector(element, selector); });
  };
  doc.querySelector = function (selector) {
    return doc.querySelectorAll(selector)[0] || null;
  };
  doc.body = doc.createElement("body");
  doc.documentElement = doc.createElement("html");
  return doc;
}

function element(doc, id, tag) {
  var node = doc.createElement(tag || "div");
  if (id) {
    node.id = id;
    doc._ids[id] = node;
  }
  return node;
}

function boot() {
  var doc = makeLocalDocument();
  var sandbox = makeSandbox(doc);
  var calls = [];
  var memory = {};
  var context = sandbox.context;

  context.URLSearchParams = URLSearchParams;
  context.sessionStorage = {
    getItem: function (key) {
      return Object.prototype.hasOwnProperty.call(memory, key) ? memory[key] : null;
    },
    setItem: function (key, value) { memory[key] = String(value); },
    removeItem: function (key) { delete memory[key]; },
  };
  context.gbT = localeT;
  // 01_compose.js declares this global before 04_search_accounts.js runs.
  context.currentFolder = "inbox";

  var rail = element(doc, "mail-folders");
  var title = element(doc, "folder-title", "h2");
  var chips = element(doc, "mail-search-chips");
  var search = element(doc, "email-search", "input");
  chips.hidden = true;
  doc.body.appendChild(rail);
  doc.body.appendChild(title);
  doc.body.appendChild(chips);
  doc.body.appendChild(search);

  context.htmx = {
    ajax: function (method, url, options) {
      calls.push({ method: method, url: String(url), options: options || {} });
    },
  };

  load("mail/modules/04_search_accounts.js", sandbox);

  // The rail is empty at boot, exactly like the live htmx swap before folders
  // arrive. The old binding captured zero nodes; the shipped one listens on
  // the document and survives the late render.
  var legacy = process.env.GB_SIMULATE_OLD_FOLDER_BINDING === "1";
  if (legacy) {
    var captured = doc.querySelectorAll(".nav-item[data-folder]");
    assert(captured.length === 0, "the old binding runs before any folder exists");
    captured.forEach(function (item) {
      item.addEventListener("click", function () { item.classList.add("active"); });
    });
  } else {
    context.initFolderHandlers();
  }

  return {
    doc: doc,
    context: context,
    api: context.GBMailSearch,
    calls: calls,
    rail: rail,
    title: title,
    chips: chips,
    search: search,
    legacy: legacy,
  };
}

function addFolder(ui, folder, label) {
  var item = ui.doc.createElement("div");
  item.className = "nav-item";
  item.setAttribute("data-folder", folder);
  var text = ui.doc.createElement("span");
  text.className = "nav-label";
  text.textContent = label;
  item.appendChild(text);
  ui.rail.appendChild(item);
  return item;
}

function clickThroughDocument(ui, target) {
  ui.doc.dispatchEvent({
    type: "click",
    target: target,
    preventDefault: function () {},
    stopPropagation: function () {},
  });
}

function queryOf(url) {
  return new URLSearchParams(String(url).split("?")[1] || "");
}

function chipText(host) {
  return host.children.map(function (child) { return child.textContent; }).join(" | ");
}

test("a folder rendered after boot selects itself through document delegation", function () {
  var ui = boot();
  assert(ui.rail.children.length === 0, "the module boots against an empty folder rail");

  var inbox = addFolder(ui, "inbox", "Inbox");
  inbox.classList.add("active");
  var sent = addFolder(ui, "sent", "Sent");
  var target = sent.children[0];

  clickThroughDocument(ui, target);

  assert(ui.context.currentFolder === "sent",
    "the click updates currentFolder, not the boot-time inbox: " + ui.context.currentFolder);
  assert(sent.classList.contains("active"), "the clicked late folder becomes active");
  assert(!inbox.classList.contains("active"), "the previous active folder loses the class");
  var active = ui.doc.querySelectorAll(".nav-item").filter(function (item) {
    return item.classList.contains("active");
  });
  assert(active.length === 1 && active[0] === sent, "exactly the clicked folder is active");
  assert(ui.title.textContent === "Sent",
    "the folder title shows the clicked label: " + ui.title.textContent);
  assert(ui.chips.hidden === false, "the folder chip is visible");
  assert(chipText(ui.chips).indexOf("Pasta: sent") >= 0,
    "the chip renders the clicked folder: " + chipText(ui.chips));

  ui.api.search("");
  assert(ui.calls.length === 1, "the next search sends one request");
  var params = queryOf(ui.calls[0].url);
  assert(params.get("folder") === "sent",
    "the next search carries the selected folder: " + ui.calls[0].url);
});

h.finish();
