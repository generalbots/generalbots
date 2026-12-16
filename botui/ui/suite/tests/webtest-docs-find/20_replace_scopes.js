"use strict";

/*
 * #3739 — Replace All produced "tigerer" inside a table cell and never found
 * a word split by inline formatting.
 *
 * Fixture:
 *   <article contenteditable>
 *     <table><tbody><tr><td><p>cat</p></td></tr></tbody></table>
 *     <p>c<strong>at</strong></p>
 *   </article>
 *
 * DocsNav.searchScopes returned the TD and the P inside it, so the same source
 * text node was searched (and replaced) twice; <p>c<strong>at</strong></p> was
 * never found because each text run was searched on its own.
 *
 * This runs the shipped 19_nav_core.js + 21_find_replace.js in a Node vm over
 * the deterministic DOM from ../webtest-docs-nav/01_dom.js.
 */

var vm = require("vm");
var h = require("./00_harness");
var dom = require("../webtest-docs-nav/01_dom");

var CORE = h.readFile("docs/modules/19_nav_core.js");
var FIND = h.readFile("docs/modules/21_find_replace.js");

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
    var collect = function (node) {
      node.children.forEach(function (child) {
        if (child.nodeType === 3) {
          if (whatToShow === undefined || (whatToShow & 4)) nodes.push(child);
          return;
        }
        collect(child);
      });
    };
    collect(root);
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

function makeDialog(find, replace) {
  var fields = {
    "#fr-find": { value: find },
    "#fr-replace": { value: replace },
    "#fr-regex": { checked: false },
    "#fr-word": { checked: false },
    "#fr-case": { checked: false },
    "#fr-style": { value: "any" },
    "#fr-scope": { value: "all" },
    "#fr-result": { innerHTML: "" },
  };
  return {
    querySelector: function (selector) {
      return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
    },
  };
}

function boot() {
  var doc = dom.makeDocument();
  installTreeWalker(doc);

  var host = doc.createElement("div");
  host.setAttribute("id", "docs-content");
  doc.body.appendChild(host);

  var article = doc.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3739";
  article.innerHTML =
    "<table><tbody><tr><td><p>cat</p></td></tr></tbody></table>" +
    "<p>c<strong>at</strong></p>";
  host.appendChild(article);

  var statuses = [];
  var sandbox = {
    window: null,
    document: doc,
    NodeFilter: { SHOW_TEXT: 4 },
    console: console,
    getActiveArticle: function () { return article; },
    scheduleSave: function () {},
    gbT: function (key, fallback, params) {
      var text = fallback || key;
      if (params && typeof params.n !== "undefined") {
        text = text.replace("{$n}", String(params.n));
      }
      return text;
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(CORE, sandbox, { filename: "19_nav_core.js" });
  vm.runInContext(FIND, sandbox, { filename: "21_find_replace.js" });

  var NS = sandbox.DocsNav;
  NS.status = function (message) { statuses.push(message); };

  return {
    NS: NS,
    article: article,
    statuses: statuses,
    dialog: makeDialog,
  };
}

function rangeKeys(matches) {
  var ids = [];
  function idOf(node) {
    var index = ids.indexOf(node);
    if (index < 0) {
      index = ids.length;
      ids.push(node);
    }
    return index;
  }
  return matches.map(function (match) {
    return match.segments.map(function (segment) {
      return idOf(segment.node) + ":" + segment.start + ":" + segment.end;
    }).join("|");
  });
}

h.test("RUNTIME #3739: overlapping TD/P scopes are collapsed, distinct text ranges stay", function () {
  var fx = boot();
  var bodyScopes = fx.NS.searchScopes(fx.article).filter(function (scope) {
    return scope.scope === "body";
  });

  h.assert(bodyScopes.length === 2,
    "expected the table paragraph and the split paragraph only, got " + bodyScopes.length);
  bodyScopes.forEach(function (outer) {
    bodyScopes.forEach(function (inner) {
      if (outer === inner) return;
      h.assert(!(outer.node.contains(inner.node) &&
        outer.node.textContent === inner.node.textContent),
        "a wrapper and its identical child must not both be searched");
    });
  });
});

h.test("RUNTIME #3739: concatenated block text matches a word split by <strong>", function () {
  var fx = boot();
  var matches = fx.NS.findMatches("cat", {});

  h.assert(matches.length === 2, "expected 2 distinct matches, got " + matches.length);
  h.assert(matches.every(function (match) { return match.text === "cat"; }),
    "every match must be the whole word 'cat'");
  h.assert(matches[0].node !== matches[1].node,
    "the table cell and the split paragraph are different source ranges");
  h.assert(matches.some(function (match) { return match.segments.length === 2; }),
    "the c<strong>at</strong> match must map back to two text nodes");

  var keys = rangeKeys(matches);
  h.assert(keys[0] !== keys[1], "matches must not share one source range");
});

h.test("RUNTIME #3739: Replace All writes 'tiger' twice, never 'tigerer'", function () {
  var fx = boot();
  fx.NS.replaceAll(fx.dialog("cat", "tiger"));

  var cells = fx.article.querySelectorAll("td");
  var paragraphs = fx.article.querySelectorAll("p");

  h.assert(cells.length === 1 && cells[0].textContent === "tiger",
    "table cell must read exactly 'tiger', got <" + (cells[0] && cells[0].textContent) + ">");
  h.assert(paragraphs.length === 2, "expected the table paragraph and the split paragraph");
  paragraphs.forEach(function (paragraph) {
    h.assert(paragraph.textContent === "tiger",
      "paragraph must read exactly 'tiger', got <" + paragraph.textContent + ">");
  });
  h.assert(fx.article.textContent === "tigertiger",
    "document text must be 'tigertiger', got <" + fx.article.textContent + ">");
  h.assert(fx.article.innerHTML.indexOf("tigerer") < 0, "no 'tigerer' may be produced");
  h.assert(fx.statuses[fx.statuses.length - 1] === "Replaced 2 occurrences",
    "count must report 2 replacements, got <" + fx.statuses[fx.statuses.length - 1] + ">");
});
