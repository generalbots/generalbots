"use strict";
/* #3709 — shared offline harness for the virtual-editor remount/edge regressions. */
var h = require("../webtest-docs-large/00_harness");
var dom = require("../webtest-docs-large/01_dom");
var assert = h.assert;

var MODULES = [
  "docs/modules/94_virtual_model.js",
  "docs/modules/94c_virtual_projection.js",
  "docs/modules/94b_virtual_search.js",
  "docs/modules/95_virtual_dom.js",
  "docs/modules/95b_virtual_selection.js",
  "docs/modules/95_virtual_editor.js",
  "docs/modules/96a_virtual_clipboard.js",
  "docs/modules/96_virtual_integration.js"
];

function fixture() {
  var doc = dom.makeDocument();
  var sandbox = {
    window: {
      gbT: function (key, fallback) { return fallback; },
      localStorage: { getItem: function () { return null; }, setItem: function () {} }
    },
    document: doc,
    console: console,
    setTimeout: function () { return 0; },
    clearTimeout: function () {}
  };
  var context = h.loadModules(MODULES, sandbox);
  return { V: context.window.DocsLarge.Virtual, doc: doc, sandbox: sandbox };
}

function syntheticDoc(pages) {
  var parts = [];
  for (var page = 0; page < pages; page += 1) {
    parts.push("<h1>Page " + (page + 1) + " heading</h1>");
    for (var line = 0; line < 9; line += 1) {
      parts.push("<p>page " + (page + 1) + " paragraph " + (line + 1) + "</p>");
    }
    if (page < pages - 1) parts.push('<div class="docs-page-break"></div>');
  }
  return parts.join("");
}

function hostFor(doc) {
  var host = doc.createElement("div");
  host.clientHeight = 800;
  host.scrollTop = 0;
  host.scrollTo = function (opts) { this.scrollTop = opts && opts.top ? opts.top : 0; };
  host.appendChild(doc.createElement("article"));
  return host;
}

function nodeFactory(doc) {
  return function (owner, html) {
    var node = owner.createElement("p");
    node.setAttribute("data-test-block", "1");
    Object.defineProperty(node, "outerHTML", {
      configurable: true,
      get: function () { return "<p>" + (this.textContent || "") + "</p>"; }
    });
    var text = String(html || "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
    node.appendChild(owner.createTextNode(text));
    return node;
  };
}

function flattenText(root) {
  var out = [];
  function walk(node) {
    if (node.tagName === "#TEXT") { out.push(node); return; }
    (node.children || []).forEach(walk);
  }
  walk(root);
  return out;
}

function enableSelection(fx) {
  var doc = fx.doc;
  var win = fx.sandbox.window;
  function childList(node) { return node.childNodes || node.children || []; }
  function isText(node) { return !!node && (node.nodeType === 3 || node.tagName === "#TEXT"); }
  function textBefore(node, offset) {
    var kids = childList(node);
    var out = "";
    for (var i = 0; i < kids.length && i < offset; i += 1) out += kids[i].textContent || "";
    return out;
  }
  function positionText(root, node, offset) {
    if (root === node) return isText(node) ? (node.textContent || "").slice(0, offset) : textBefore(node, offset);
    var kids = childList(root);
    var before = "";
    for (var i = 0; i < kids.length; i += 1) {
      var kid = kids[i];
      if (kid === node) return before + (isText(node) ? (node.textContent || "").slice(0, offset) : textBefore(node, offset));
      if (kid.contains && kid.contains(node)) return before + positionText(kid, node, offset);
      before += kid.textContent || "";
    }
    return before;
  }
  function makeRange() {
    var range = { _start: null, _end: null };
    function set(edge, container, offset) {
      range[edge] = { node: container, offset: Math.max(0, Number(offset) || 0) };
    }
    range.selectNodeContents = function (node) {
      set("_start", node, 0);
      set("_end", node, childList(node).length);
    };
    range.setStart = function (node, offset) { set("_start", node, offset); };
    range.setEnd = function (node, offset) { set("_end", node, offset); };
    range.collapse = function (toEnd) { if (toEnd) range._start = range._end; else range._end = range._start; };
    range.toString = function () {
      if (!range._start || !range._end) return "";
      var start = range._start;
      var end = range._end;
      var base = start.node.contains && start.node.contains(end.node) ? start.node : null;
      if (!base) return positionText(start.node, end.node, end.offset);
      var full = positionText(base, end.node, end.offset);
      var dropped = isText(base) ? "" : textBefore(base, start.offset);
      return full.slice(dropped.length);
    };
    Object.defineProperty(range, "startContainer", {
      get: function () { return range._start ? range._start.node : null; }
    });
    Object.defineProperty(range, "startOffset", {
      get: function () { return range._start ? range._start.offset : 0; }
    });
    Object.defineProperty(range, "endContainer", {
      get: function () { return range._end ? range._end.node : null; }
    });
    Object.defineProperty(range, "endOffset", {
      get: function () { return range._end ? range._end.offset : 0; }
    });
    return range;
  }
  var selection = {
    _range: null,
    get rangeCount() { return this._range ? 1 : 0; },
    getRangeAt: function () { return this._range; },
    removeAllRanges: function () { this._range = null; },
    addRange: function (range) { this._range = range; },
    extend: function () {}
  };
  doc.createRange = makeRange;
  doc.defaultView = win;
  doc.createTreeWalker = function (root) {
    var nodes = flattenText(root);
    var index = -1;
    return {
      nextNode: function () { index += 1; return nodes[index] || null; },
      get currentNode() { return nodes[index]; }
    };
  };
  win.getSelection = function () { return selection; };
  return selection;
}

function openVirtual(fx, html) {
  var host = hostFor(fx.doc);
  var article = host.children[0];
  article.setAttribute("contenteditable", "true");
  article.dataset.pageH = "1123";
  article.offsetTop = 0;
  article.textContent = "";
  var ctrl = fx.V.Editor.attach(article, {
    html: html,
    host: host,
    force: true,
    createBlockNode: nodeFactory(fx.doc),
    now: (function () { var n = 0; return function () { n += 1; return n; }; })()
  });
  return { host: host, article: article, ctrl: ctrl };
}

function mounted(article) {
  return (article.children || []).filter(function (child) {
    return child.getAttribute && child.getAttribute("data-vblock") != null;
  });
}

function caretIn(fx, article, index, local) {
  var block = article.querySelector('[data-vblock="' + index + '"]');
  assert(block, "block " + index + " is mounted");
  var walker = flattenText(block);
  var seen = 0;
  var node = null;
  for (var i = 0; i < walker.length; i += 1) {
    var value = walker[i].textContent || "";
    if (seen + value.length >= local) { node = walker[i]; break; }
    seen += value.length;
  }
  assert(node, "block " + index + " has a text node at " + local);
  var range = fx.doc.createRange();
  range.setStart(node, local - seen);
  range.setEnd(node, local - seen);
  fx.sandbox.window.getSelection().addRange(range);
}

function caretPoint(fx, ctrl) {
  var saved = ctrl.captureSelection();
  if (!saved) return null;
  var found = fx.V.Model.offsetToBlock(ctrl.model, saved.startGlobal);
  return { block: saved.startBlock, local: saved.startLocal, global: saved.startGlobal, fallback: found };
}

function pageTop(page) { return page * 1123; }

function typeAtCaret(fx, article, target, text, makeNode) {
  var event = { inputType: "insertText", data: text, target: target };
  article.dispatch("beforeinput", event);
  makeNode();
  article.dispatch("input", { inputType: "insertText", target: target });
}

module.exports = {
  fixture: fixture,
  syntheticDoc: syntheticDoc,
  hostFor: hostFor,
  nodeFactory: nodeFactory,
  flattenText: flattenText,
  enableSelection: enableSelection,
  openVirtual: openVirtual,
  mounted: mounted,
  caretIn: caretIn,
  caretPoint: caretPoint,
  pageTop: pageTop,
  typeAtCaret: typeAtCaret,
};
