"use strict";
/* #3709 — shared fixtures for the revision/anchor/outline/measure regressions.
 * Drives the shipped Docs modules over the 400-page synthetic body; no browser
 * and no server. See tests/issue_3709_docs_virtual.js. */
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
  "docs/modules/96_virtual_integration.js",
  "docs/modules/94d_virtual_revision.js",
  "docs/modules/94e_virtual_measure.js",
  "docs/modules/97_virtual_anchors.js",
  "docs/modules/97b_virtual_outline.js"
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
      parts.push("<p>page " + (page + 1) + " paragraph " + (line + 1) +
        " report quarter figure appendix summary baseline</p>");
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
    var tag = /^<(figure|img)\b/i.test(String(html || "")) ? "figure" : "p";
    var node = owner.createElement(tag);
    node.setAttribute("data-test-block", "1");
    Object.defineProperty(node, "outerHTML", {
      configurable: true,
      get: function () { return "<" + tag + ">" + (this.textContent || "") + "</" + tag + ">"; }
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
    function set(edge, node, offset) { range[edge] = { node: node, offset: Math.max(0, Number(offset) || 0) }; }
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
      var root = start.node;
      while (root && end.node && root !== end.node &&
        !(root.contains && root.contains(end.node))) {
        root = root.parentNode;
      }
      if (!root) return "";
      var whole = root.textContent || "";
      var startLen = positionText(root, start.node, start.offset).length;
      var endLen = positionText(root, end.node, end.offset).length;
      if (startLen > endLen) {
        var swap = startLen;
        startLen = endLen;
        endLen = swap;
      }
      return whole.slice(startLen, endLen);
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

function openVirtual(fx, html, options) {
  var opts = options || {};
  var host = opts.host || hostFor(fx.doc);
  var article = host.children[0];
  article.setAttribute("contenteditable", "true");
  article.dataset.pageH = "1123";
  article.offsetTop = 0;
  article.textContent = "";
  var ctrl = fx.V.Editor.attach(article, {
    html: html,
    host: host,
    force: opts.force !== false,
    createBlockNode: opts.createBlockNode || nodeFactory(fx.doc),
    now: (function () { var n = 0; return function () { n += 1; return n; }; })()
  });
  return { host: host, article: article, ctrl: ctrl };
}

function mounted(article) {
  return (article.children || []).filter(function (child) {
    return child.getAttribute && child.getAttribute("data-vblock") != null;
  });
}

module.exports = {
  h: h,
  dom: dom,
  assert: assert,
  equal: h.assertEqual,
  test: h.test,
  note: h.note,
  finish: h.finish,
  MODULES: MODULES,
  fixture: fixture,
  syntheticDoc: syntheticDoc,
  hostFor: hostFor,
  nodeFactory: nodeFactory,
  flattenText: flattenText,
  enableSelection: enableSelection,
  openVirtual: openVirtual,
  mounted: mounted
};
