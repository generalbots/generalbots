"use strict";

/* #3858 — Chat "Copy code" must return the exact fenced source.
 *
 * The chat renderer runs prose transforms on HTML that `marked` already
 * parsed. A literal `**raw**` inside a quoted string used to become a
 * `<strong>` element, so the block no longer held the source and copying it
 * silently dropped the asterisks. The fix parks `<pre>`/`<code>` subtrees
 * while prose transforms run and copies the source captured before the code
 * block was highlighted. This pins:
 *   1. code/pre survive the inline emphasis and linkifier passes byte for byte;
 *   2. prose emphasis outside a code block still works;
 *   3. the copy handler writes the parsed source, not re-serialised DOM text,
 *      so quotes, entity-looking text, accents and a trailing newline survive;
 *   4. each of several code blocks copies its own source.
 *
 * Run: node botui/tests/issue_3858_code_copy.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "..");
const RENDER_SOURCE = path.join(ROOT, "ui", "suite", "chat", "chat-render.js");
const CODE_UX_SOURCE = path.join(ROOT, "ui", "suite", "chat", "chat-code-ux.js");
const MARKED_SOURCE = path.join(ROOT, "ui", "suite", "js", "vendor", "marked.min.js");

const marked = require(MARKED_SOURCE);

let passed = 0;
let failed = 0;

function check(condition, label, detail) {
  if (condition) {
    passed += 1;
    return;
  }
  failed += 1;
  console.error("FAIL " + label + (detail ? " — " + detail : ""));
}

function loadRenderer() {
  const sandbox = { window: {}, console: console, URL: URL };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(RENDER_SOURCE, "utf8"), sandbox, {
    filename: "chat-render.js",
  });
  return sandbox;
}

function loadCodeUx(doc, clipboard) {
  const sandbox = {
    window: {},
    document: doc,
    navigator: { clipboard: clipboard },
    console: console,
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
  };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(CODE_UX_SOURCE, "utf8"), sandbox, {
    filename: "chat-code-ux.js",
  });
  return sandbox.window.ChatCodeUX;
}

function fencedHtml(source, lang) {
  return marked.parse("```" + (lang || "js") + "\n" + source + "```");
}

/* A source body with every shape the issue calls out: markdown emphasis
 * markers inside a quoted literal, a literal markdown link, angle brackets,
 * already-encoded entities (which must stay encoded), accents, indentation
 * and a trailing newline. */
const SOURCE = [
  'const x="**raw**";',
  'const link="[docs](https://example.com/a?b=1&c=2)";',
  'const html="<tag>&amp;</tag>";',
  'const entities="&quot; &amp; &lt; &gt; &#39;";',
  'const accent="ação — café";',
  "function quoted() {",
  '  return "one  space";',
  "}",
  "",
].join("\n");

function checkRenderingPreservesCode() {
  const render = loadRenderer();
  const html = fencedHtml(SOURCE);
  const before = html.match(/<pre\b[\s\S]*?<\/pre>/i);
  check(!!before, "fixture did not produce a fenced code block");

  const after = render.renderInlineMarkdown(html);
  const afterCode = String(after).match(/<pre\b[\s\S]*?<\/pre>/i);
  check(!!afterCode, "code block disappeared from rendered HTML");
  check(
    afterCode && before && afterCode[0] === before[0],
    "renderInlineMarkdown rewrote the code block",
    afterCode && before ? afterCode[0] : String(after),
  );

  // Parse the rendered HTML the way the browser does: textContent must be the
  // original fenced body, with the literal `**raw**` and one-time entity decode.
  const doc = createDocument();
  const container = doc.createElement("div");
  container.innerHTML = after;
  const code = container.querySelector("pre code");
  check(!!code, "rendered HTML lost its <code> element");
  check(
    code && code.textContent === SOURCE,
    "code.textContent changed the source",
    code ? JSON.stringify(code.textContent) : "no code",
  );

  // Prose transforms still apply outside a code block.
  const prose = render.renderInlineMarkdown("**bold** and [docs](https://example.com/a?b=1&c=2)");
  check(prose.indexOf("<strong>bold</strong>") !== -1, "prose emphasis regressed", prose);
  check(prose.indexOf('href="https://example.com/a?b=1&amp;c=2"') !== -1, "prose link regressed", prose);

  // Inline code is protected too.
  const inline = render.renderInlineMarkdown("Use <code>**literal**</code> and **bold**");
  check(inline === "Use <code>**literal**</code> and <strong>bold</strong>",
    "inline <code> was not protected", inline);
}

function checkCopyExact() {
  const doc = createDocument();
  const writes = [];
  const clipboard = {
    writeText: function (value) {
      writes.push(String(value));
      return Promise.resolve();
    },
  };
  const ChatCodeUX = loadCodeUx(doc, clipboard);

  const container = doc.createElement("div");
  container.innerHTML = loadRenderer().renderInlineMarkdown(fencedHtml(SOURCE));
  const sourceNode = container.querySelector("pre code");
  check(!!sourceNode, "copy fixture lost its source node");
  const expected = sourceNode ? sourceNode.textContent : "";

  ChatCodeUX.enhance(container);

  const body = container.querySelector("pre code.gb-code-body");
  check(!!body, "enhance did not build the code body");
  check(
    body && body.textContent === expected,
    "highlighted code body changed the source",
    body ? JSON.stringify(body.textContent) : "no body",
  );

  const button = container.querySelector("pre .gb-code-copy");
  check(!!button, "enhance did not build the copy button");
  if (!button) return;

  button.click();
  return Promise.resolve().then(function () {
    check(writes.length === 1, "copy did not call writeText exactly once", String(writes.length));
    check(
      writes[0] === expected,
      "clipboard received a changed source",
      JSON.stringify(writes[0]) + " !== " + JSON.stringify(expected),
    );
    check(
      writes[0] === SOURCE,
      "clipboard did not match the original fenced body",
      JSON.stringify(writes[0]),
    );
    // Entity-looking text stayed literal, it was not decoded on the way out.
    check(
      writes[0].indexOf('"&quot; &amp; &lt; &gt; &#39;"') !== -1,
      "copy decoded entity-looking source",
      JSON.stringify(writes[0]),
    );
  });
}

function checkCopyDoesNotReReadRenderedText() {
  const doc = createDocument();
  const writes = [];
  const ChatCodeUX = loadCodeUx(doc, {
    writeText: function (value) {
      writes.push(String(value));
      return Promise.resolve();
    },
  });

  const container = doc.createElement("div");
  container.innerHTML = loadRenderer().renderInlineMarkdown(fencedHtml(SOURCE));
  const expected = container.querySelector("pre code").textContent;

  ChatCodeUX.enhance(container);

  // The clipboard contract is the source captured from the block, not whatever
  // a later DOM pass leaves in the highlighted body.
  const body = container.querySelector("pre code.gb-code-body");
  if (!body) {
    check(false, "tamper fixture lost its code body");
    return Promise.resolve();
  }
  body.textContent = "mutated after enhance";
  container.querySelector("pre .gb-code-copy").click();

  return Promise.resolve().then(function () {
    check(
      writes.length === 1 && writes[0] === expected,
      "copy re-read the live DOM instead of the captured source",
      JSON.stringify(writes[0]) + " !== " + JSON.stringify(expected),
    );
  });
}

function checkMultipleBlocksKeepOwnSource() {
  const doc = createDocument();
  const writes = [];
  const ChatCodeUX = loadCodeUx(doc, {
    writeText: function (value) {
      writes.push(String(value));
      return Promise.resolve();
    },
  });

  const first = 'const first = "**one**";\n';
  const second = 'const second = "**two**";\n';
  const container = doc.createElement("div");
  container.innerHTML =
    loadRenderer().renderInlineMarkdown(fencedHtml(first) + fencedHtml(second));

  const codes = container.querySelectorAll("pre code");
  check(codes.length === 2, "fixture did not build two code blocks", String(codes.length));
  const expected = codes.map(function (code) { return code.textContent; });

  ChatCodeUX.enhance(container);

  const buttons = container.querySelectorAll("pre .gb-code-copy");
  check(buttons.length === 2, "enhance did not build two copy buttons", String(buttons.length));
  if (buttons.length !== 2) return;

  buttons[1].click();
  return Promise.resolve().then(function () {
    check(
      writes.length === 1 && writes[0] === expected[1],
      "the second block copied another block's source",
      JSON.stringify(writes[0]) + " !== " + JSON.stringify(expected[1]),
    );
  });
}

checkRenderingPreservesCode();
const pending = [
  checkCopyExact(),
  checkCopyDoesNotReReadRenderedText(),
  checkMultipleBlocksKeepOwnSource(),
];

Promise.all(pending).then(function () {
  if (failed) {
    console.error("issue_3858_code_copy: " + passed + " passed, " + failed + " failed");
    process.exit(1);
  }
  console.log("issue_3858_code_copy: " + passed + " passed");
}, function (error) {
  console.error("issue_3858_code_copy: unexpected error — " + (error && error.message || error));
  process.exit(1);
});
