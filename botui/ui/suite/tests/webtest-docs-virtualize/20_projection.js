"use strict";
/* #3709 — whole-model projections: copy across unmounted pages, print/page
 * segmentation and word count. The DOM only ever holds the bounded window. */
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
    Object.defineProperty(node, "outerHTML", {
      configurable: true,
      get: function () { return "<p>" + (this.textContent || "") + "</p>"; }
    });
    var text = String(html || "").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
    node.appendChild(owner.createTextNode(text));
    return node;
  };
}

function openVirtual(fx, html) {
  var host = hostFor(fx.doc);
  var article = host.children[0];
  article.setAttribute("contenteditable", "true");
  article.dataset.pageH = "1123";
  article.offsetTop = 0;
  article.textContent = "";
  var ctrl = fx.V.Editor.attach(article, {
    html: html, host: host, force: true,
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

function clipboardEvent() {
  var event = {
    data: {},
    defaultPrevented: false,
    stopPropagation: function () {},
    preventDefault: function () { this.defaultPrevented = true; }
  };
  event.clipboardData = {
    setData: function (type, value) { event.data[type] = value; }
  };
  return event;
}

test("RUNTIME #3709: copy-all uses the model, not the mounted window", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var all = fx.V.copyAll(opened.article);
  assert(all && all.full === true, "copy-all is a full-model payload");
  assert(all.text.indexOf("Page 1 heading") >= 0, "copy starts on page 1");
  assert(all.text.indexOf("page 400 paragraph 9") >= 0, "copy includes the unmounted tail");
  equal(all.html, opened.article.innerHTML, "HTML copy is byte-identical to save/export");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "copy does not materialize the whole body");
});

test("RUNTIME #3709: partial copy spans blocks across unmounted pages", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var model = opened.ctrl.model;
  var from = fx.V.Model.globalOffset(model, 1, 0);
  var to = fx.V.Model.globalOffset(model, 4391, 0);
  var range = fx.V.copyRange(opened.article, from, to);
  assert(!range.full, "an explicit range is not the whole document");
  assert(range.text.indexOf("page 1 paragraph 1") >= 0, "range keeps its first mounted block");
  assert(range.text.indexOf("page 400 paragraph 1") >= 0, "range reaches the unmounted tail");
  assert(range.text.indexOf("page 400 paragraph 9") < 0, "range stops where the selection ends");
  assert(range.blocks > 100, "every block in between contributes");
});

test("RUNTIME #3709: Ctrl+A then copy puts every page on the clipboard", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var key = { ctrlKey: true, key: "a", preventDefault: function () {}, stopPropagation: function () {} };
  opened.article.dispatch("keydown", key);
  assert(opened.ctrl.selectAllRange === true, "select-all is tracked as a model range");
  var event = clipboardEvent();
  opened.article.dispatch("copy", event);
  assert(event.defaultPrevented, "the virtual copy handler owns the event");
  assert(event.data["text/plain"].indexOf("page 400 paragraph 9") >= 0,
    "plain text copy includes the unmounted tail");
  assert(event.data["text/html"].indexOf("Page 400 heading") >= 0,
    "HTML copy includes the last unmounted page");
  equal(event.data["text/html"], opened.article.innerHTML, "copied HTML matches the saved body");
});

test("RUNTIME #3709: a partial mounted selection keeps the native clipboard", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var event = clipboardEvent();
  opened.article.dispatch("copy", event);
  assert(!event.defaultPrevented, "copy without select-all is left to the browser");
  equal(Object.keys(event.data).length, 0, "the model does not overwrite a partial selection");
});

test("RUNTIME #3709: word count comes from every model block", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var stats = fx.V.stats(opened.article);
  equal(stats.pages, 400, "statistics carry the model page count");
  equal(stats.blocks, 4399, "statistics cover every block");
  equal(stats.words, 400 * (3 + 9 * 10), "words include all 400 unmounted pages");
  assert(stats.words > mounted(opened.article).length * 10,
    "the count is far above the mounted window");
  equal(fx.V.wordCount(opened.article), stats.words, "wordCount is the model count");
});

test("RUNTIME #3709: word count refreshes after a model edit", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var before = fx.V.wordCount(opened.article);
  opened.ctrl.applyBlockHtml(0, "<h1>Page 1 heading extra words</h1>");
  equal(fx.V.wordCount(opened.article), before + 2, "two added words reach the stats panel");
  equal(fx.V.stats(opened.article).words, before + 2, "cached stats are invalidated by reindex");
});

test("RUNTIME #3709: page segments and print HTML come from the model", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var pages = fx.V.pages(opened.article);
  equal(pages.length, 400, "one segment per model page");
  assert(pages[0].html.indexOf("Page 1 heading") >= 0, "first segment starts on page 1");
  assert(pages[399].html.indexOf("page 400 paragraph 9") >= 0, "last segment has the tail");
  assert(pages[0].html.indexOf('data-print-page') < 0, "segments are raw blocks, not print wrappers");
  var html = fx.V.printHtml(opened.article);
  equal((html.match(/data-print-page=/g) || []).length, 400, "print HTML has 400 page wrappers");
  assert(html.indexOf("Page 400 heading") >= 0, "print HTML includes the unmounted tail");
  assert((html.match(/break-after:page/g) || []).length === 399,
    "page breaks exist between pages but not after the last");
});

test("RUNTIME #3709: beforeprint mounts the full body, afterprint restores the window", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  var ctrl = opened.ctrl;
  var beforeWindow = ctrl.window;
  var prepared = fx.V.preparePrint(opened.article);
  equal(prepared.pages, 400, "print preparation reports the model page count");
  equal(prepared.blocks, 4399, "print preparation reports every block");
  var wrappers = (opened.article.children || []).filter(function (child) {
    return child.classList && child.classList.contains("docs-print-page");
  });
  equal(wrappers.length, 400, "print DOM carries one wrapper per model page");
  equal(opened.article.querySelectorAll("[data-vblock]").length, 4000,
    "print DOM carries every content block (page-break blocks become page wrappers)");
  assert(wrappers[399].textContent.indexOf("page 400 paragraph 9") >= 0,
    "the last print page carries the unmounted tail");
  assert(fx.V.finishPrint(opened.article), "print teardown succeeds");
  assert(mounted(opened.article).length <= fx.V.Model.MAX_MOUNTED_BLOCKS,
    "teardown returns to the bounded window");
  equal(ctrl.window.start, beforeWindow.start, "the reader keeps the same window");
  equal(ctrl.model.blocks.length, 4399, "the model was never replaced by the print mount");
});

test("RUNTIME #3709: page-number fields flow every model block", function () {
  var fx = fixture();
  var opened = openVirtual(fx, syntheticDoc(400));
  fx.sandbox.window.DocsStructure = {
    getArticle: function () { return opened.article; },
    tr: function (key, fallback) { return fallback; },
    statusKey: function () {},
    save: function () {}
  };
  h.loadModules(["docs/modules/44b_page_numbers.js"], fx.sandbox);
  var lines = fx.sandbox.window.DocsStructure.measureArticle(opened.article);
  equal(lines.length, 4399, "the page-number engine sees the whole model");
  equal(lines[0].id, "vb-0", "line ids match the mounted block data-vid");
  equal(lines[0].kind, "heading1", "heading kind comes from the model block");
  equal(lines[10].kind, "page-break", "explicit page break becomes a forced break");
  equal(lines[4398].id, "vb-4398", "the last unmounted page contributes lines");
});

test("STATIC #3709: the page counter and stats panel use the virtual model", function () {
  var editor = h.readFile("docs/modules/03_editor.js");
  assert(editor.indexOf("article.__docsVirtualCtrl") >= 0,
    "updatePageCount reads the virtual controller");
  assert(editor.indexOf("Virtual.updateStats") >= 0,
    "the measurement tick refreshes the model word count");
  var boot = h.readFile("docs/modules/00_boot.js");
  assert(boot.indexOf("virtual.stats") >= 0, "the load path counts words from the model");
  note("GAP #3709 remaining: the revisioned model feed, comment anchors, outline rebuild from the model and measured font/image heights are covered by tests/issue_3709_docs_virtual.js; a live browser pass is still required. copy-all/range, print materialization and word count read the canonical model.");
});
