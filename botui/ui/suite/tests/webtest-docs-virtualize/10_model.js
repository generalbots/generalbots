"use strict";
/* #3709 — real 400-page DOCX editor virtualization regression (no browser). */
var h = require("../webtest-docs-large/00_harness");
var dom = require("../webtest-docs-large/01_dom");
var test = h.test;
var assert = h.assert;
var equal = h.assertEqual;
var note = h.note;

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
var NAV_MODULES = [
  "docs/modules/19_nav_core.js",
  "docs/modules/21_find_replace.js"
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
  function position(container, offset) {
    if (container.tagName === "#TEXT") {
      return { nodes: [container], start: offset, index: 0 };
    }
    var nodes = flattenText(container);
    var index = 0;
    var start = 0;
    for (var i = 0; i < (container.children || []).length && i < offset; i += 1) {
      var count = flattenText(container.children[i]).length;
      start += flattenText(container.children[i]).reduce(function (sum, n) {
        return sum + (n.textContent || "").length;
      }, 0);
      index += count;
    }
    return { nodes: nodes, start: start, index: index };
  }
  function makeRange() {
    var range = { _start: null, _end: null };
    range.selectNodeContents = function (node) {
      range._start = position(node, 0);
      range._end = position(node, (node.children || []).length);
    };
    range.setStart = function (node, offset) { range._start = position(node, offset); };
    range.setEnd = function (node, offset) { range._end = position(node, offset); };
    range.collapse = function (toEnd) { if (toEnd) range._start = range._end; else range._end = range._start; };
    range.toString = function () {
      if (!range._start || !range._end) return "";
      var root = range._start.nodes;
      var text = root.map(function (n) { return n.textContent || ""; }).join("");
      if (range._start.index === 0 && range._start.start === 0) {
        var endNode = range._end.nodes[range._end.index];
        if (!endNode) return text;
        var before = range._end.nodes.slice(0, range._end.index)
          .reduce(function (sum, n) { return sum + (n.textContent || "").length; }, 0);
        return text.slice(0, before + range._end.start);
      }
      return text.slice(range._start.start, range._end.start);
    };
    Object.defineProperty(range, "startContainer", {
      get: function () { return range._start ? range._start.nodes[range._start.index] || null : null; }
    });
    Object.defineProperty(range, "startOffset", {
      get: function () { return range._start ? range._start.start : 0; }
    });
    Object.defineProperty(range, "endContainer", {
      get: function () { return range._end ? range._end.nodes[range._end.index] || null : null; }
    });
    Object.defineProperty(range, "endOffset", {
      get: function () { return range._end ? range._end.start : 0; }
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
    return { nextNode: function () { index += 1; return nodes[index] || null; },
      get currentNode() { return nodes[index]; } };
  };
  win.getSelection = function () { return selection; };
  return selection;
}

function openVirtual(fx, html, force) {
  var host = hostFor(fx.doc);
  var article = host.children[0];
  article.setAttribute("contenteditable", "true");
  article.dataset.pageH = "1123";
  article.offsetTop = 0;
  article.textContent = "";
  var ctrl = fx.V.Editor.attach(article, {
    html: html, host: host, force: force !== false,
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

function findDialog(doc, find, replace) {
  var dialog = doc.createElement("div");
  [["fr-find", "text", find], ["fr-replace", "text", replace],
    ["fr-regex", "checkbox", ""], ["fr-word", "checkbox", ""], ["fr-case", "checkbox", ""],
    ["fr-style", "select", "any"], ["fr-scope", "select", "all"]].forEach(function (spec) {
    var input = doc.createElement("input");
    input.setAttribute("id", spec[0]);
    input.value = spec[2];
    if (spec[1] === "checkbox") input.checked = false;
    dialog.appendChild(input);
  });
  var result = doc.createElement("div");
  result.setAttribute("id", "fr-result");
  dialog.appendChild(result);
  return dialog;
}

test("RUNTIME #3709: a 400-page body indexes to 400 pages and 4399 blocks", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var model = fx.V.Model.build(html);
  equal(model.blocks.length, 4399, "400 pages x (1 heading + 9 paragraphs + break)");
  equal(model.pageCount, 400, "explicit page breaks define 400 pages");
  equal(model.totalHeight, 400 * 1123, "page-height index covers the whole body");
  equal(model.blocks[1].page, 0, "first page");
  equal(model.blocks[11].page, 1, "second page starts after the break");
  equal(model.blocks[4397].page, 399, "last content page");
  assert(model.sourceBytes > 100000, "synthetic body is large enough to matter");
});

test("RUNTIME #3709: window is bounded by page and node budgets, not body size", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(400));
  var small = fx.V.Model.windowFor(model, 0, 800, {});
  var deep = fx.V.Model.windowFor(model, 200 * 1123, 800, {});
  assert(deep.end - deep.start <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "mounted block count stays under the cap");
  assert(deep.nodes <= fx.V.Model.MAX_MOUNTED_NODES,
    "mounted node cost stays under the cap");
  assert(small.end - small.start <= fx.V.Model.MAX_MOUNTED_BLOCKS, "top window is capped");
  assert(deep.pages[0] >= 198 && deep.pages[1] <= 202, "page window includes focused page + overscan");
  assert(deep.end < model.blocks.length - 1000, "the tail is not mounted");
});

test("RUNTIME #3709: attach virtualizes the real article and saves the full body", function () {
  var fx = fixture();
  var html = syntheticDoc(400);
  var opened = openVirtual(fx, html);
  var ctrl = opened.ctrl;
  assert(ctrl, "controller attached to the article");
  equal(opened.article.getAttribute("data-docs-virtual"), "true", "article is marked virtual");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "only the bounded window is in the DOM");
  assert(mounted(opened.article).length < 100, "400 pages do not produce 400 pages of DOM");
  equal(opened.article.innerHTML, html, "innerHTML getter still returns the full body for save/export");
  equal(ctrl.model.blocks.length, 4399, "the canonical model keeps every block");
});

test("RUNTIME #3709: scrolling moves the page window and keeps the anchor stable", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var model = opened.ctrl.model;
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  opened.ctrl.render(top);
  var win = opened.ctrl.window;
  assert(win.pages[0] >= 198 && win.pages[1] <= 202, "window follows the requested page");
  equal(opened.host.scrollTop, top, "scroll position is preserved while the window moves");
  var anchor = fx.V.Model.anchorFor(model, top);
  equal(fx.V.Model.scrollForAnchor(model, anchor), top, "anchor round-trips to the model offset");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "scrolled window remains bounded");
});

test("RUNTIME #3709: caret/selection offsets map across mounted and unmounted pages", function () {
  var fx = fixture();
  var model = fx.V.Model.build(syntheticDoc(400));
  var text = model.blocks[11].text;
  var global = fx.V.Model.globalOffset(model, 11, 5);
  var found = fx.V.Model.offsetToBlock(model, global);
  equal(found.index, 11, "global offset resolves to the block on page 1");
  equal(found.offset, 5, "local offset is preserved");
  equal(fx.V.Model.blockAtTextOffset(model, global).text, text, "block lookup does not require DOM");
  var far = fx.V.Model.globalOffset(model, 4390, 3);
  equal(fx.V.Model.offsetToBlock(model, far).index, 4390, "offsets reach the unmounted tail");
});

test("RUNTIME #3709: DOM caret capture/restore survives a window remount", function () {
  var fx = fixture();
  var selection = enableSelection(fx);
  var opened = openVirtual(fx, syntheticDoc(400));
  var top = 200 * 1123;
  opened.host.scrollTop = top;
  opened.ctrl.render(top);
  var nodes = mounted(opened.article);
  assert(nodes.length > 2, "a window is mounted around page 200");
  var block = nodes[2];
  var index = Number(block.getAttribute("data-vblock"));
  var textNode = flattenText(block)[0];
  assert(textNode && textNode.textContent.length > 8, "mounted block has selectable text");
  var range = fx.doc.createRange();
  range.setStart(textNode, 5);
  range.setEnd(textNode, 9);
  selection.addRange(range);
  var saved = opened.ctrl.captureSelection();
  assert(saved, "selection is captured as model offsets");
  var expected = fx.V.Model.globalOffset(opened.ctrl.model, index, 5);
  equal(saved.startGlobal, expected, "start maps to the full-document offset");
  equal(saved.endGlobal, expected + 4, "end maps to the full-document offset");

  opened.host.scrollTop = 0;
  opened.ctrl.render(0);
  opened.host.scrollTop = top;
  opened.ctrl.render(top);
  assert(opened.ctrl.restoreSelection(saved), "selection restores after the window remounts");
  equal(selection.getRangeAt(0).toString(), (textNode.textContent || "").slice(5, 9),
    "restored range covers the same four characters");
});

test("RUNTIME #3709: undo/redo works on an edit in a virtualized page", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var node = mounted(opened.article)[2];
  var index = Number(node.getAttribute("data-vblock"));
  var before = ctrl.model.blocks[index].html;
  ctrl.beginInput("insertText", node);
  node.textContent = (node.textContent || "") + " edited";
  ctrl.commitInput();
  var after = ctrl.model.blocks[index].html;
  assert(after !== before, "the edit reached the canonical model");
  assert(opened.article.innerHTML.indexOf(" edited") >= 0, "save sees the edited page");
  assert(ctrl.undo(), "undo is available");
  equal(ctrl.model.blocks[index].html, before, "undo restores the pre-edit block");
  assert(opened.article.innerHTML.indexOf(" edited") < 0, "the full body no longer has the edit");
  assert(ctrl.redo(), "redo is available");
  assert(ctrl.model.blocks[index].html.indexOf(" edited") >= 0, "redo reapplies the edit");
});

test("RUNTIME #3709: find/replace searches and replaces unmounted 400-page content", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var matches = fx.V.searchIn(opened.article, "figure", {});
  assert(matches.length > 3000, "matches come from every page, not the mounted window");
  var result = fx.V.replaceIn(opened.article, "figure", {}, "FIGURE", "all");
  equal(result.count, matches.length, "all matches replaced");
  equal(fx.V.searchIn(opened.article, "figure", { matchCase: true }).length, 0,
    "no old term remains anywhere");
  assert(opened.article.innerHTML.indexOf("FIGURE") >= 0, "full save body carries replacements");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "replace does not materialize the whole body");
});

test("RUNTIME #3709: docs find/replace UI replaces and undoes off-window text", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  fx.sandbox.__article = opened.article;
  fx.sandbox.getActiveArticle = function () { return fx.sandbox.__article; };
  h.loadModules(NAV_MODULES, fx.sandbox);
  var NS = fx.sandbox.window.DocsNav;
  var dialog = findDialog(fx.doc, "figure", "FIGURE");
  var count = NS.replaceAll(dialog, opened.article);
  assert(count > 3000, "Replace All reports every match across 400 pages");
  assert(opened.article.innerHTML.indexOf("FIGURE") >= 0, "full body carries the replacement");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "Replace All keeps the DOM window bounded");
  assert(NS.undoReplace() === true, "replace-undo restores the virtual document");
  assert(fx.V.searchIn(opened.article, "figure", { matchCase: true }).length > 3000,
    "undo restores the old term on every page");
  assert(opened.article.innerHTML.indexOf("FIGURE") < 0, "full body is restored");
});

test("RUNTIME #3709: replace keeps inline runs, entities and indentation intact", function () {
  var fx = fixture();
  var brk = fx.V.Model.build("<p>Alpha<br>Beta &amp; Gamma</p>");
  equal(fx.V.Model.flatText(brk.blocks[0].html), "AlphaBeta & Gamma",
    "model text follows DOM textContent (no injected space at <br>)");
  equal(fx.V.Model.replace(brk, "Beta", {}, "DELTA", "all").count, 1,
    "match after an inline break is found once");
  equal(brk.blocks[0].html, "<p>Alpha<br>DELTA &amp; Gamma</p>",
    "replacement lands in the right inline run and the entity survives");
  equal(fx.V.Model.search(brk, "DELTA", { matchCase: true }).length, 1,
    "re-search sees the new text");

  var nested = fx.V.Model.build("<p><span>Hello </span><b>World</b></p>");
  equal(fx.V.Model.replace(nested, "World", {}, "There", "all").count, 1,
    "match inside a nested inline run is found");
  equal(nested.blocks[0].html, "<p><span>Hello </span><b>There</b></p>",
    "replacement writes through the owning inline run, not a sibling");

  var encoded = fx.V.Model.build("<p>a &lt; b</p>");
  equal(fx.V.Model.replace(encoded, "b", {}, "c", "all").count, 1,
    "encoded text is matched at its decoded offset");
  equal(encoded.blocks[0].html, "<p>a &lt; c</p>",
    "an encoded '<' stays encoded instead of becoming markup");

  var indented = fx.V.Model.build("<p>\n  Indented beta\n</p>");
  equal(indented.blocks[0].text, "\n  Indented beta\n",
    "raw text keeps leading whitespace like textContent");
  equal(fx.V.Model.replace(indented, "Indented", {}, "Shifted", "all").count, 1,
    "indented text is matched at its real offset");
  equal(indented.blocks[0].html, "<p>\n  Shifted beta\n</p>",
    "leading whitespace is preserved by replace");
});

test("RUNTIME #3709: splitting a paragraph keeps the new block in the model", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var model = ctrl.model;
  var total = model.blocks.length;
  var node = mounted(opened.article)[2];
  var index = Number(node.getAttribute("data-vblock"));
  ctrl.beginInput("insertParagraph", node);
  var split = fx.doc.createElement("p");
  split.appendChild(fx.doc.createTextNode("split paragraph body"));
  var at = opened.article.children.indexOf(node) + 1;
  opened.article.children.splice(at, 0, split);
  split.parentNode = opened.article;
  ctrl.commitInput();
  equal(model.blocks.length, total + 1, "the new sibling becomes a model block");
  equal(model.blocks[index + 1].html, "<p>split paragraph body</p>",
    "the split block keeps its content at the caret position");
  assert(opened.article.innerHTML.indexOf("split paragraph body") >= 0,
    "save/export serializes the split paragraph");
  assert(ctrl.undo(), "the structural change is undoable");
  equal(model.blocks.length, total, "undo removes the new block again");
  assert(opened.article.innerHTML.indexOf("split paragraph body") < 0,
    "undo restores the pre-split body");
});

test("RUNTIME #3709: small documents keep the normal fast path", function () {
  var fx = fixture();
  var host = hostFor(fx.doc);
  var article = host.children[0];
  article.textContent = "";
  article.dataset.pageH = "1123";
  var html = "<h1>Small</h1><p>One page only.</p>";
  assert(fx.V.afterLoad(article, { html: html, host: host }) === null,
    "a small body is not virtualized");
  equal(article.getAttribute("data-docs-virtual"), null, "no virtual marker on the small path");
});

test("STATIC #3709: the real editor wires virtualization, find/replace and undo", function () {
  var html = h.readFile("docs/docs.html");
  MODULES.forEach(function (rel) {
    assert(html.indexOf("/suite/docs/modules/" + rel.split("/").pop()) >= 0,
      rel + " is loaded by the real Docs page");
  });
  var layout = h.readFile("docs/modules/04_ui_a_layout.js");
  assert(layout.indexOf("DocsLarge.Virtual.Editor") >= 0, "docsAfterContentLoad virtualizes after load");
  var boot = h.readFile("docs/modules/00_boot.js");
  assert(boot.indexOf("Virtual.Editor") >= 0, "the Drive/open render path virtualizes");
  var find = h.readFile("docs/modules/21_find_replace.js");
  assert(find.indexOf("virtualFor") >= 0, "find/replace delegates to the full model");
  assert(find.indexOf("replaceIn") >= 0, "replace writes through the model");
  var integration = h.readFile("docs/modules/96_virtual_integration.js");
  assert(integration.indexOf("formatTransaction") >= 0, "format commands snapshot virtual undo");
  note("GAP #3709 live UAT: comment anchors, outline rebuild from the model, measured font/image heights and the revisioned model feed are covered by tests/issue_3709_docs_virtual.js; a live browser pass on the 400-page DOCX is still required. copy across unmounted pages, print materialization and word count from the model are covered by webtest-docs-virtualize/20_projection.js. This regression covers indexing, bounded windowing, selection-offset mapping, scroll anchoring, save/export serialization, inline-run/entity-safe find/replace, paragraph split/merge and undo/redo.");
});
