#!/usr/bin/env node
"use strict";

/*
 * #3738 — independent offline check against the shipped Docs modules.
 *
 * Loads the real 19_nav_core.js + 21_find_replace.js in a Node vm over the
 * deterministic DOM used by the docs navigation tests. It re-derives the issue
 * contract without importing the shipped assertions:
 *
 *   - Undo Replace must never write a previous document's HTML into the
 *     document that is active now (zero writes, byte-identical target).
 *   - A replace in one of two simultaneous windows saves that window's
 *     document, not whichever document happens to be active.
 *   - A valid undo writes once, to its own document, preserving markup.
 *   - A document change, remote edit, typing, close or reopen invalidates the
 *     pending transaction.
 *
 * Run: node botui/ui/suite/tests/issue_3738_undo_replace_isolation_node.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var TEST_DIR = __dirname;
var MODULE_DIR = path.resolve(TEST_DIR, "..", "docs", "modules");
var CORE_SOURCE = fs.readFileSync(path.join(MODULE_DIR, "19_nav_core.js"), "utf8");
var FIND_SOURCE = fs.readFileSync(path.join(MODULE_DIR, "21_find_replace.js"), "utf8");
var dom = require(path.resolve(TEST_DIR, "webtest-docs-nav", "01_dom.js"));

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
      }
    };
  };
}

function boot(articles) {
  var doc = dom.makeDocument();
  installTreeWalker(doc);
  var host = doc.createElement("div");
  host.setAttribute("id", "docs-content");
  doc.body.appendChild(host);
  var status = doc.createElement("div");
  status.setAttribute("id", "docs-fr-status");
  host.appendChild(status);

  var byId = {};
  var active = null;
  articles.forEach(function (spec) {
    var article = doc.createElement("article");
    article.setAttribute("contenteditable", "true");
    article.dataset.docId = spec.docId;
    article.innerHTML = spec.html;
    host.appendChild(article);
    byId[spec.docId] = article;
    if (!active) active = article;
  });

  var saves = [];
  var sandbox = {
    document: doc,
    NodeFilter: { SHOW_TEXT: 4 },
    console: console,
    getActiveArticle: function () { return active; },
    scheduleSave: function (docId, html) {
      saves.push({ docId: String(docId), html: String(html) });
    },
    gbT: function (key, fallback, params) {
      var text = fallback || key;
      if (params) {
        Object.keys(params).forEach(function (name) {
          text = text.replace("{$" + name + "}", String(params[name]));
        });
      }
      return text;
    }
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(CORE_SOURCE, sandbox, { filename: "19_nav_core.js" });
  vm.runInContext(FIND_SOURCE, sandbox, { filename: "21_find_replace.js" });

  function dialog(find, replace) {
    var fields = {
      "#fr-find": { value: find },
      "#fr-replace": { value: replace },
      "#fr-regex": { checked: false },
      "#fr-word": { checked: false },
      "#fr-case": { checked: false },
      "#fr-style": { value: "any" },
      "#fr-scope": { value: "all" },
      "#fr-result": { innerHTML: "" }
    };
    return {
      querySelector: function (selector) {
        return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
      }
    };
  }

  return {
    NS: sandbox.DocsNav,
    doc: doc,
    host: host,
    status: status,
    saves: saves,
    byId: byId,
    dialog: dialog,
    setActive: function (article) { active = article; },
    statusText: function () { return String(status.textContent || ""); },
    savesFor: function (docId) {
      return saves.filter(function (save) { return save.docId === docId; });
    }
  };
}

var passed = 0;
var failed = 0;

function test(name, fn) {
  try {
    fn();
    passed += 1;
    console.log("[PASS] " + name);
  } catch (error) {
    failed += 1;
    console.log("[FAIL] " + name + " :: " + (error && error.message ? error.message : error));
  }
}

function body(article) {
  return article.querySelector("p") || article;
}

test("#3738: the shipped modules expose the identity/undo API", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha</p>" }]);
  ["getArticle", "editorIdentity", "markEditorStale", "invalidateReplaceHistory",
    "replaceAll", "undoReplace"].forEach(function (name) {
    assert.strictEqual(typeof fx.NS[name], "function", name + " must be exported");
  });
});

test("#3738: replace in A, switch to B, undo writes nothing and B stays identical", function () {
  var fx = boot([
    { docId: "doc-a", html: "<p>Alpha one</p>" },
    { docId: "doc-b", html: "<p>Bravo only</p>" }
  ]);
  var A = fx.byId["doc-a"];
  var B = fx.byId["doc-b"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  assert.ok(body(A).textContent.indexOf("Omega one") >= 0, "A must be replaced");
  assert.strictEqual(fx.saves.length, 1, "replace-all saves exactly once");
  assert.strictEqual(fx.saves[0].docId, "doc-a", "the save belongs to A");

  var beforeB = B.innerHTML;
  fx.setActive(B);
  assert.strictEqual(fx.NS.undoReplace(), false, "cross-document undo must be refused");
  assert.strictEqual(B.innerHTML, beforeB, "B must stay byte-for-byte unchanged");
  assert.strictEqual(fx.saves.length, 1, "a refused undo must not save");
  assert.strictEqual(fx.savesFor("doc-b").length, 0, "nothing may be written under B's id");
  assert.ok(fx.statusText().indexOf("Undo unavailable") >= 0,
    "the stale attempt must explain why: " + fx.statusText());
});

test("#3738: unrelated typing after the replace invalidates the transaction", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha one</p>" }]);
  var A = fx.byId["doc-a"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  body(A).children[0]._text = "Omega one plus typing";
  var before = A.innerHTML;
  assert.strictEqual(fx.NS.undoReplace(), false, "typed-over undo must be refused");
  assert.strictEqual(A.innerHTML, before, "the typed content must be preserved");
  assert.strictEqual(fx.saves.length, 1, "the refused undo must not save");
});

test("#3738: a remote update invalidates the transaction without a stale hint", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha one</p>" }]);
  var A = fx.byId["doc-a"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  A.innerHTML = "<p>Remote collaborator text</p>";
  var before = A.innerHTML;
  assert.strictEqual(fx.NS.undoReplace(), false, "remote update must invalidate undo");
  assert.strictEqual(A.innerHTML, before, "the collaborator's content must survive");
  assert.strictEqual(fx.saves.length, 1, "no write on a stale undo");
});

test("#3738: a reused DOM node cannot replay the previous document", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha one</p>" }]);
  var A = fx.byId["doc-a"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  var applied = A.innerHTML;

  // Same element, same content, different document identity.
  A.dataset.docId = "doc-b";
  assert.strictEqual(fx.NS.undoReplace(), false, "a reused node must not undo the old document");
  assert.strictEqual(A.innerHTML, applied, "the reused node keeps its current content");
  assert.strictEqual(fx.savesFor("doc-b").length, 0, "nothing may be saved under the new id");
  assert.ok(fx.statusText().indexOf("Undo unavailable") >= 0, "the refusal is explained");
});

test("#3738: reopening the same document in a new node refuses the old transaction", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha one</p>" }]);
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  var reopened = fx.doc.createElement("article");
  reopened.setAttribute("contenteditable", "true");
  reopened.dataset.docId = "doc-a";
  reopened.innerHTML = "<p>Alpha one</p>";
  fx.host.appendChild(reopened);
  fx.setActive(reopened);
  var before = reopened.innerHTML;
  assert.strictEqual(fx.NS.undoReplace(), false, "a new editor instance must not inherit history");
  assert.strictEqual(reopened.innerHTML, before, "the reopened content is untouched");
  assert.strictEqual(fx.saves.length, 1, "no write on a refused undo");
});

test("#3738: closing the editor or losing the active article refuses undo", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>Alpha one</p>" }]);
  var A = fx.byId["doc-a"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  var before = A.innerHTML;
  fx.NS.markEditorStale("close");
  assert.strictEqual(fx.NS.undoReplace(), false, "a closed editor must invalidate undo");
  assert.strictEqual(A.innerHTML, before, "the closed editor content is untouched");

  fx.setActive(null);
  assert.strictEqual(fx.NS.undoReplace(), false, "no active article means no undo");
  assert.strictEqual(A.innerHTML, before, "nothing is written without an active article");
  assert.strictEqual(fx.saves.length, 1, "no write on a refused undo");
});

test("#3738: a valid undo saves once, to its own document, with markup intact", function () {
  var fx = boot([{ docId: "doc-a", html: "<p>c<strong>at</strong> and <em>cat</em></p>" }]);
  var A = fx.byId["doc-a"];
  var before = A.innerHTML;
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "both runs are replaced");
  assert.notStrictEqual(A.innerHTML, before, "the replace changed the document");

  assert.strictEqual(fx.NS.undoReplace(), true, "the matching transaction must undo");
  assert.strictEqual(A.innerHTML, before, "inline markup is restored byte-for-byte");
  assert.strictEqual(fx.saves.length, 2, "replace saved once and undo saved once");
  assert.strictEqual(fx.saves[1].docId, "doc-a", "the undo save belongs to A");
  assert.strictEqual(fx.saves[1].html, before, "the undo save carries the restored HTML");
  assert.ok(fx.statusText().indexOf("Replacement undone") >= 0, "undo reports success");
  assert.strictEqual(fx.NS.undoReplace(), false, "there is no second undo step");

  // Reopening the saved document shows the restored content.
  var reopened = fx.doc.createElement("article");
  reopened.setAttribute("contenteditable", "true");
  reopened.dataset.docId = "doc-a";
  reopened.innerHTML = fx.saves[1].html;
  assert.strictEqual(reopened.innerHTML, before, "the saved undo state reopens intact");
});

test("#3738: a round trip A -> B -> A never touches B", function () {
  var fx = boot([
    { docId: "doc-a", html: "<p>Alpha one</p>" },
    { docId: "doc-b", html: "<p>Bravo only</p>" }
  ]);
  var A = fx.byId["doc-a"];
  var B = fx.byId["doc-b"];
  var beforeB = B.innerHTML;
  var beforeA = A.innerHTML;
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  fx.setActive(B);
  assert.strictEqual(fx.NS.undoReplace(), false, "undo in B is refused");
  assert.strictEqual(B.innerHTML, beforeB, "B stays identical");
  fx.setActive(A);
  assert.strictEqual(fx.NS.undoReplace(), false, "the invalidated transaction stays dead in A");
  assert.strictEqual(A.innerHTML.indexOf("Omega") >= 0, true, "A keeps the replaced content");
  assert.notStrictEqual(A.innerHTML, beforeA, "A is not silently reverted after the refusal");
  assert.strictEqual(fx.savesFor("doc-b").length, 0, "no save under B's id anywhere");
});

test("#3738: a replace in a second window saves that window's document", function () {
  var fx = boot([
    { docId: "doc-a", html: "<p>Alpha one</p>" },
    { docId: "doc-b", html: "<p>Bravo one</p>" }
  ]);
  var A = fx.byId["doc-a"];
  var B = fx.byId["doc-b"];
  var beforeA = A.innerHTML;
  // A stays the globally active article; the viewer's find/replace form owns B.
  fx.NS.replaceAll(fx.dialog("Bravo", "Zulu"), B);

  assert.ok(body(B).textContent.indexOf("Zulu one") >= 0, "B is replaced");
  assert.strictEqual(A.innerHTML, beforeA, "A is untouched");
  assert.strictEqual(fx.saves.length, 1, "exactly one save");
  assert.strictEqual(fx.saves[0].docId, "doc-b", "the save carries B's id, never A's");
  assert.ok(fx.saves[0].html.indexOf("Zulu") >= 0, "the save carries B's replaced HTML");
  assert.strictEqual(fx.savesFor("doc-a").length, 0, "A must not be saved by B's replace");
  assert.strictEqual(fx.savesFor("doc-b").length, 1, "B is saved exactly once");
});

test("#3738: no scenario writes one document's HTML under another's id", function () {
  var fx = boot([
    { docId: "doc-a", html: "<p>Alpha one</p>" },
    { docId: "doc-b", html: "<p>Bravo one</p>" }
  ]);
  var A = fx.byId["doc-a"];
  var B = fx.byId["doc-b"];
  fx.NS.replaceAll(fx.dialog("Alpha", "Omega"));
  fx.NS.replaceAll(fx.dialog("Bravo", "Zulu"), B);
  fx.setActive(B);
  fx.NS.undoReplace();
  fx.setActive(A);
  fx.NS.undoReplace();

  fx.saves.forEach(function (save) {
    if (save.docId === "doc-a") {
      assert.ok(save.html.indexOf("Bravo") < 0 && save.html.indexOf("Zulu") < 0,
        "doc-a must never be saved with doc-b's text");
    }
    if (save.docId === "doc-b") {
      assert.ok(save.html.indexOf("Alpha") < 0 && save.html.indexOf("Omega") < 0,
        "doc-b must never be saved with doc-a's text");
    }
  });
  assert.strictEqual(fx.savesFor("doc-b").length, 1, "only the B replace saved B");
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
