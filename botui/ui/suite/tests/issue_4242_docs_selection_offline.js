#!/usr/bin/env node
"use strict";

/*
 * #4242 — Docs Word-like selection ladder offline regression.
 *
 * Runs the shipped selection helpers from docs/modules/01_state.js against a
 * lightweight DOM tree and checks word, block, page and full-document spans,
 * plus the shipped bindings for double/triple click, progressive Ctrl/Cmd+A
 * and inline command selection/focus preservation.
 *
 * Run: node botui/ui/suite/tests/issue_4242_docs_selection_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function runState() {
  const source = read("botui/ui/suite/docs/modules/01_state.js");
  const context = vm.createContext({
    window: {},
    document: { querySelector() { return null; }, querySelectorAll() { return []; } },
    console,
    Math,
    Number,
    String,
    Array,
    Object,
    RegExp,
    isNaN,
    parseInt,
  });
  vm.runInContext(source, context);
  return context;
}

function textNode(value, parent) {
  return { nodeType: 3, nodeValue: value, childNodes: [], textContent: value, parentNode: parent };
}

function element(tag, text, attrs) {
  const node = {
    nodeType: 1,
    tagName: tag.toUpperCase(),
    className: (attrs && attrs.className) || "",
    attributes: (attrs && attrs.attributes) || {},
    childNodes: [],
    parentNode: null,
    getAttribute(name) { return this.attributes[name] == null ? null : this.attributes[name]; },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name); },
    contains(target) {
      for (let n = target; n; n = n.parentNode) if (n === this) return true;
      return false;
    },
  };
  const child = textNode(text, node);
  node.childNodes = [child];
  Object.defineProperty(node, "textContent", { get() { return this.childNodes.map((c) => c.textContent || "").join(""); } });
  return node;
}

function articleOf(children) {
  const article = { nodeType: 1, tagName: "ARTICLE", childNodes: children, parentNode: null };
  article.children = children;
  article.textContent = children.map((c) => c.textContent || "").join("");
  article.contains = function (target) {
    for (let n = target; n; n = n.parentNode) if (n === this) return true;
    return false;
  };
  article.getAttribute = () => null;
  children.forEach((child) => { child.parentNode = article; });
  return article;
}

const ctx = runState();
function sameSpan(actual, start, end, message) {
  assert.strictEqual(actual.start, start, message + " start");
  assert.strictEqual(actual.end, end, message + " end");
}
const p1Text = "Alpha beta gamma delta epsilon.";
const p2Text = "Second paragraph line here.";
const p1 = element("p", p1Text);
const p2 = element("p", p2Text);
const ul = element("ul", "");
const li = element("li", "List item one");
li.parentNode = ul;
ul.childNodes = [li];
ul.children = [li];
const table = element("table", "");
const tr = element("tr", "");
const td = element("td", "Cell alpha");
td.parentNode = tr;
tr.childNodes = [td];
tr.children = [td];
tr.parentNode = table;
table.childNodes = [tr];
table.children = [tr];
const article = articleOf([p1, p2, ul, table]);
const pageBreak = element("div", "", { className: "docs-page-break" });
const p3 = element("p", "Third page line.");
const paged = articleOf([p1, pageBreak, p2, p3]);

// Word bounds across word, punctuation, non-Latin and collapsed caret cases.
sameSpan(ctx.docsWordBounds(p1Text, 7), 6, 10, "selects beta");
sameSpan(ctx.docsWordBounds(p1Text, 6), 6, 10, "word start");
sameSpan(ctx.docsWordBounds(p1Text, 10), 6, 10, "word end");
sameSpan(ctx.docsWordBounds("Alpha, beta", 5), 0, 5, "punctuation boundary");
sameSpan(ctx.docsWordBounds("你好 世界", 1), 0, 2, "CJK word");

// Double-click/word span, triple-click/block span and progressive ladder stages.
sameSpan(ctx.docsWordSpan(article, 7), 6, 10, "span");
sameSpan(ctx.docsBlockSpan(article, 7), 0, p1Text.length, "span");
sameSpan(ctx.docsLadderStageRange(article, 1, 7), 6, 10, "stage 1 word");
sameSpan(ctx.docsLadderStageRange(article, 2, 7), 0, p1Text.length, "stage 2 paragraph");
sameSpan(ctx.docsLadderStageRange(article, 3, 7), 0, p1Text.length, "stage 3 page/block");
sameSpan(ctx.docsLadderStageRange(article, 4, 7), 0, article.textContent.length, "stage 4 whole document");

// Explicit page breaks divide pages for stage 3 while stage 4 stays whole.
const p3Offset = p1Text.length + p2Text.length;
sameSpan(ctx.docsPageSpanExact(paged, 7), 0, p1Text.length, "first page block");
sameSpan(ctx.docsPageSpanExact(paged, p3Offset + 2), p1Text.length, paged.textContent.length, "second page block");
sameSpan(ctx.docsLadderStageRange(paged, 4, 7), 0, paged.textContent.length, "span");

// Lists and tables resolve their own block instead of corrupting surrounding text.
const ulOffset = p1Text.length + p2Text.length;
sameSpan(ctx.docsBlockSpan(article, ulOffset + 2), ulOffset, ulOffset + "List item one".length, "span");
const tableOffset = ulOffset + "List item one".length;
sameSpan(ctx.docsBlockSpan(article, tableOffset + 2), tableOffset, tableOffset + "Cell alpha".length, "span");

// Source bindings: double/triple click, progressive Ctrl/Cmd+A and selection restore.
const editor = read("botui/ui/suite/docs/modules/03_editor.js");
assert.match(editor, /addEventListener\("dblclick", function \(event\) \{ docsSelectWordAtSelection\(article, event\); \}\);/);
assert.match(editor, /event\.detail >= 3\) docsSelectBlockAtSelection\(article, event\)/);
assert.match(editor, /function docsProgressiveSelectAll\(article, event\)/);
assert.match(editor, /state\.stage >= 4 \? 4 : state\.stage \+ 1/);
assert.match(editor, /docsApplyRangeOffsets\(article, span\.start, span\.end, backward\)/);
assert.match(editor, /\(key === "a" \|\| event\.code === "KeyA"\)/);
assert.match(editor, /var mod = event\.ctrlKey \|\| event\.metaKey;/);

const format = read("botui/ui/suite/docs/modules/04_ui_b_format.js");
assert.match(format, /docsSavedSelection\(article\)/, "formatting remembers selection");
assert.match(format, /docsRestoreSelection\(article, saved, false\)/, "formatting restores selection");
assert.match(format, /article\.focus\(\)/, "formatting returns focus to editor");
assert.match(format, /docsRememberSelection\(article\)/, "formatting updates saved selection");

const inline = read("botui/ui/suite/docs/modules/04e_inline_commands.js");
assert.match(inline, /var MENU_ID = "docs-selection-menu"/);
assert.match(inline, /function remember\(root\)/);
assert.match(inline, /function restore\(root, saved, focus\)/);
assert.match(inline, /"h1"/);
assert.match(inline, /"quote"/);
assert.match(inline, /"link"/);

const docsHtml = read("botui/ui/suite/docs/docs.html");
assert.ok(docsHtml.indexOf("/suite/js/gb-shared_a.js") > 0 && docsHtml.indexOf("/suite/js/gb-shared_b.js") > 0, "shared formatter scripts load");
assert.ok(docsHtml.indexOf("/suite/js/gb-shared_b.js") < docsHtml.indexOf("/suite/docs/modules/03_editor.js"), "shared formatter loads before editor");
assert.match(docsHtml, /aria-keyshortcuts="Control\+B"/);
assert.match(docsHtml, /aria-keyshortcuts="Control\+Shift\+8"/);
assert.match(docsHtml, /docs\/modules\/04e_inline_commands\.js/);

console.log("issue 4242 Docs selection and inline command contracts: PASS");
