"use strict";

/* #3484 — offline checks for the safe SVG sanitiser, the bounded raster path
 * and the previews. The designer itself needs a browser; this test covers the
 * pure parts and the load order the page depends on. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var MAIL_DIR = path.resolve(__dirname, "..");
var failures = [];

function check(condition, message) {
  if (condition) {
    console.log("PASS: " + message);
  } else {
    failures.push(message);
    console.log("FAIL: " + message);
  }
}

function load(relative, sandbox) {
  var source = fs.readFileSync(path.join(MAIL_DIR, relative), "utf8");
  vm.runInNewContext(source, sandbox, { filename: relative });
  return sandbox.window;
}

function rejects(sanitize, source, message) {
  var rejected = false;
  try {
    sanitize(source);
  } catch (error) {
    rejected = /^signature-source-/.test(error.message);
  }
  check(rejected, message);
}

var sandbox = {
  window: {},
  console: console,
  Image: function () {},
  Promise: Promise,
  document: { createElement: function () { return { getContext: function () { return null; } }; } }
};
var vector = load("modules/08a_signature_vector.js", sandbox).GBSignatureVector;
check(!!vector && typeof vector.sanitize === "function", "GBSignatureVector is exposed");

var restricted = '<svg viewBox="0 0 320 80"><rect width="320" height="80" fill="#fff"/>' +
  '<text x="8" y="40">Ana &amp; Co</text></svg>';
var cleaned = vector.sanitize(restricted);
check(cleaned.indexOf("<svg") === 0 && cleaned.indexOf("Ana") !== -1,
  "a restricted vector keeps its drawing and text");
check(vector.dataUrl(cleaned).indexOf("data:image/svg+xml;charset=utf-8,") === 0,
  "the preview raster source is a data URL, never a public asset");

rejects(vector.sanitize, '<svg width="10" height="10"><script>x()</script></svg>',
  "scripting is refused");
rejects(vector.sanitize, '<svg width="10" height="10"><image href="https://tracker/x.png"/></svg>',
  "external resource loading is refused");
rejects(vector.sanitize, '<svg width="10" height="10"><rect onload="alert(1)"/></svg>',
  "event handlers are refused");
rejects(vector.sanitize, '<svg width="99999" height="10"></svg>',
  "an excessive width attribute is refused");
rejects(vector.sanitize, '<svg viewBox="0 0 99999 10"></svg>',
  "an excessive viewBox is refused");

var preview = load("modules/08b_signature_preview.js", sandbox).GBSignaturePreview;
check(!!preview && typeof preview.card === "function" && typeof preview.plain === "function",
  "GBSignaturePreview exposes card and plain text");

var design = {
  layout: "stacked",
  accent: "#1f2937",
  background: "#ffffff",
  logo_alt: "Ana & Co",
  name: "<Ana>",
  role: "Operations",
  email: "ana@example.com",
  phone: "+00",
  links: [{ label: "Site", href: "https://example.com" }]
};
var card = preview.card(design, "data:image/svg+xml,x");
check(card.indexOf("&lt;Ana&gt;") !== -1 && card.indexOf("<Ana>") === -1,
  "the card preview escapes text");
check(card.indexOf('alt="Ana &amp; Co"') !== -1,
  "the card preview carries the logo description as alt text");
check(card.indexOf("is-stacked") !== -1, "the card preview honours the layout");

var plain = preview.plain(design);
check(plain.indexOf("Site &lt;https://example.com&gt;") !== -1,
  "the plain-text preview keeps a usable link alternative");

var designer = fs.readFileSync(path.join(MAIL_DIR, "modules/08_signatures.js"), "utf8");
check(designer.indexOf("buildDesign(true, false)") !== -1
  && designer.indexOf("buildDesign(false, true)") !== -1,
  "placeholders exist only in the preview path");
check(designer.indexOf("data-gb-signature") !== -1,
  "insertion marks the signature so a reply or draft reopen replaces it");

var mail = fs.readFileSync(path.join(MAIL_DIR, "mail.html"), "utf8");
var order = ["08a_signature_vector.js", "08b_signature_preview.js", "08_signatures.js"];
var positions = order.map(function (name) { return mail.indexOf(name); });
check(positions.every(function (position) { return position >= 0; }),
  "mail.html loads the vector, preview and designer modules");
check(positions[0] < positions[1] && positions[1] < positions[2],
  "the vector and preview load before the designer");

if (failures.length) {
  console.log("FAILED: " + failures.length);
  process.exit(1);
}
console.log("PASS: #3484 signature design offline checks");
