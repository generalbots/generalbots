/**
 * Shell overlay hit-testing guards — issues #3184 and #3190.
 * Run with: node botui/ui/suite/tests/webtest-shell-overlays.js
 *
 * Offline, read-only static audit of the SHIPPED desktop shell sources. It
 * pins the two invariants the bugs broke:
 *
 *  #3184  The guided-tour layers cover the viewport but are never a click
 *         target: `.gb-tour-layer` / `.gb-tour-prompt-layer` keep
 *         `pointer-events: none`, and only the card surfaces
 *         (`.gb-tour-callout`, `.gb-tour-prompt`) opt back in with `auto`.
 *         The dead `gb-tour-active` body-class toggle must not come back.
 *
 *  #3190  A hidden lock screen must not paint nor hit-test: the static
 *         stylesheet carries `#gb-lock-screen[hidden]{display:none;
 *         pointer-events:none}`, the node has no opacity/visibility
 *         transition, and `ensureStyles()` runs before the node is appended.
 *
 * A computed-style / elementFromPoint assertion still belongs to browser UAT;
 * this gate only stops the source from regressing.
 */
"use strict";

var fs = require("fs");
var path = require("path");

var ROOT = path.join(__dirname, "..");
var TOUR_CSS = path.join(ROOT, "css", "tour.css");
var CHROME_CSS = path.join(ROOT, "js", "chrome.css");
var LOCK_JS = path.join(ROOT, "js", "lock-screen.js");
var OVERLAY_JS = path.join(ROOT, "js", "tour", "02_overlay.js");

var passed = 0;
var failed = 0;

function check(condition, label) {
  if (condition) {
    passed++;
    console.log("PASS " + label);
  } else {
    failed++;
    console.error("FAIL " + label);
  }
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function withoutComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, "");
}

/** All declarations applied by rules whose selector list contains `selector`. */
function declarationsFor(css, selector) {
  var text = withoutComments(css);
  var out = [];
  var rule = /([^{}]+)\{([^{}]*)\}/g;
  var match = rule.exec(text);
  while (match) {
    var selectors = match[1].split(",").map(function (value) {
      return value.trim();
    });
    if (selectors.indexOf(selector) !== -1) out.push(match[2]);
    match = rule.exec(text);
  }
  return out.join(";").replace(/\s+/g, " ").toLowerCase();
}

function hasDeclaration(declarations, property, value) {
  var pattern = new RegExp("(?:^|;)\\s*" + property + "\\s*:\\s*" + value + "\\b");
  return pattern.test(declarations);
}

/* ── #3184 — guided-tour layers are click-through ────────────────────────── */

var tourCss = read(TOUR_CSS);

["gb-tour-layer", "gb-tour-prompt-layer"].forEach(function (name) {
  var declarations = declarationsFor(tourCss, "." + name);
  check(hasDeclaration(declarations, "pointer-events", "none"),
    "." + name + " keeps pointer-events: none");
});

[".gb-tour-callout", ".gb-tour-prompt"].forEach(function (selector) {
  var declarations = declarationsFor(tourCss, selector);
  check(hasDeclaration(declarations, "pointer-events", "auto"),
    selector + " is the only hit target (pointer-events: auto)");
});

var overlayJs = read(OVERLAY_JS);
check(overlayJs.indexOf("gb-tour-active") === -1,
  "02_overlay.js no longer toggles the unconsumed gb-tour-active class");

/* ── #3190 — hidden lock screen is not painted nor clickable ─────────────── */

var chromeCss = read(CHROME_CSS);
var hiddenGuard = declarationsFor(chromeCss, "#gb-lock-screen[hidden]");
check(hasDeclaration(hiddenGuard, "display", "none"),
  "#gb-lock-screen[hidden] sets display: none");
check(hasDeclaration(hiddenGuard, "pointer-events", "none"),
  "#gb-lock-screen[hidden] sets pointer-events: none");

var lockVisible = declarationsFor(chromeCss, ".gb-lock-screen");
check(hasDeclaration(lockVisible, "display", "flex"),
  ".gb-lock-screen still lays out when locked");
check(lockVisible.indexOf("transition") === -1,
  ".gb-lock-screen has no transition (an invisible overlay is still a hit area)");

var lockJs = read(LOCK_JS);
var stylesIndex = lockJs.indexOf("ensureStyles();");
var appendIndex = lockJs.indexOf("document.body.appendChild(overlay)");
check(stylesIndex !== -1 && appendIndex !== -1 && stylesIndex < appendIndex,
  "ensureStyles() runs before the lock node is appended (no first-paint race)");

console.log("");
console.log("shell overlays: " + passed + " passed, " + failed + " failed");
process.exit(failed === 0 ? 0 : 1);
