"use strict";

/* A normal language-tagged fence is code, not a live artifact.
 *
 * `chat-live-artifact.js` used to treat every fenced block with a language
 * (`match[2] !== ""`) as an artifact payload. A ```js answer was therefore
 * stripped from the bubble, leaving an empty <pre><code> with no
 * `.gb-code-copy` button. Only an explicit artifact language (svg/html and
 * variants, or a language-less fence whose body is an SVG) may be hijacked.
 *
 * Pinned here:
 *   1. a ```js block keeps its body, builds `.gb-code-copy` and copies exactly;
 *   2. a ```python block is ordinary code too;
 *   3. a language-less fence is not detected as an artifact unless its body is an SVG;
 *   4. a genuine ```svg / ```html / bare SVG / JSON envelope still converts.
 *
 * Run: node botui/tests/chat_live_artifact_detection.test.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.resolve(__dirname, "..");
const LIVE_SOURCE = path.join(ROOT, "ui", "suite", "chat", "chat-live-artifact.js");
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

function loadLiveModule() {
  const window = {};
  const drawn = [];
  window.GBLiveSvg = {
    render: function (state, block) {
      drawn.push(block);
      state.root = { outerHTML: block.body };
    },
  };
  const sandbox = {
    window: window,
    document: createDocument(),
    gbT: function (key, fallback) { return fallback || key; },
    console: console,
    setInterval: function () { return 1; },
    clearInterval: function () {},
    setTimeout: function () { return 0; },
    clearTimeout: function () {},
  };
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(LIVE_SOURCE, "utf8"), sandbox, {
    filename: "chat-live-artifact.js",
  });
  return { live: window.GBLiveArtifact, drawn: drawn };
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

function fenced(lang, source) {
  return "```" + lang + "\n" + source + "```";
}

const SOURCE = [
  'const x = "**raw**";',
  'const link = "[docs](https://example.com/a?b=1&c=2)";',
  'const html = "<tag>&amp;</tag>";',
  'const svg = \'<svg viewBox="0 0 10 10"><circle r="1"/></svg>\';',
  'const entities = "&quot; &amp; &lt; &gt; &#39;";',
  'const accent = "ação — café";',
  "function quoted() {",
  '  return "one  space";',
  "}",
  "",
].join("\n");

function checkCopy(pathLabel, content, expected) {
  const doc = createDocument();
  const writes = [];
  const ChatCodeUX = loadCodeUx(doc, {
    writeText: function (value) {
      writes.push(String(value));
      return Promise.resolve();
    },
  });

  const container = doc.createElement("div");
  container.innerHTML = marked.parse(content);
  ChatCodeUX.enhance(container);

  const body = container.querySelector("pre code.gb-code-body");
  check(!!body, pathLabel + ": enhance did not build the code body");
  check(
    body && body.textContent === expected,
    pathLabel + ": the code body changed the source",
    body ? JSON.stringify(body.textContent) : "no body",
  );

  const button = container.querySelector("pre .gb-code-copy");
  check(!!button, pathLabel + ": the copy button is missing");
  if (!button) return Promise.resolve();

  button.click();
  return Promise.resolve().then(function () {
    check(writes.length === 1, pathLabel + ": copy did not call writeText once", String(writes.length));
    check(
      writes[0] === expected,
      pathLabel + ": clipboard received a changed source",
      JSON.stringify(writes[0]) + " !== " + JSON.stringify(expected),
    );
  });
}

function checkOrdinaryCodeStaysCode() {
  const { live } = loadLiveModule();
  const jsContent = fenced("js", SOURCE);
  check(live.lastBlock(jsContent) === null, "a ```js fence was detected as an artifact");
  check(live.strip(jsContent) === jsContent, "a ```js fence was stripped from the answer");

  const pyContent = fenced("python", 'def greet():\n    return "**raw**"\n');
  check(live.lastBlock(pyContent) === null, "a ```python fence was detected as an artifact");
  check(live.strip(pyContent) === pyContent, "a ```python fence was stripped from the answer");

  const bareContent = fenced("", "const answer = 42;\n");
  check(live.lastBlock(bareContent) === null, "a language-less code fence was detected as an artifact");
  check(live.strip(bareContent) === bareContent, "a language-less code fence was stripped from the answer");

  const container = createDocument().createElement("div");
  live.render(container, jsContent);
  check(
    container.querySelector(".gb-live-artifact") === null,
    "render built a live artifact box for a ```js fence",
  );

  return Promise.all([
    checkCopy("```js", jsContent, SOURCE),
    checkCopy("```python", pyContent, 'def greet():\n    return "**raw**"\n'),
  ]);
}

function checkRealArtifactsStillConvert() {
  const { live, drawn } = loadLiveModule();

  const svgFence = fenced("svg", '<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>\n');
  const svgBlock = live.lastBlock(svgFence);
  check(!!svgBlock && svgBlock.lang === "svg", "a ```svg fence is no longer detected");
  check(!!svgBlock && svgBlock.body.indexOf("<svg") === 0, "the ```svg body was not captured");
  check(live.strip(svgFence) === "", "the ```svg fence was not removed from the answer");

  const svgContainer = createDocument().createElement("div");
  live.render(svgContainer, svgFence);
  check(
    svgContainer.querySelector(".gb-live-artifact") !== null,
    "a ```svg fence no longer builds the live artifact box",
  );
  check(drawn.length === 1 && drawn[0].lang === "svg", "the SVG renderer did not receive the drawing");

  const htmlFence = fenced("html", "<!doctype html><html><body>hi</body></html>\n");
  const htmlBlock = live.lastBlock(htmlFence);
  check(!!htmlBlock && htmlBlock.lang === "html", "a ```html fence is no longer detected");
  check(
    live.strip(htmlFence).indexOf("<html><body>hi</body></html>") < 0,
    "the ```html document was not removed from the answer",
  );

  const htmlContainer = createDocument().createElement("div");
  live.render(htmlContainer, htmlFence);
  const frame = htmlContainer.querySelector(".gb-live-artifact-frame");
  check(!!frame, "a ```html fence no longer builds the sandboxed frame");
  check(
    frame && frame.srcdoc === "<!doctype html><html><body>hi</body></html>",
    "the HTML artifact body did not reach the frame",
  );

  const languageLessSvg = fenced("", '<svg viewBox="0 0 10 10"><circle r="1"/></svg>\n');
  const languageLessBlock = live.lastBlock(languageLessSvg);
  check(
    !!languageLessBlock && languageLessBlock.lang === "svg",
    "a language-less SVG fence is no longer detected",
  );

  const bare = '<svg viewBox="0 0 10 10"><circle cx="5" cy="5" r="4"/></svg>';
  const bareBlock = live.lastBlock(bare);
  check(!!bareBlock && bareBlock.lang === "svg", "a bare SVG is no longer detected");
  check(live.strip(bare) === "", "a bare SVG was not removed from the answer");

  const envelope = JSON.stringify({ svg: bare });
  const envelopeBlock = live.lastBlock(envelope);
  check(!!envelopeBlock && envelopeBlock.lang === "svg", "a JSON artifact envelope is no longer detected");
  check(live.strip(envelope) === "", "a JSON artifact envelope was not removed from the answer");
}

checkOrdinaryCodeStaysCode().then(function () {
  checkRealArtifactsStillConvert();
  if (failed) {
    console.error("chat_live_artifact_detection: " + passed + " passed, " + failed + " failed");
    process.exit(1);
  }
  console.log("chat_live_artifact_detection: " + passed + " passed");
}, function (error) {
  console.error("chat_live_artifact_detection: unexpected error — " + (error && error.message || error));
  process.exit(1);
});
