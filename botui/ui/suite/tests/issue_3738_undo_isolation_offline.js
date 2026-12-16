#!/usr/bin/env node
"use strict";

/*
 * #3738 — Docs "Undo replace" must never write a previous document's HTML
 * into the document that is active now.
 *
 * Executes the real docs modules (19_nav_core.js + 21_find_replace.js) in a
 * Node vm with two independent articles A and B and a mutable active editor,
 * then asserts the issue's two-document case:
 *
 *   - replace all in A, switch to B, undo → B unchanged;
 *   - no save is issued with A's HTML under B's id;
 *   - the stale attempt explains that undo is unavailable;
 *   - exactly one save is issued by a valid undo;
 *   - a reused DOM node cannot carry the previous document's transaction;
 *   - a remote update or editor close also invalidates the history.
 *
 * Run: node botui/ui/suite/tests/issue_3738_undo_isolation_offline.js
 */

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.resolve(__dirname, "..", "docs", "modules");
var NAV_SOURCE = fs.readFileSync(path.join(MODULES, "19_nav_core.js"), "utf8");
var FIND_SOURCE = fs.readFileSync(path.join(MODULES, "21_find_replace.js"), "utf8");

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

function textNode(data) {
  var node = {
    data: String(data),
    parentElement: { tagName: "P", style: {} }
  };
  Object.defineProperty(node, "textContent", {
    get: function () { return node.data; }
  });
  return node;
}

function stripTags(value) {
  return String(value == null ? "" : value).replace(/<[^>]*>/g, "");
}

function paragraphsFrom(html) {
  var texts = [];
  var re = /<p[^>]*>([\s\S]*?)<\/p>/gi;
  var match = re.exec(String(html == null ? "" : html));
  while (match) {
    texts.push(stripTags(match[1]));
    match = re.exec(String(html));
  }
  if (!texts.length && String(html == null ? "" : html).trim()) {
    texts.push(stripTags(html));
  }
  return texts.length ? texts : [""];
}

function makeArticle(texts, docId) {
  var nodes = texts.map(textNode);
  var article = {
    tagName: "ARTICLE",
    dataset: { docId: String(docId || "") },
    querySelectorAll: function () { return []; },
    cloneNode: function () {
      return makeArticle(nodes.map(function (node) { return node.data; }), article.dataset.docId);
    },
    addEventListener: function () {},
    removeEventListener: function () {},
    dispatchEvent: function () { return true; },
    scrollIntoView: function () {}
  };
  Object.defineProperty(article, "__textNodes", {
    get: function () { return nodes; }
  });
  Object.defineProperty(article, "innerHTML", {
    get: function () {
      return nodes.map(function (node) { return "<p>" + node.data + "</p>"; }).join("");
    },
    set: function (value) {
      nodes = paragraphsFrom(value).map(textNode);
    }
  });
  Object.defineProperty(article, "textContent", {
    get: function () {
      return nodes.map(function (node) { return node.data; }).join(" ");
    }
  });
  return article;
}

function makeWorld() {
  var active = { article: null };
  var statusHost = { textContent: "" };
  var saves = [];

  var documentStub = {
    createTreeWalker: function (root) {
      var list = (root && root.__textNodes) || [];
      var index = -1;
      return {
        currentNode: null,
        nextNode: function () {
          index += 1;
          if (index >= list.length) {
            this.currentNode = null;
            return null;
          }
          this.currentNode = list[index];
          return this.currentNode;
        }
      };
    },
    getElementById: function (id) {
      return id === "docs-fr-status" ? statusHost : null;
    },
    querySelector: function (selector) {
      return String(selector).indexOf("article") >= 0 ? active.article : null;
    },
    createElement: function () {
      return {
        innerHTML: "",
        querySelector: function () { return null; },
        querySelectorAll: function () { return []; }
      };
    },
    addEventListener: function () {},
    removeEventListener: function () {},
    dispatchEvent: function () { return true; }
  };

  var sandbox = {
    console: console,
    document: documentStub,
    NodeFilter: { SHOW_TEXT: 4 },
    getActiveArticle: function () { return active.article; },
    gbT: function (key, fallback) { return fallback == null ? key : fallback; }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(NAV_SOURCE, sandbox, { filename: "19_nav_core.js" });
  vm.runInContext(FIND_SOURCE, sandbox, { filename: "21_find_replace.js" });

  var NS = sandbox.window.DocsNav;
  NS.save = function () {
    saves.push({
      docId: active.article ? String(active.article.dataset.docId || "") : "",
      html: active.article ? active.article.innerHTML : ""
    });
  };

  function dialog(values) {
    var v = values || {};
    var fields = {
      "#fr-find": { value: v.find || "" },
      "#fr-replace": { value: v.replace || "" },
      "#fr-regex": { checked: !!v.regex },
      "#fr-word": { checked: !!v.wholeWord },
      "#fr-case": { checked: !!v.matchCase },
      "#fr-style": { value: v.style || "any" },
      "#fr-scope": { value: v.scope || "all" },
      "#fr-result": { innerHTML: "" }
    };
    return {
      querySelector: function (selector) {
        return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
      }
    };
  }

  return {
    NS: NS,
    active: active,
    saves: saves,
    statusHost: statusHost,
    makeArticle: makeArticle,
    dialog: dialog
  };
}

function text(host) {
  return String(host.textContent || "");
}

test("#3738: the real nav and find-replace modules expose the identity API", function () {
  var w = makeWorld();
  ["getArticle", "editorIdentity", "markEditorStale", "invalidateReplaceHistory",
    "replaceAll", "undoReplace"].forEach(function (name) {
    assert.strictEqual(typeof w.NS[name], "function", name + " must be exported");
  });
});

test("#3738: replace in A, switch to B, undo leaves B and storage untouched", function () {
  var w = makeWorld();
  var articleA = w.makeArticle(["Alpha one", "Alpha two"], "doc-a");
  var articleB = w.makeArticle(["Bravo only"], "doc-b");
  w.active.article = articleA;

  w.NS.replaceAll(w.dialog({ find: "Alpha", replace: "Omega" }));

  assert.ok(articleA.innerHTML.indexOf("Omega one") >= 0, "replace-all must change A");
  assert.strictEqual(articleB.innerHTML, "<p>Bravo only</p>", "B must not change");
  assert.strictEqual(w.saves.length, 1, "replace-all saves A once");
  assert.strictEqual(w.saves[0].docId, "doc-a", "the save belongs to A");
  assert.ok(w.saves[0].html.indexOf("Omega") >= 0, "the save carries A's replaced HTML");

  var beforeB = articleB.innerHTML;
  w.active.article = articleB;
  var undone = w.NS.undoReplace();

  assert.strictEqual(undone, false, "undo must be refused on a different document");
  assert.strictEqual(articleB.innerHTML, beforeB, "B must stay byte-for-byte unchanged");
  assert.strictEqual(w.saves.length, 1, "a stale undo must not save");
  assert.strictEqual(
    w.saves.filter(function (save) { return save.docId === "doc-b"; }).length,
    0,
    "no save may write under B's id"
  );
  assert.ok(articleA.innerHTML.indexOf("Omega") >= 0,
    "A must not be restored through the wrong document either");
  assert.ok(text(w.statusHost).indexOf("Undo unavailable") >= 0,
    "the stale attempt must explain that undo is unavailable: " + text(w.statusHost));
});

test("#3738: a valid undo afterwards saves exactly once", function () {
  var w = makeWorld();
  var articleA = w.makeArticle(["Alpha one", "Alpha two"], "doc-a");
  var articleB = w.makeArticle(["Bravo only"], "doc-b");
  w.active.article = articleA;
  w.NS.replaceAll(w.dialog({ find: "Alpha", replace: "Omega" }));

  w.active.article = articleB;
  assert.strictEqual(w.NS.undoReplace(), false, "the cross-document undo is refused");
  assert.strictEqual(w.saves.length, 1, "the refused undo did not save");

  // Returning to A does not resurrect the invalidated transaction.
  w.active.article = articleA;
  assert.strictEqual(w.NS.undoReplace(), false, "the old transaction stays invalid");
  assert.strictEqual(w.saves.length, 1, "returning to A did not save");

  w.NS.replaceAll(w.dialog({ find: "Omega", replace: "Final" }));
  assert.ok(articleA.innerHTML.indexOf("Final one") >= 0, "the fresh replace applies to A");
  assert.strictEqual(w.saves.length, 2, "the fresh replace saves A once");

  var beforeUndo = articleA.innerHTML;
  assert.strictEqual(w.NS.undoReplace(), true, "a matching transaction must undo");
  assert.strictEqual(w.saves.length, 3, "a valid undo saves exactly once");
  assert.strictEqual(w.saves[2].docId, "doc-a", "the undo save belongs to A");
  assert.strictEqual(articleA.innerHTML,
    beforeUndo.replace("Final one", "Omega one").replace("Final two", "Omega two"),
    "the valid undo restores the pre-replace HTML");
  assert.ok(text(w.statusHost).indexOf("Replacement undone") >= 0,
    "the valid undo reports success");
});

test("#3738: a reused DOM node cannot carry the previous document's transaction", function () {
  var w = makeWorld();
  var article = w.makeArticle(["Alpha body"], "doc-a");
  w.active.article = article;
  w.NS.replaceAll(w.dialog({ find: "Alpha", replace: "Omega" }));
  assert.strictEqual(w.saves.length, 1, "replace-all saved the first document");

  // Same node, repurposed for another document: the docId changed, the DOM
  // element identity did not.
  article.dataset.docId = "doc-b";
  article.innerHTML = "<p>Bravo body</p>";
  var before = article.innerHTML;
  var undone = w.NS.undoReplace();

  assert.strictEqual(undone, false, "the reused node must not undo the old document");
  assert.strictEqual(article.innerHTML, before, "the reused node keeps its new content");
  assert.strictEqual(w.saves.length, 1, "the refused undo must not save");
  assert.ok(text(w.statusHost).indexOf("Undo unavailable") >= 0,
    "the reused node reports undo unavailable");
});

test("#3738: a remote update invalidates the pending transaction", function () {
  var w = makeWorld();
  var article = w.makeArticle(["Alpha body"], "doc-a");
  w.active.article = article;
  w.NS.replaceAll(w.dialog({ find: "Alpha", replace: "Omega" }));
  assert.strictEqual(w.saves.length, 1, "replace-all saved once");

  article.innerHTML = "<p>Remote body</p>";
  w.NS.markEditorStale("remote-update");
  var before = article.innerHTML;

  assert.strictEqual(w.NS.undoReplace(), false, "a remote update makes undo stale");
  assert.strictEqual(article.innerHTML, before, "the collaborator's content is preserved");
  assert.strictEqual(w.saves.length, 1, "the stale undo must not save");
  assert.ok(text(w.statusHost).indexOf("Undo unavailable") >= 0,
    "the remote update reports undo unavailable");
});

test("#3738: closing the editor invalidates the pending transaction", function () {
  var w = makeWorld();
  var article = w.makeArticle(["Alpha body"], "doc-a");
  w.active.article = article;
  w.NS.replaceAll(w.dialog({ find: "Alpha", replace: "Omega" }));
  assert.strictEqual(w.saves.length, 1, "replace-all saved once");

  w.NS.markEditorStale("close");
  var before = article.innerHTML;

  assert.strictEqual(w.NS.undoReplace(), false, "a closed editor makes undo stale");
  assert.strictEqual(article.innerHTML, before, "the closed editor content is untouched");
  assert.strictEqual(w.saves.length, 1, "the stale undo must not save");
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
