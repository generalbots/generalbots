#!/usr/bin/env node
"use strict";

/*
 * #3800 — Docs "Buscar" removed matching text and requested a save when only
 * the Find field was filled. Searching and moving between hits must be a
 * read-only operation: no text-node write and no save. Only a separate
 * explicit Replace action may edit the document, and it may change exactly
 * the current match.
 *
 * Runs the shipped docs/modules/19_nav_core.js + 21_find_replace.js in a Node
 * vm over the same tiny article fixture used by the #3738 regression.
 *
 * Run: node botui/ui/suite/tests/issue_3800_docs_search_readonly_offline.js
 */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MODULES = path.resolve(__dirname, "..", "docs", "modules");
var NAV_SOURCE = fs.readFileSync(path.join(MODULES, "19_nav_core.js"), "utf8");
var FIND_SOURCE = fs.readFileSync(path.join(MODULES, "21_find_replace.js"), "utf8");
var EXPORT_SOURCE = fs.readFileSync(path.resolve(__dirname, "..", "docs", "docs-export-helpers.js"), "utf8");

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

function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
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

function makeWorld(texts) {
  var active = { article: makeArticle(texts || ["North North", "North"], "doc-3800") };
  var statusHost = { textContent: "" };
  var saves = [];
  var readOnly = false;
  var listeners = {};
  function fakeControl() {
    return { value: "", checked: false, disabled: false,
      addEventListener: function () {}, focus: function () {} };
  }
  var dialogNode = {
    addEventListener: function () {},
    querySelector: function () { return fakeControl(); },
    querySelectorAll: function () { return []; },
    offsetParent: {}
  };
  var modalHost = {
    innerHTML: "",
    querySelector: function (selector) {
      return selector === ".gb-fr-dialog" ? dialogNode : null;
    }
  };

  var documentStub = {
    readyState: "complete",
    activeElement: null,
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
      if (id === "docs-fr-status") return statusHost;
      return id === "docs-modal-container" ? modalHost : null;
    },
    querySelector: function (selector) {
      return String(selector).indexOf("article") >= 0 ? active.article : null;
    },
    querySelectorAll: function (selector) {
      return String(selector).indexOf("article") >= 0 ? [active.article] : [];
    },
    createElement: function () {
      return {
        innerHTML: "",
        querySelector: function () { return null; },
        querySelectorAll: function () { return []; }
      };
    },
    addEventListener: function (type, fn) {
      (listeners[type] || (listeners[type] = [])).push(fn);
    },
    removeEventListener: function (type, fn) {
      var list = listeners[type] || [];
      var index = list.indexOf(fn);
      if (index >= 0) list.splice(index, 1);
    },
    dispatchEvent: function () { return true; }
  };

  var sandbox = {
    console: console,
    document: documentStub,
    NodeFilter: { SHOW_TEXT: 4 },
    getActiveArticle: function () { return active.article; },
    docsIsReadOnly: function () { return readOnly; },
    gbT: function (key, fallback) { return fallback == null ? key : fallback; },
    docsT: function (key, fallback, params) {
      var text = fallback == null ? key : fallback;
      params = params || {};
      return String(text).replace(/\{\$?(\w+)\}/g, function (all, name) {
        return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : all;
      });
    },
    setTimeout: function (fn) { if (typeof fn === "function") fn(); return 0; },
    clearTimeout: function () {}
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
      fields: fields,
      querySelector: function (selector) {
        return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
      }
    };
  }

  function viewerForm(values) {
    var v = values || {};
    var fields = {
      find: { value: v.find || "" },
      replace: { value: v.replace || "" }
    };
    var output = { innerHTML: "" };
    var article = active.article;
    var scope = {
      querySelector: function (selector) {
        return selector === "#doc-content" ? article : null;
      }
    };
    var form = {
      querySelector: function (selector) {
        if (selector === '[name="find"]') return fields.find;
        if (selector === '[name="replace"]') return fields.replace;
        if (selector === "#find-replace-results") return output;
        return null;
      },
      closest: function (selector) {
        return String(selector).indexOf("window-body-docs") >= 0 ? scope : null;
      }
    };
    return { form: form, fields: fields, output: output };
  }

  return {
    NS: NS, sandbox: sandbox, active: active, saves: saves, statusHost: statusHost,
    article: active.article, dialog: dialog, viewerForm: viewerForm,
    setReadOnly: function (value) { readOnly = !!value; },
    modalHost: modalHost,
    pressEscape: function () {
      var handlers = (listeners.keydown || []).slice();
      var event = { key: "Escape", prevented: false,
        preventDefault: function () { this.prevented = true; } };
      handlers.forEach(function (handler) { handler(event); });
      return event;
    }
  };
}

test("#3800: search and next/previous are read-only and enqueue no save", function () {
  var w = makeWorld();
  var before = w.article.innerHTML;
  var dialog = w.dialog({ find: "North", replace: "" });
  var matches = w.NS.search(dialog);
  assert(matches.length === 3, "expected three visible matches, got " + matches.length);
  assert(w.article.innerHTML === before, "search must not change one byte of the document");
  assert(w.saves.length === 0, "search must not enqueue a save");
  w.NS.searchNext(dialog);
  w.NS.searchNext(dialog);
  w.NS.searchPrevious(dialog);
  w.NS.findMatches("North", {});
  assert(w.article.innerHTML === before, "next/previous/findMatches must leave the HTML byte-for-byte intact");
  assert(w.saves.length === 0, "next/previous/findMatches must enqueue zero saves");
});

test("#3800: a search with no matches writes nothing and saves nothing", function () {
  var w = makeWorld();
  var before = w.article.innerHTML;
  var dialog = w.dialog({ find: "South", replace: "" });
  assert(w.NS.search(dialog).length === 0, "there is no South in the fixture");
  assert(w.article.innerHTML === before, "a failed search must not delete or rewrite text");
  assert(w.saves.length === 0, "a failed search must not save");
});

test("#3800: explicit Replace changes only the current match and saves once", function () {
  var w = makeWorld();
  var before = w.article.innerHTML;
  var dialog = w.dialog({ find: "North", replace: "" });
  w.NS.search(dialog);
  // The replacement is typed after searching: Replace must read it now.
  dialog.fields["#fr-replace"].value = "South";
  var changed = w.NS.replaceCurrent(dialog, w.NS.currentMatch());
  assert(changed === 1, "Replace must report one changed occurrence");
  assert(w.article.innerHTML === "<p>South North</p><p>North</p>",
    "only the current match may change, got " + w.article.innerHTML);
  assert(w.article.innerHTML !== before, "the explicit action did change the match");
  assert(w.saves.length === 1, "an effective Replace enqueues exactly one save");
  assert(w.saves[0].docId === "doc-3800", "the save belongs to the active document");
  assert(w.saves[0].html === w.article.innerHTML, "the save carries the replaced HTML");
});

test("#3800: navigating to the second hit then Replace changes only that hit", function () {
  var w = makeWorld(["North North"]);
  var dialog = w.dialog({ find: "North", replace: "South" });
  w.NS.search(dialog);
  var second = w.NS.searchNext(dialog);
  assert(second && second.start === 6, "Next must move to the second occurrence");
  w.NS.replaceCurrent(dialog, w.NS.currentMatch());
  assert(w.article.innerHTML === "<p>North South</p>",
    "the first occurrence must stay untouched, got " + w.article.innerHTML);
  assert(w.saves.length === 1, "only the explicit replacement saves");
});

test("#3800: a no-op replacement saves nothing and adds no undo step", function () {
  var w = makeWorld(["North North"]);
  var before = w.article.innerHTML;
  var dialog = w.dialog({ find: "North", replace: "North" });
  w.NS.search(dialog);
  var changed = w.NS.replaceCurrent(dialog, w.NS.currentMatch());
  assert(changed === 0, "replacing a match with itself changes nothing");
  assert(w.article.innerHTML === before, "no-op replace must not rewrite the DOM");
  assert(w.saves.length === 0, "no-op replace must not enqueue a save");
  assert(w.NS.undoReplace() === false, "no-op replace must not add an undo step");
});

test("#3800: undo after explicit Replace restores the document with one save", function () {
  var w = makeWorld();
  var before = w.article.innerHTML;
  var dialog = w.dialog({ find: "North", replace: "South" });
  w.NS.search(dialog);
  w.NS.replaceCurrent(dialog, w.NS.currentMatch());
  assert(w.saves.length === 1, "replace saved once");
  assert(w.NS.undoReplace() === true, "the explicit replacement is undoable");
  assert(w.article.innerHTML === before, "undo restores the exact pre-replace HTML");
  assert(w.saves.length === 2, "undo enqueues its own single save");
});

test("#3800: the viewer Buscar form searches read-only and saves only on Replace", function () {
  var w = makeWorld(["North North", "North"]);
  vm.runInContext(EXPORT_SOURCE, w.sandbox, { filename: "docs-export-helpers.js" });
  var before = w.article.innerHTML;
  var viewer = w.viewerForm({ find: "North", replace: "" });
  w.sandbox.GBDocsFindReplace({ preventDefault: function () {}, target: viewer.form });
  assert(w.article.innerHTML === before, "Buscar must leave the viewer document byte-for-byte intact");
  assert(w.saves.length === 0, "Buscar must enqueue zero saves");
  assert(viewer.output.innerHTML.indexOf("3 matches") >= 0,
    "Buscar must report the matches without applying them: " + viewer.output.innerHTML);
  // Filling the replacement field is still not an edit by itself. Only the
  // separate Replace action below may write.
  viewer.fields.replace.value = "South";
  w.sandbox.GBDocsFindReplace({ preventDefault: function () {}, target: viewer.form });
  assert(w.article.innerHTML === before, "a second Buscar submit must still not change the document");
  assert(w.saves.length === 0, "a second Buscar submit must still enqueue zero saves");
  // The explicit Replace button reads the current replacement input.
  var button = { form: viewer.form,
    closest: function (selector) { return selector === "button" ? button : null; } };
  w.sandbox.GBDocsReplaceCurrent({ preventDefault: function () {}, target: button });
  assert(w.article.innerHTML === "<p>South North</p><p>North</p>",
    "explicit Replace must change only the current viewer match, got " + w.article.innerHTML);
  assert(w.saves.length === 1, "explicit Replace must enqueue exactly one save");
  assert(viewer.output.innerHTML.indexOf("2 matches") >= 0,
    "the viewer result count refreshes after the replacement: " + viewer.output.innerHTML);
});

test("#3800: Esc cancels the Find dialog without a save or a text change", function () {
  var w = makeWorld();
  var before = w.article.innerHTML;
  w.NS.openFindReplace();
  var dialog = w.dialog({ find: "North", replace: "South" });
  w.NS.search(dialog);
  assert(w.statusHost.textContent.indexOf("3") >= 0, "the search first reports three matches");
  var escape = w.pressEscape();
  assert(escape.prevented === true, "Esc must be consumed by the Find dialog");
  assert(w.article.innerHTML === before, "cancelling Find must leave the document byte-for-byte intact");
  assert(w.saves.length === 0, "cancelling Find must enqueue zero saves");
  assert(w.NS.currentMatch() === null, "Esc drops the pending match instead of keeping it for Replace");
  assert(w.statusHost.textContent === "", "Esc clears the search status");
  assert(w.modalHost.innerHTML === "", "Esc closes the Find dialog");
});

test("#3800: Esc cancels a viewer Buscar with a typed replacement and saves nothing", function () {
  var w = makeWorld(["North North", "North"]);
  vm.runInContext(EXPORT_SOURCE, w.sandbox, { filename: "docs-export-helpers.js" });
  var before = w.article.innerHTML;
  var viewer = w.viewerForm({ find: "North", replace: "South" });
  w.sandbox.GBDocsFindReplace({ preventDefault: function () {}, target: viewer.form });
  assert(viewer.output.innerHTML.indexOf("3 matches") >= 0, "the viewer first reports three matches");
  var escape = { key: "Escape", target: viewer.form,
    preventDefault: function () { this.prevented = true; } };
  assert(w.sandbox.GBDocsFindCancel(escape) === false, "Esc is handled and does not submit the form");
  assert(escape.prevented === true, "Esc must be consumed in the viewer form");
  assert(w.article.innerHTML === before, "Esc must not remove or rewrite matching text");
  assert(w.saves.length === 0, "Esc must enqueue zero saves");
  assert(viewer.output.innerHTML === "", "Esc clears the viewer result list");
  assert(w.NS.currentMatch() === null, "Esc drops the pending viewer match");
});

test("#3800: read-only mode still finds matches but never Replace or saves", function () {
  var w = makeWorld(["North North", "North"]);
  var before = w.article.innerHTML;
  w.setReadOnly(true);
  var dialog = w.dialog({ find: "North", replace: "South" });
  assert(w.NS.search(dialog).length === 3, "Find must keep working on a read-only document");
  assert(w.article.innerHTML === before, "a read-only search changes nothing");
  assert(w.saves.length === 0, "a read-only search saves nothing");
  assert(w.NS.replaceCurrent(dialog, w.NS.currentMatch()) === 0, "Replace is refused in read-only mode");
  assert(w.NS.replaceAll(dialog) === 0, "Replace all is refused in read-only mode");
  assert(w.NS.undoReplace() === false, "Undo is refused in read-only mode");
  assert(w.article.innerHTML === before, "no read-only Replace path may touch a text node");
  assert(w.saves.length === 0, "no read-only Replace path may enqueue a save");
});

test("#3800: the viewer offers no Replace action in a read-only document", function () {
  var w = makeWorld(["North North", "North"]);
  vm.runInContext(EXPORT_SOURCE, w.sandbox, { filename: "docs-export-helpers.js" });
  var before = w.article.innerHTML;
  w.setReadOnly(true);
  var viewer = w.viewerForm({ find: "North", replace: "South" });
  w.sandbox.GBDocsFindReplace({ preventDefault: function () {}, target: viewer.form });
  assert(w.article.innerHTML === before, "a read-only viewer Buscar leaves the document intact");
  assert(w.saves.length === 0, "a read-only viewer Buscar saves nothing");
  assert(viewer.output.innerHTML.indexOf("3 matches") >= 0, "the viewer still reports the matches");
  assert(viewer.output.innerHTML.indexOf("GBDocsReplaceCurrent") === -1,
    "read-only mode must not render a Replace button: " + viewer.output.innerHTML);
  var button = { form: viewer.form,
    closest: function (selector) { return selector === "button" ? button : null; } };
  assert(w.sandbox.GBDocsReplaceCurrent({ preventDefault: function () {}, target: button }) === false,
    "the viewer Replace handler refuses a read-only document");
  assert(w.sandbox.GBDocsReplaceAll({ preventDefault: function () {}, target: button }) === false,
    "the viewer Replace-all handler refuses a read-only document");
  assert(w.article.innerHTML === before, "neither handler may edit the read-only document");
  assert(w.saves.length === 0, "neither handler may enqueue a save");
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
