#!/usr/bin/env node
"use strict";
/* #4761 — rich HTML with a leading text node round-trips, plain text stays escaped, HTML is sanitized. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/paper/modules/01_paper_core.js"), "utf8");
const start = source.indexOf("        function contentLooksHtml(content) {");
const end = source.indexOf("\n\n        function currentTitle()", start);
assert.ok(start >= 0 && end > start, "Paper HTML detection/content helpers remain isolated");
const helper = source.slice(start, end) + "\nthis.contentLooksHtml = contentLooksHtml;this.paperContentHtml = paperContentHtml;this.safePaperHtml = safePaperHtml;";

let sanitizerCalls = 0;
const context = {
  window: {
    GBSanitize: {
      html(value) {
        sanitizerCalls += 1;
        return String(value)
          .replace(/<script[\s\S]*?<\/script>/gi, "")
          .replace(/\son\w+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)/gi, "");
      },
    },
  },
};
vm.runInNewContext(helper, context);

const rich = "Synthetic Heading 4761<div>Synthetic paragraph for <b>rich formatting</b> check 4761.</div>";
assert.equal(context.contentLooksHtml(rich), true, "leading bare text plus HTML tags is detected as HTML");
assert.equal(context.contentLooksHtml("<p>Hello <strong>world</strong></p>"), true);
assert.equal(context.contentLooksHtml("<br/>"), true);
assert.equal(context.contentLooksHtml("2 < 3 and 4 > 1"), false, "plain comparison text is not HTML");
assert.equal(context.contentLooksHtml("## Markdown"), false);
assert.equal(context.contentLooksHtml("&lt;b&gt;escaped&lt;/b&gt;"), false);

const rendered = context.paperContentHtml(rich);
assert.ok(rendered.includes("<div>") && rendered.includes("<b>rich formatting</b>"),
  "rich content keeps its markup instead of being escaped");
assert.ok(!rendered.includes("&lt;div") && !rendered.includes("&lt;b&gt;"),
  "rich content must not reload escaped");
assert.ok(sanitizerCalls >= 1, "stored HTML goes through GBSanitize");

const unsafe = context.paperContentHtml('<div onclick="evil()">safe<script>alert(1)</script><b>ok</b></div>');
assert.ok(!/script/i.test(unsafe), "scripts are removed by the sanitizer");
assert.ok(!/onclick/i.test(unsafe), "event handlers are removed by the sanitizer");
assert.ok(unsafe.includes("<b>ok</b>"), "safe formatting survives sanitization");

const plain = context.paperContentHtml("2 < 3 & 4 > 1");
assert.ok(plain.includes("2 &lt; 3 &amp; 4 &gt; 1"), "plain text is escaped");

const noSanitizer = vm.createContext({ window: {} });
vm.runInNewContext(helper, noSanitizer);
const fallback = noSanitizer.paperContentHtml(rich);
assert.ok(fallback.includes("&lt;div") && !fallback.includes("<div>"),
  "without GBSanitize raw stored markup is escaped, never injected");

assert.match(source, /return normalizePaperHtml\(value\);/,
  "HTML load path runs normalization");
assert.ok(source.includes('paragraph = document.createElement("p")'),
  "leading bare text is wrapped into a paragraph during normalization");
console.log("issue 4761 Paper rich content detection, sanitization and plain escaping: PASS");
