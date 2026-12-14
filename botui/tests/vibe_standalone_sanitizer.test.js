"use strict";

/* Follow-up to #3627: every Vibe page that loads `vibe-helpers.js` must also
 * load the shared allowlist sanitizer first.
 *
 * The main Vibe partial loads `chat-sanitize.js` before the helpers, but the
 * specialist pages (deploy/db/members/metrics/graph/canvas) are first-class
 * desktop apps too and were loading the helpers on their own. `vibeSanitizeHtml`
 * fails closed without the sanitizer, yet a page that never loads it silently
 * degrades and is one missing fallback away from the original bug. These tests
 * pin the script order and the fail-closed helper.
 */

const fs = require("fs");
const path = require("path");

const UI = path.join(__dirname, "..", "ui", "suite");
const PAGES = [
  "vibe/deploy.html",
  "vibe/db.html",
  "vibe/members.html",
  "vibe/metrics.html",
  "vibe/graph.html",
  "vibe/canvas.html",
  "partials/vibe.html",
];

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

function read(relative) {
  return fs.readFileSync(path.join(UI, relative), "utf8");
}

function scriptIndex(html, src) {
  const escaped = src.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = new RegExp("<script[^>]+src=[\"'][^\"']*" + escaped).exec(html);
  return match ? match.index : -1;
}

for (const page of PAGES) {
  const html = read(page);
  const sanitizer = scriptIndex(html, "chat/chat-sanitize.js");
  const helpers = scriptIndex(html, "vibe/vibe-helpers.js");
  check(helpers !== -1, page + " loads vibe-helpers.js");
  check(sanitizer !== -1, page + " loads chat-sanitize.js");
  check(
    sanitizer !== -1 && helpers !== -1 && sanitizer < helpers,
    page + " loads chat-sanitize.js before vibe-helpers.js",
  );
  check(
    !/vibe-helpers\.js\?v=12/.test(html),
    page + " does not pin the pre-#3627 vibe-helpers.js?v=12 cache entry",
  );
}

const helpersSource = fs.readFileSync(
  path.join(UI, "vibe", "vibe-helpers.js"),
  "utf8",
);
check(
  /function vibeSanitizeHtml\s*\(/.test(helpersSource),
  "vibe-helpers.js defines the single sanitizer entry point",
);
check(
  /window\.GBSanitize\s*&&\s*typeof window\.GBSanitize\.html\s*===\s*["']function["']/.test(
    helpersSource,
  ),
  "vibe-helpers.js checks for GBSanitize before rendering",
);
check(
  /return esc\(html\);/.test(helpersSource),
  "vibe-helpers.js falls back to escaped text when GBSanitize is absent",
);

if (failed > 0) {
  console.error(failed + " test(s) failed, " + passed + " passed");
  process.exit(1);
}
console.log(passed + " test(s) passed");
