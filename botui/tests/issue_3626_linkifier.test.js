"use strict";

/* #3626 — chat markdown linkifier must stay attribute-safe after GBSanitize.
 *
 * The sanitizer runs before renderInlineMarkdown, so the anchor this helper
 * builds is never sanitized again. A quote in the link URL used to escape the
 * `href` attribute and add an event handler. These tests pin the fail-closed
 * behaviour: hostile URLs stay as plain text, valid ones are attribute-escaped.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SOURCE = path.join(__dirname, "..", "ui", "suite", "chat", "chat-render.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label);
  }
}

function loadRenderer() {
  const sandbox = { window: {}, console: console, URL: URL };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(SOURCE, "utf8"), sandbox, {
    filename: "chat-render.js",
  });
  return sandbox;
}

const render = loadRenderer();

[
  // Attribute-injection payloads from the issue: the quote must never reach
  // the generated `<a href="...">`.
  '[x](https://a/"onmouseover="alert(1))',
  '[x](https://a/"onmouseover=alert(1))',
  '[x](https://a/"onfocus="alert(1))',
  '[x](https://a/"><img src=x onerror=alert(1)>)',
  // Characters that break an attribute or get normalised by browsers.
  "[x](https://a/<script>)",
  "[x](https://a/\\evil.example)",
  '[x](https://a/&quot;onmouseover=&quot;alert(1))',
  "[x](https://a/&#34;onmouseover=alert(1))",
].forEach(function (payload) {
  const out = render.renderInlineMarkdown(payload);
  check(out === payload, "hostile payload was rewritten: " + payload + " => " + out);
  check(out.indexOf("<a ") === -1, "hostile payload became a link: " + payload + " => " + out);
});

// A safe link still renders, and `&` in the query is escaped for the attribute.
const safe = render.renderInlineMarkdown("[docs](https://example.com/a?b=1&c=2)");
check(safe === '<a href="https://example.com/a?b=1&amp;c=2" target="_blank" rel="noopener noreferrer">docs</a>',
  "safe link did not render correctly: " + safe);

// The sanitized text can already carry `&amp;`; it must be encoded once, not twice.
const encoded = render.renderInlineMarkdown("[docs](https://example.com/a?b=1&amp;c=2)");
check(encoded === '<a href="https://example.com/a?b=1&amp;c=2" target="_blank" rel="noopener noreferrer">docs</a>',
  "entity-encoded link was double-encoded: " + encoded);

// Non-http schemes are not linkified at all.
["[x](javascript:alert(1))", "[x](data:text/html,<script>alert(1)</script>)"].forEach(function (payload) {
  const out = render.renderInlineMarkdown(payload);
  check(out.indexOf("<a ") === -1, "non-http scheme was linkified: " + payload);
});

// Bold markup is unchanged.
check(
  render.renderInlineMarkdown("**bold**") === "<strong>bold</strong>",
  "bold markup regressed",
);

// The helper itself rejects every attribute-breaking character.
["https://a/\"x", "https://a/<x>", "https://a/ x", "https://a/\\x", "javascript:alert(1)"].forEach(function (url) {
  check(render.safeChatLinkUrl(url) === "", "unsafe URL accepted: " + url);
});
check(render.safeChatLinkUrl("https://example.com/a?b=1&c=2") === "https://example.com/a?b=1&c=2",
  "normal URL was rejected");
check(render.safeChatLinkUrl("http://example.com") === "http://example.com",
  "http URL was rejected");

if (failed) {
  console.error("issue_3626_linkifier: " + passed + " passed, " + failed + " failed");
  process.exit(1);
}
console.log("issue_3626_linkifier: " + passed + " passed");
