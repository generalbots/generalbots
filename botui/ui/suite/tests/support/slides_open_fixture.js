#!/usr/bin/env node
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..", "..");

function readSuite(rel) {
  return fs.readFileSync(path.join(SUITE, rel), "utf8");
}

function flush() {
  return new Promise(function (resolve) { setImmediate(resolve); });
}

function makeNode(tag, attrs) {
  var node = {
    tagName: String(tag || "div").toUpperCase(),
    id: "",
    className: "",
    dataset: {},
    attrs: {},
    children: [],
    parentNode: null,
    value: "",
    textContent: "",
    isConnected: true,
    style: {},
    _listeners: {}
  };
  function classes() { return node.className ? node.className.split(/\s+/) : []; }
  node.classList = {
    add: function (name) {
      var list = classes();
      if (list.indexOf(name) < 0) list.push(name);
      node.className = list.join(" ");
    },
    remove: function (name) {
      node.className = classes().filter(function (part) { return part !== name; }).join(" ");
    },
    contains: function (name) { return classes().indexOf(name) >= 0; },
    toggle: function (name, on) {
      if (on) node.classList.add(name); else node.classList.remove(name);
    }
  };
  node.getAttribute = function (name) {
    if (name === "class") return node.className || null;
    if (name === "id") return node.id || null;
    return Object.prototype.hasOwnProperty.call(node.attrs, name) ? node.attrs[name] : null;
  };
  node.setAttribute = function (name, value) {
    node.attrs[name] = String(value);
    if (name === "id") node.id = String(value);
    if (name === "class") node.className = String(value);
  };
  node.removeAttribute = function (name) { delete node.attrs[name]; };
  node.appendChild = function (child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = node;
    node.children.push(child);
    return child;
  };
  node.removeChild = function (child) {
    var at = node.children.indexOf(child);
    if (at >= 0) node.children.splice(at, 1);
    if (child.parentNode === node) child.parentNode = null;
    return child;
  };
  node.clear = function () {
    node.children.slice().forEach(function (child) { node.removeChild(child); });
  };
  node.addEventListener = function (name, fn) {
    node._listeners[name] = node._listeners[name] || [];
    node._listeners[name].push(fn);
  };
  node.closest = function (selector) {
    var cursor = node;
    while (cursor) {
      if (matches(cursor, selector)) return cursor;
      cursor = cursor.parentNode;
    }
    return null;
  };
  node.querySelectorAll = function (selector) {
    var out = [];
    node.children.forEach(function (child) {
      if (matches(child, selector)) out.push(child);
      if (child.querySelectorAll) out = out.concat(child.querySelectorAll(selector));
    });
    return out;
  };
  node.querySelector = function (selector) { return node.querySelectorAll(selector)[0] || null; };
  Object.keys(attrs || {}).forEach(function (key) { node.setAttribute(key, attrs[key]); });
  return node;
}

function simpleMatch(node, part) {
  if (!node || !part) return false;
  if (part.charAt(0) === "#") return node.id === part.slice(1);
  if (part.charAt(0) === ".") return node.classList.contains(part.slice(1));
  if (part.charAt(0) === "[") {
    var attr = /^\[([^=\]^$*]+)(?:([\^$*]?=)["']?([^"'\]]*)["']?)?\]$/.exec(part);
    if (!attr) return false;
    var value = node.getAttribute(attr[1]);
    if (attr[2] === undefined) return value !== null && value !== undefined;
    if (value === null || value === undefined) return false;
    value = String(value);
    if (attr[2] === "^=") return value.indexOf(attr[3]) === 0;
    if (attr[2] === "$=") return value.slice(-attr[3].length) === attr[3];
    if (attr[2] === "*=") return value.indexOf(attr[3]) !== -1;
    return value === attr[3];
  }
  return node.tagName === part.toUpperCase();
}

function matches(node, selector) {
  return String(selector).split(",").some(function (raw) {
    var chain = raw.trim().split(/\s+/);
    var cursor = node;
    for (var i = chain.length - 1; i >= 0; i--) {
      if (!simpleMatch(cursor, chain[i])) return false;
      cursor = cursor.parentNode;
    }
    return true;
  });
}

function makeView(id, name, slideCount) {
  var view = makeNode("div", { "class": "sl-view", id: "slides-view" });
  view.dataset.presentationId = id;
  var header = makeNode("div", { "class": "sl-view-header" });
  var heading = makeNode("h2");
  heading.textContent = name;
  header.appendChild(heading);
  view.appendChild(header);
  var meta = makeNode("div", { "class": "sl-view-meta" });
  meta.textContent = slideCount + " slides";
  view.appendChild(meta);
  view.setAttribute("data-deck-id", id);
  return view;
}

function makeThumbs(id, slideCount) {
  var rail = makeNode("div", { "class": "sl-thumb-rail" });
  rail.setAttribute("data-deck-id", id);
  for (var i = 0; i < slideCount; i++) {
    var thumb = makeNode("div", { "class": "sl-thumb" });
    thumb.dataset.slide = String(i);
    thumb.dataset.index = String(i);
    rail.appendChild(thumb);
  }
  return rail;
}

function makeDocument() {
  var listeners = {};
  var body = makeNode("body");
  var host = makeNode("div", { id: "window-body-slides" });
  body.appendChild(host);
  var app = makeNode("div", { id: "slides-app", "class": "gb-app slides-app" });
  host.appendChild(app);
  var title = makeNode("input", { id: "presTitle" });
  title.value = "Untitled Presentation";
  app.appendChild(title);
  var status = makeNode("div", { id: "slides-tools-status" });
  app.appendChild(status);
  var sidebar = makeNode("div", { id: "sidebar-thumbs" });
  app.appendChild(sidebar);
  var content = makeNode("div", { id: "slides-content" });
  app.appendChild(content);
  var document = {
    readyState: "loading",
    body: body,
    documentElement: makeNode("html"),
    querySelector: function (selector) { return body.querySelector(selector); },
    querySelectorAll: function (selector) { return body.querySelectorAll(selector); },
    getElementById: function (id) { return body.querySelector("#" + id); },
    createElement: function (tag) { return makeNode(tag); },
    addEventListener: function (name, fn) {
      listeners[name] = listeners[name] || [];
      listeners[name].push(fn);
    },
    dispatch: function (name, event) {
      (listeners[name] || []).slice().forEach(function (fn) { fn(event); });
      return event;
    }
  };
  return {
    document: document,
    host: host,
    app: app,
    title: title,
    status: status,
    sidebar: sidebar,
    content: content
  };
}

function boot(decks, options) {
  options = options || {};
  var dom = makeDocument();
  var calls = [];
  var pending = [];
  var collab = [];
  // htmx 1.9.10 serializes a request on its source element (document.body when
  // none is given) and applies queue:last. Optionally model that queue so a
  // regression can prove the open view and the filmstrip do not share one.
  var queueDispatch = !!options.queueDispatch;
  var inFlight = new Map();
  var queued = new Map();

  function requestSource(config) {
    if (!config || !config.source) return dom.document.body;
    if (typeof config.source === "string") {
      return dom.document.querySelector(config.source) || dom.document.body;
    }
    return config.source;
  }

  function settleRequest(request) {
    if (!queueDispatch) return;
    var source = request.source;
    if (inFlight.get(source) === request) inFlight.delete(source);
    var next = queued.get(source);
    if (!next) return;
    queued.delete(source);
    next.queued = false;
    inFlight.set(source, next);
    calls.push(next);
    pending.push(next);
  }

  function deckJson(id) {
    var deck = decks[id];
    if (!deck) return null;
    var slides = [];
    for (var i = 0; i < deck.slides; i++) slides.push({ id: "s" + i });
    return { id: id, name: deck.name, slides: slides };
  }

  var sandbox = {
    console: console,
    document: dom.document,
    Date: Date,
    JSON: JSON,
    Object: Object,
    Array: Array,
    String: String,
    RegExp: RegExp,
    Math: Math,
    Number: Number,
    parseInt: parseInt,
    isNaN: isNaN,
    Promise: Promise,
    URLSearchParams: URLSearchParams,
    FormData: function FormData() { this.fields = []; },
    setTimeout: function (fn) { fn(); return 0; },
    clearTimeout: function () {},
    fetch: options.fetch || function (url) {
      var id = decodeURIComponent(String(url).split("/").pop());
      var json = deckJson(id);
      if (!json) return Promise.reject(new Error("missing deck " + id));
      return Promise.resolve({
        ok: true,
        json: function () { return Promise.resolve(json); }
      });
    },
    location: { search: "" },
    __gbAppParams__: {},
    __SLIDES_PRESENTATION_ID: "blank-deck",
    gbT: function (key, fallback) { return fallback || key; },
    SlideCanvas: { attach: function () {} },
    $$: function (selector, root) {
      return (root || dom.document).querySelectorAll(selector);
    },
    addEventListener: function () {},
    crypto: { randomUUID: function () { return "blank-deck"; } },
    gbSlidesRebindCollab: function () {
      collab.push(sandbox.__SLIDES_PRESENTATION_ID);
    },
    SlidesAnimationPersistence: { resetDeck: function () {}, hydrate: function () {} }
  };
  sandbox.FormData.prototype.append = function (name, value, filename) {
    this.fields.push({ name: name, value: value, filename: filename });
  };
  sandbox.htmx = {
    process: function () {},
    ajax: function (method, url, config) {
      var requestConfig = {
        path: url,
        headers: Object.assign({}, (config && config.headers) || {}),
        parameters: {}
      };
      dom.document.dispatch("htmx:configRequest", { detail: requestConfig });
      var target = dom.document.getElementById(
        config && config.target === "#sidebar-thumbs" ? "sidebar-thumbs" : "slides-content"
      );
      var request = {
        method: method,
        url: url,
        target: target,
        requestConfig: requestConfig,
        released: false,
        canceled: false
      };
      if (queueDispatch) {
        request.source = requestSource(config);
        if (inFlight.has(request.source)) {
          queued.set(request.source, request);
          request.queued = true;
          return;
        }
        inFlight.set(request.source, request);
      }
      calls.push(request);
      pending.push(request);
    }
  };
  sandbox.window = sandbox;
  var context = vm.createContext(sandbox);
  vm.runInContext(readSuite("slides/modules/98_open_guard.js"), context,
    { filename: "98_open_guard.js" });
  vm.runInContext(readSuite("slides/modules/99_init.js"), context,
    { filename: "99_init.js" });
  vm.runInContext(readSuite("slides/modules/04_events.js"), context,
    { filename: "04_events.js" });

  function release(kind, id, generation) {
    var request = pending.filter(function (candidate) {
      if (candidate.released || candidate.url.indexOf("fragments/" + kind) === -1) {
        return false;
      }
      if (candidate.url.indexOf("id=" + encodeURIComponent(id)) === -1) return false;
      return generation === undefined ||
        candidate.requestConfig.gbSlidesOpenGeneration === generation;
    })[0];
    assert.ok(request, "a pending " + kind + " request exists for " + id);
    request.released = true;
    var detail = {
      target: request.target,
      requestConfig: request.requestConfig,
      shouldSwap: true,
      xhr: {}
    };
    dom.document.dispatch("htmx:beforeSwap", { detail: detail, target: request.target });
    if (!detail.shouldSwap) {
      request.canceled = true;
      settleRequest(request);
      return false;
    }
    var deck = deckJson(id) || { slides: [] };
    request.target.clear();
    request.target.appendChild(kind === "presentation-view"
      ? makeView(id, deck.name, deck.slides.length)
      : makeThumbs(id, deck.slides.length));
    dom.document.dispatch("htmx:afterSwap", {
      detail: { target: request.target },
      target: request.target
    });
    settleRequest(request);
    return true;
  }

  return {
    sandbox: sandbox,
    dom: dom,
    calls: calls,
    pending: pending,
    queued: queued,
    inFlight: inFlight,
    collab: collab,
    release: release
  };
}

function showTitle(app) { return app.dom.title.value; }
function renameTarget(app) {
  var vals = app.dom.title.getAttribute("hx-vals") || "";
  return vals;
}
function shownDeck(app) {
  var view = app.dom.content.querySelector(".sl-view");
  return view && view.dataset.presentationId;
}
function railDeck(app) {
  var rail = app.dom.sidebar.querySelector("[data-deck-id]");
  return rail && rail.getAttribute("data-deck-id");
}
function thumbCount(app) {
  return app.dom.sidebar.querySelectorAll(".sl-thumb").length;
}

module.exports = {
  boot: boot,
  flush: flush,
  makeView: makeView,
  makeThumbs: makeThumbs,
  showTitle: showTitle,
  renameTarget: renameTarget,
  shownDeck: shownDeck,
  railDeck: railDeck,
  thumbCount: thumbCount
};
