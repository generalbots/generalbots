#!/usr/bin/env node
"use strict";

/*
 * #3800 — Docs "Buscar" must be a read-only operation.
 *
 * The viewer form (Localizar / Substituir por / Aplicar) used to rewrite every
 * text node and request a save on submit with only Find filled. This regression
 * drives the real shipped modules (19_nav_core.js, 21_find_replace.js,
 * docs-export-helpers.js) over a paragraph whose third "North" is split across
 * inline formatting (<b>No</b>rth), exactly like the issue fixture:
 *
 *   - Find (DocsNav and the viewer form, repeated, with and without a
 *     replacement typed) leaves the article HTML byte-for-byte intact and puts
 *     nothing on the save queue;
 *   - Next/Previous, a query with no hit and a second submit write nothing;
 *   - an explicit Replace rewrites only the current match and queues one save;
 *   - Replace all rewrites every match, and an empty replacement only happens
 *     after an explicit confirmation.
 *
 * Run: node botui/ui/suite/tests/issue_3800_docs_find_queue_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var TEST_DIR = __dirname;
var MODULE_DIR = path.resolve(TEST_DIR, "..", "docs", "modules");
var MODULE_SOURCE = {
  nav: fs.readFileSync(path.join(MODULE_DIR, "19_nav_core.js"), "utf8"),
  find: fs.readFileSync(path.join(MODULE_DIR, "21_find_replace.js"), "utf8"),
  viewer: fs.readFileSync(path.resolve(TEST_DIR, "..", "docs", "docs-export-helpers.js"), "utf8"),
};
var dom = require(path.join(TEST_DIR, "webtest-docs-nav", "01_dom.js"));

if (!dom.FakeNode.prototype.cloneNode) {
  dom.FakeNode.prototype.cloneNode = function (deep) {
    var copy = new dom.FakeNode(this.tagName, this._ownerDoc);
    copy._text = this._text;
    copy._attrs = Object.assign({}, this._attrs);
    copy._classes = this._classes.slice();
    if (deep) {
      this.children.forEach(function (child) { copy.appendChild(child.cloneNode(true)); });
    }
    return copy;
  };
}

function installTreeWalker(doc) {
  doc.createTreeWalker = function (root, whatToShow) {
    var nodes = [];
    (function collect(node) {
      node.children.forEach(function (child) {
        if (child.nodeType === 3) {
          if (whatToShow === undefined || (whatToShow & 4)) nodes.push(child);
          return;
        }
        collect(child);
      });
    })(root);
    var index = -1;
    return {
      currentNode: null,
      nextNode: function () {
        index += 1;
        this.currentNode = index < nodes.length ? nodes[index] : null;
        return this.currentNode;
      },
    };
  };
}

function boot(html) {
  var doc = dom.makeDocument();
  installTreeWalker(doc);
  var status = doc.createElement("div");
  status.setAttribute("id", "docs-fr-status");
  doc.body.appendChild(status);
  var host = doc.createElement("div");
  host.setAttribute("id", "window-body-docs-1");
  var article = doc.createElement("article");
  article.setAttribute("id", "doc-content");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3800";
  article.innerHTML = html;
  host.appendChild(article);
  doc.body.appendChild(host);

  var queue = [];
  var readOnly = false;
  var sandbox = {
    console: console,
    document: doc,
    NodeFilter: { SHOW_TEXT: 4 },
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
    getActiveArticle: function () { return article; },
    docsIsReadOnly: function () { return readOnly; },
    scheduleSave: function (id, content) {
      queue.push({ docId: String(id == null ? "" : id), html: String(content == null ? "" : content) });
    },
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    docsT: function (key, fallback, params) {
      var text = fallback == null ? key : fallback;
      params = params || {};
      return String(text).replace(/\{\$?(\w+)\}/g, function (all, name) {
        return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : all;
      });
    },
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(MODULE_SOURCE.nav, sandbox, { filename: "19_nav_core.js" });
  vm.runInContext(MODULE_SOURCE.find, sandbox, { filename: "21_find_replace.js" });
  vm.runInContext(MODULE_SOURCE.viewer, sandbox, { filename: "docs-export-helpers.js" });

  function dialog(find, replace) {
    var fields = {
      "#fr-find": { value: find },
      "#fr-replace": { value: replace || "" },
      "#fr-regex": { checked: false },
      "#fr-word": { checked: false },
      "#fr-case": { checked: false },
      "#fr-style": { value: "any" },
      "#fr-scope": { value: "all" },
      "#fr-result": { innerHTML: "" },
    };
    return {
      fields: fields,
      querySelector: function (selector) {
        return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
      },
    };
  }

  function viewerForm(find, replace) {
    var form = doc.createElement("form");
    var findInput = doc.createElement("input");
    findInput.setAttribute("name", "find");
    findInput.value = find || "";
    var replaceInput = doc.createElement("input");
    replaceInput.setAttribute("name", "replace");
    replaceInput.value = replace || "";
    var output = doc.createElement("div");
    output.setAttribute("id", "find-replace-results");
    var button = doc.createElement("button");
    button.setAttribute("type", "button");
    form.appendChild(findInput);
    form.appendChild(replaceInput);
    form.appendChild(output);
    form.appendChild(button);
    return { form: form, find: findInput, replace: replaceInput, output: output, button: button };
  }

  return {
    doc: doc,
    sandbox: sandbox,
    NS: sandbox.DocsNav,
    article: article,
    status: status,
    queue: queue,
    dialog: dialog,
    viewerForm: viewerForm,
    setReadOnly: function (value) { readOnly = !!value; },
  };
}

var FIXTURE = "<p>North North <b>No</b>rth</p>";

function flashClasses(node) {
  var found = [];
  dom.walk(node, function (candidate) {
    if (candidate.classList && candidate.classList.contains("gb-nav-flash")) found.push(candidate.tagName);
  });
  return found;
}

function test(name, fn) {
  try {
    fn();
    console.log("[PASS] " + name);
  } catch (error) {
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
    process.exitCode = 1;
  }
}

function submit(world, viewer) {
  world.sandbox.GBDocsFindReplace({ preventDefault: function () {}, target: viewer.form });
}

test("#3800: Find over three hits (one split across <b>) leaves the article untouched", function () {
  var world = boot(FIXTURE);
  var before = world.article.innerHTML;
  var beforeText = world.article.textContent;
  var beforeBody = world.doc.body.innerHTML;
  assert.strictEqual(before, FIXTURE, "fixture serializes as shipped");

  for (var round = 0; round < 3; round += 1) {
    var matches = world.NS.search(world.dialog("North", ""));
    assert.strictEqual(matches.length, 3, "the split formatting still yields three hits");
    assert.strictEqual(world.article.innerHTML, before, "Find must not change one byte (round " + round + ")");
    assert.strictEqual(world.article.textContent, beforeText, "Find must not change the visible body");
    assert.strictEqual(world.doc.body.innerHTML, beforeBody, "Find must not change the page body");
    assert.deepStrictEqual(flashClasses(world.article), [],
      "revealing a hit must not write a highlight class into the document");
    assert.strictEqual(world.status.textContent.indexOf("3"), 0, "the count is announced without an edit");
  }
  world.NS.searchNext(world.dialog("North", ""));
  world.NS.searchPrevious(world.dialog("North", ""));
  world.NS.findMatches("North", {});
  assert.strictEqual(world.article.innerHTML, before, "Next/Previous must not touch the document");
  assert.deepStrictEqual(flashClasses(world.article), [], "Next/Previous must not mark the document");
  assert.strictEqual(world.queue.length, 0, "Find/Next/Previous must never queue a save");
});

test("#3800: the reveal highlight animates instead of writing a class", function () {
  var world = boot(FIXTURE);
  var calls = [];
  world.article.querySelectorAll("p").forEach(function (node) {
    node.animate = function (frames, options) { calls.push({ frames: frames, options: options }); };
  });
  world.article.querySelector("b").animate = function (frames, options) {
    calls.push({ frames: frames, options: options });
  };

  world.NS.search(world.dialog("North", ""));
  world.NS.searchNext(world.dialog("North", ""));
  assert.ok(calls.length >= 1, "revealing a hit animates the target");
  assert.strictEqual(calls[0].frames.length, 2, "the outline fades without touching the markup");
  assert.strictEqual(calls[0].options.duration, 1400, "the highlight is transient");
  assert.deepStrictEqual(flashClasses(world.article), [], "the processable DOM stays untouched");
  assert.strictEqual(world.queue.length, 0, "the highlight never queues a save");
});

test("#3800: chrome outside the document keeps the class fallback", function () {
  var world = boot(FIXTURE);
  var row = world.doc.createElement("div");
  world.doc.body.appendChild(row);
  world.NS.flash(row);
  assert.deepStrictEqual(flashClasses(row), ["DIV"], "an outline row still flashes without Element.animate");
});

test("#3800: a query with no hit writes nothing and queues nothing", function () {
  var world = boot(FIXTURE);
  var before = world.article.innerHTML;
  var matches = world.NS.search(world.dialog("South", ""));
  assert.strictEqual(matches.length, 0, "South is absent from the fixture");
  assert.strictEqual(world.article.innerHTML, before, "a failed search keeps the exact HTML");
  assert.strictEqual(world.queue.length, 0, "a failed search must not save");
});

test("#3800: the viewer Buscar form never edits, even with a replacement typed", function () {
  var world = boot(FIXTURE);
  var viewer = world.viewerForm("North", "");
  var before = world.article.innerHTML;
  var beforeBody = world.doc.body.innerHTML;

  submit(world, viewer);
  assert.strictEqual(world.article.innerHTML, before, "Buscar must leave the document byte-for-byte intact");
  assert.strictEqual(world.doc.body.innerHTML, beforeBody, "Buscar must leave the page body untouched");
  assert.deepStrictEqual(flashClasses(world.article), [], "Buscar must not write a highlight into the document");
  assert.strictEqual(world.queue.length, 0, "Buscar must not put a save on the queue");
  assert.ok(viewer.output.innerHTML.indexOf("3") >= 0, "Buscar reports the three hits: " + viewer.output.innerHTML);

  viewer.replace.value = "South";
  submit(world, viewer);
  submit(world, viewer);
  assert.strictEqual(world.article.innerHTML, before, "filling Replace is still not an edit");
  assert.strictEqual(world.queue.length, 0, "a typed replacement alone must not save");
});

test("#3800: explicit Replace changes only the current hit and queues one save", function () {
  var world = boot(FIXTURE);
  var viewer = world.viewerForm("North", "South");
  submit(world, viewer);
  world.sandbox.GBDocsReplaceCurrent({ preventDefault: function () {}, target: viewer.button });

  assert.strictEqual(world.article.innerHTML, "<p>South North <b>No</b>rth</p>",
    "only the first hit changes, the <b> run survives: " + world.article.innerHTML);
  assert.strictEqual(world.queue.length, 1, "an effective Replace queues exactly one save");
  assert.strictEqual(world.queue[0].docId, "doc-3800", "the save belongs to the edited document");
  assert.strictEqual(world.queue[0].html, world.article.innerHTML, "the save carries the edited HTML");
});

test("#3800: Replace all rewrites every hit, including the formatted one", function () {
  var world = boot(FIXTURE);
  var viewer = world.viewerForm("North", "South");
  submit(world, viewer);
  world.sandbox.GBDocsReplaceAll({ preventDefault: function () {}, target: viewer.button });

  assert.strictEqual(world.article.innerHTML, "<p>South South <b>South</b></p>",
    "all three hits change exactly once: " + world.article.innerHTML);
  assert.strictEqual(world.queue.length, 1, "Replace all queues one save, not one per hit");
  assert.ok(viewer.output.innerHTML.indexOf("0") >= 0, "the refreshed count reports zero hits");
});

test("#3800: an empty replacement needs confirmation and a cancel saves nothing", function () {
  var world = boot(FIXTURE);
  var viewer = world.viewerForm("North", "");
  submit(world, viewer);
  var before = world.article.innerHTML;
  var asked = 0;

  world.sandbox.GBModal = {
    confirm: function () { asked += 1; return false; },
  };
  world.sandbox.GBDocsReplaceAll({ preventDefault: function () {}, target: viewer.button });
  assert.strictEqual(asked, 1, "an empty replacement always asks first");
  assert.strictEqual(world.article.innerHTML, before, "Cancel leaves the original HTML intact");
  assert.strictEqual(world.queue.length, 0, "Cancel must not queue a save");

  world.sandbox.GBModal = {
    confirm: function () { asked += 1; return true; },
  };
  world.sandbox.GBDocsReplaceAll({ preventDefault: function () {}, target: viewer.button });
  assert.strictEqual(asked, 2, "the confirmation is asked on every empty replacement");
  assert.strictEqual(world.article.innerHTML, "<p>  <b></b></p>",
    "an approved empty replacement removes exactly the three hits");
  assert.strictEqual(world.queue.length, 1, "an approved replacement queues one save");
});

test("#3800: Esc cancels a viewer Find and queues no save", function () {
  var world = boot(FIXTURE);
  var viewer = world.viewerForm("North", "South");
  var before = world.article.innerHTML;
  submit(world, viewer);
  assert.ok(viewer.output.innerHTML.indexOf("3") >= 0, "the viewer first reports three hits");

  var escape = {
    key: "Escape",
    target: viewer.form,
    preventDefault: function () { this.prevented = true; },
  };
  assert.strictEqual(world.sandbox.GBDocsFindCancel(escape), false, "Esc is handled by the viewer");
  assert.strictEqual(escape.prevented, true, "Esc is consumed, not left to the browser");
  assert.strictEqual(world.article.innerHTML, before, "Esc must not remove or rewrite a hit");
  assert.strictEqual(world.queue.length, 0, "Esc must never queue a save");
  assert.strictEqual(viewer.output.innerHTML, "", "Esc clears the viewer results");
  assert.strictEqual(world.NS.currentMatch(), null, "Esc drops the pending match");
});

test("#3800: read-only mode finds but refuses every replace path", function () {
  var world = boot(FIXTURE);
  var before = world.article.innerHTML;
  world.setReadOnly(true);

  var matches = world.NS.search(world.dialog("North", "South"));
  assert.strictEqual(matches.length, 3, "Find still works on a read-only document");
  assert.strictEqual(world.article.innerHTML, before, "a read-only Find edits nothing");

  assert.strictEqual(world.NS.replaceCurrent(world.dialog("North", "South"), world.NS.currentMatch()), 0,
    "Replace is refused");
  assert.strictEqual(world.NS.replaceAll(world.dialog("North", "South")), 0, "Replace all is refused");
  assert.strictEqual(world.NS.undoReplace(), false, "Undo is refused");
  assert.strictEqual(world.article.innerHTML, before, "no read-only replace path touches the document");
  assert.strictEqual(world.queue.length, 0, "no read-only replace path queues a save");
});

test("#3800: the read-only viewer hides Replace and saves nothing", function () {
  var world = boot(FIXTURE);
  var before = world.article.innerHTML;
  world.setReadOnly(true);
  var viewer = world.viewerForm("North", "South");

  submit(world, viewer);
  assert.strictEqual(world.article.innerHTML, before, "the read-only viewer Find leaves the document intact");
  assert.strictEqual(world.queue.length, 0, "the read-only viewer Find queues no save");
  assert.ok(viewer.output.innerHTML.indexOf("3") >= 0, "the read-only viewer reports the hits");
  assert.strictEqual(viewer.output.innerHTML.indexOf("GBDocsReplaceCurrent"), -1,
    "no Replace button is rendered in read-only mode: " + viewer.output.innerHTML);

  assert.strictEqual(world.sandbox.GBDocsReplaceCurrent({ preventDefault: function () {}, target: viewer.button }), false,
    "the viewer Replace handler refuses a read-only document");
  assert.strictEqual(world.sandbox.GBDocsReplaceAll({ preventDefault: function () {}, target: viewer.button }), false,
    "the viewer Replace-all handler refuses a read-only document");
  assert.strictEqual(world.article.innerHTML, before, "no viewer replace path edits a read-only document");
  assert.strictEqual(world.queue.length, 0, "no viewer replace path queues a save");
});

console.log("\n#3800 regression complete: " + (process.exitCode ? "FAILED" : "OK"));
