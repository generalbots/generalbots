#!/usr/bin/env node
"use strict";

/*
 * #3739 — independent offline check against the shipped Docs modules.
 *
 * Loads the real 19_nav_core.js + 21_find_replace.js in a Node vm over the
 * deterministic DOM used by the docs navigation tests. It re-derives the issue
 * contract without importing the shipped assertions:
 *
 *   - the fixture cell and the formatted paragraph each preview exactly once;
 *   - Replace All writes "tiger" once in each logical paragraph, never
 *     "tigerer", and reports the real count;
 *   - shorter/longer/adjacent replacements, lists in tables, blockquotes,
 *     styling around the match, regex groups, zero-length patterns and
 *     separate cells all stay correct;
 *   - a match never crosses a paragraph, a cell or a protected widget;
 *   - one Undo restores the exact pre-replace markup and a save/reopen round
 *     trip keeps the replaced text.
 *
 * Run: node botui/ui/suite/tests/issue_3739_replace_all_runs_node.js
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

function boot(html) {
  var doc = dom.makeDocument();
  installTreeWalker(doc);
  var host = doc.createElement("div");
  host.setAttribute("id", "docs-content");
  doc.body.appendChild(host);
  var status = doc.createElement("div");
  status.setAttribute("id", "docs-fr-status");
  host.appendChild(status);
  var article = doc.createElement("article");
  article.setAttribute("contenteditable", "true");
  article.dataset.docId = "doc-3739";
  article.innerHTML = html;
  host.appendChild(article);

  var saves = [];
  var sandbox = {
    document: doc,
    NodeFilter: { SHOW_TEXT: 4 },
    console: console,
    setTimeout: function () { return 0; },
    getActiveArticle: function () { return article; },
    scheduleSave: function (docId, value) {
      saves.push({ docId: String(docId), html: String(value) });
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

  function dialog(find, replace, options) {
    var opts = options || {};
    var fields = {
      "#fr-find": { value: find },
      "#fr-replace": { value: replace },
      "#fr-regex": { checked: !!opts.regex },
      "#fr-word": { checked: !!opts.wholeWord },
      "#fr-case": { checked: !!opts.matchCase },
      "#fr-style": { value: opts.style || "any" },
      "#fr-scope": { value: opts.scope || "all" },
      "#fr-result": { innerHTML: "" }
    };
    return {
      fields: fields,
      querySelector: function (selector) {
        return Object.prototype.hasOwnProperty.call(fields, selector) ? fields[selector] : null;
      },
      previewRows: function () {
        return (String(fields["#fr-result"].innerHTML).match(/gb-fr-preview-row/g) || []).length;
      },
      previewDetails: function () {
        var html = String(fields["#fr-result"].innerHTML);
        var details = [];
        var rowRe = /<div class="gb-fr-preview-row" data-fr-location="([^"]*)">([\s\S]*?)<\/div>/g;
        var row;
        while ((row = rowRe.exec(html)) !== null) {
          var body = row[2];
          function spanText(name) {
            var hit = body.match(new RegExp('<span class="' + name + '">([\\s\\S]*?)</span>'));
            return hit ? hit[1] : "";
          }
          details.push({
            location: row[1],
            snippet: spanText("gb-fr-snippet"),
            change: spanText("gb-fr-change")
          });
        }
        return details;
      }
    };
  }

  return {
    NS: sandbox.DocsNav,
    article: article,
    status: status,
    saves: saves,
    dialog: dialog,
    statusText: function () { return String(status.textContent || ""); }
  };
}

function rangeKey(matches) {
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

var FIXTURE =
  "<table><tbody><tr><td><p>cat</p></td></tr></tbody></table>" +
  "<p>c<strong>at</strong></p>";

test("#3739: the fixture previews exactly two distinct ranges", function () {
  var fx = boot(FIXTURE);
  var matches = fx.NS.findMatches("cat", {});
  assert.strictEqual(matches.length, 2, "expected exactly two matches");
  assert.ok(matches.every(function (match) { return match.text === "cat"; }),
    "each match is the whole word 'cat'");
  assert.ok(matches.some(function (match) { return match.segments.length === 2; }),
    "the split paragraph maps to two text nodes");
  var keys = rangeKey(matches);
  assert.notStrictEqual(keys[0], keys[1], "the two matches use different source ranges");

  var dialog = fx.dialog("cat", "");
  assert.strictEqual(fx.NS.search(dialog, fx.article).length, 2, "search returns two matches");
  assert.strictEqual(dialog.previewRows(), 2, "the dialog renders two preview rows");
});

test("#3739: matches in different blocks render distinguishable preview rows", function () {
  var fx = boot(FIXTURE);
  var dialog = fx.dialog("cat", "tiger");
  var matches = fx.NS.search(dialog, fx.article);
  var rows = dialog.previewDetails();
  assert.strictEqual(matches.length, 2, "two matched spans");
  assert.strictEqual(rows.length, matches.length, "one preview row per matched span");
  assert.notStrictEqual(rows[0].location, rows[1].location,
    "the two rows must name different logical locations, both were <" + rows[0].location + ">");
  assert.ok(rows.some(function (row) { return row.location.indexOf("Table 1") >= 0; }),
    "the table match names its table/row/cell path");
  assert.ok(rows.some(function (row) { return row.location.indexOf("Paragraph") >= 0; }),
    "the body match names its paragraph");
  rows.forEach(function (row) {
    assert.strictEqual(row.change, "cat → tiger", "each row shows before → after text");
  });
});

test("#3739: Replace All writes 'tiger' once per logical paragraph", function () {
  var fx = boot(FIXTURE);
  var count = fx.NS.replaceAll(fx.dialog("cat", "tiger"));
  var cell = fx.article.querySelector("td");
  var paragraphs = fx.article.querySelectorAll("p");

  assert.strictEqual(count, 2, "Replace All reports two replacements");
  assert.strictEqual(cell.textContent, "tiger", "the cell reads exactly 'tiger'");
  assert.strictEqual(paragraphs.length, 2, "the table paragraph and the split paragraph");
  paragraphs.forEach(function (paragraph) {
    assert.strictEqual(paragraph.textContent, "tiger",
      "each paragraph reads exactly 'tiger', got <" + paragraph.textContent + ">");
  });
  assert.strictEqual(fx.article.textContent, "tigertiger", "the document text is 'tigertiger'");
  assert.strictEqual(fx.article.innerHTML.indexOf("tigerer"), -1, "no 'tigerer' may exist");
  assert.strictEqual(fx.article.innerHTML.indexOf("tiger<strong></strong>") >= 0 ||
    fx.article.innerHTML.indexOf("<strong></strong>") >= 0, true,
    "the split formatting node is preserved");
  assert.strictEqual(fx.statusText(), "Replaced 2 occurrences", "the count is reported");
  assert.strictEqual(fx.saves.length, 1, "Replace All saves once");
  assert.strictEqual(fx.saves[0].docId, "doc-3739", "the save belongs to the edited article");
});

test("#3739: a match never crosses two paragraphs inside a cell", function () {
  var fx = boot("<table><tbody><tr><td><p>ca</p><p>t</p></td></tr></tbody></table>");
  assert.strictEqual(fx.NS.findMatches("cat", {}).length, 0,
    "text in two paragraphs of one cell must not be joined");
  var before = fx.article.innerHTML;
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 0, "nothing is replaced");
  assert.strictEqual(fx.article.innerHTML, before, "the document is untouched");
});

test("#3739: a match never crosses direct cell text and a nested paragraph", function () {
  var fx = boot("<table><tbody><tr><td>ca<p>t</p></td></tr></tbody></table>");
  assert.strictEqual(fx.NS.findMatches("cat", {}).length, 0,
    "direct text and paragraph text must not be joined");
  var before = fx.article.innerHTML;
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 0, "nothing is replaced");
  assert.strictEqual(fx.article.innerHTML, before, "the document is untouched");
});

test("#3739: a protected widget breaks a text run", function () {
  var fx = boot("<p>c<img src=\"x\" alt=\"\">at</p>");
  assert.strictEqual(fx.NS.findMatches("cat", {}).length, 0,
    "text on both sides of an image must not be joined");
  var before = fx.article.innerHTML;
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 0, "nothing is replaced");
  assert.strictEqual(fx.article.innerHTML, before, "the document is untouched");
});

test("#3739: adjacent occurrences and empty-looking text stay separate", function () {
  var fx = boot("<p>catcat</p>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "two adjacent matches");
  assert.strictEqual(fx.article.textContent, "tigertiger", "both occurrences are replaced");
});

test("#3739: a shorter replacement keeps the other occurrences intact", function () {
  var fx = boot("<p>cat cat</p>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "x")), 2, "two matches");
  assert.strictEqual(fx.article.textContent, "x x", "the separator survives");
});

test("#3739: a longer replacement inside formatted runs does not duplicate", function () {
  var fx = boot("<p>c<strong>at</strong>s</p>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 1, "one split match");
  assert.strictEqual(fx.article.textContent, "tigers", "the trailing 's' survives once");
  assert.strictEqual(fx.article.innerHTML.indexOf("tigerer"), -1, "no duplication");
});

test("#3739: two formatted words in one paragraph both replace", function () {
  var fx = boot("<p>c<strong>at</strong> c<em>at</em></p>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "two matches");
  assert.strictEqual(fx.article.textContent, "tiger tiger", "both formatted words replaced");
});

test("#3739: a list inside a table cell replaces each item once", function () {
  var fx = boot("<table><tbody><tr><td><ul><li>cat</li><li>cat</li></ul></td></tr></tbody></table>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "two list items");
  var items = fx.article.querySelectorAll("li");
  assert.strictEqual(items.length, 2, "two list items remain");
  items.forEach(function (item) {
    assert.strictEqual(item.textContent, "tiger", "each item reads 'tiger'");
  });
});

test("#3739: a blockquote with formatted text replaces correctly", function () {
  var fx = boot("<blockquote><p>c<em>at</em></p></blockquote>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 1, "one match");
  assert.strictEqual(fx.article.textContent, "tiger", "the quote reads 'tiger'");
});

test("#3739: styling around the match is preserved", function () {
  var fx = boot("<p><em>cat</em> and <strong>cat</strong></p>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "two matches");
  assert.strictEqual(fx.article.innerHTML, "<p><em>tiger</em> and <strong>tiger</strong></p>",
    "the inline elements stay around the replaced text");
});

test("#3739: regex groups replace the whole match without corruption", function () {
  var fx = boot("<p>cat</p>");
  var count = fx.NS.replaceAll(fx.dialog("(c)(at)", "$2$1", { regex: true }));
  assert.strictEqual(count, 1, "the grouped pattern matches once");
  // The app's replace value is literal text; the whole match is replaced once.
  assert.strictEqual(fx.article.textContent, "$2$1", "the whole match was replaced, literally");
  assert.strictEqual(fx.article.innerHTML.indexOf("cat"), -1, "the old match is gone");
});

test("#3739: a zero-length pattern terminates and does not duplicate text", function () {
  var fx = boot("<p>cat</p>");
  var count = fx.NS.replaceAll(fx.dialog("x*", "-", { regex: true }));
  assert.ok(typeof count === "number" && count > 0 && count < 20,
    "zero-length matches terminate, got " + count);
  assert.strictEqual(fx.article.textContent.indexOf("cat"), -1,
    "the original text is not left duplicated");
});

test("#3739: text in separate cells is replaced once per cell", function () {
  var fx = boot("<table><tbody><tr><td>cat</td><td>cat</td></tr></tbody></table>");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "one match per cell");
  var cells = fx.article.querySelectorAll("td");
  assert.strictEqual(cells.length, 2, "two cells remain");
  cells.forEach(function (cell) {
    assert.strictEqual(cell.textContent, "tiger", "each cell reads 'tiger'");
  });
});

test("#3739: direct cell text and a nested paragraph each replace once", function () {
  var fx = boot("<table><tbody><tr><td>cat<p>cat</p></td></tr></tbody></table>");
  assert.strictEqual(fx.NS.findMatches("cat", {}).length, 2,
    "the cell's own text and its paragraph are two distinct ranges");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "each range replaces once");
  assert.strictEqual(fx.article.querySelector("td").textContent, "tigertiger",
    "the cell text reads 'tigertiger', got <" + fx.article.querySelector("td").textContent + ">");
  assert.strictEqual(fx.article.innerHTML.indexOf("tigerer"), -1, "no duplication");
});

test("#3739: nested list items each replace once", function () {
  var fx = boot("<ul><li>cat<ul><li>cat</li></ul></li></ul>");
  assert.strictEqual(fx.NS.findMatches("cat", {}).length, 2, "the outer and inner item are distinct");
  assert.strictEqual(fx.NS.replaceAll(fx.dialog("cat", "tiger")), 2, "each item replaces once");
  assert.strictEqual(fx.article.textContent, "tigertiger", "both items read 'tiger'");
});

test("#3739: one Undo restores the exact pre-replace markup", function () {
  var fx = boot(FIXTURE);
  var before = fx.article.innerHTML;
  fx.NS.replaceAll(fx.dialog("cat", "tiger"));
  assert.notStrictEqual(fx.article.innerHTML, before, "the replace changed the document");
  assert.strictEqual(fx.NS.undoReplace(), true, "one undo is available");
  assert.strictEqual(fx.article.innerHTML, before, "the exact pre-replace markup is restored");
  assert.strictEqual(fx.NS.undoReplace(), false, "there is exactly one undo step");
});

test("#3739: a save/reopen round trip keeps the replaced text", function () {
  var fx = boot(FIXTURE);
  fx.NS.replaceAll(fx.dialog("cat", "tiger"));
  var saved = fx.saves[fx.saves.length - 1];
  assert.strictEqual(saved.docId, "doc-3739", "the save names the article");
  var reopened = boot("<p>placeholder</p>");
  reopened.article.innerHTML = saved.html;
  assert.strictEqual(reopened.article.textContent, "tigertiger",
    "reopening the saved HTML shows the replaced text");
  assert.strictEqual(reopened.article.innerHTML.indexOf("tigerer"), -1,
    "the saved HTML has no duplication");
});

console.log("\n" + passed + " passed, " + failed + " failed");
if (failed > 0) process.exit(1);
