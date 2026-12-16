"use strict";

/*
 * #3596 — the workspace members panel has one owner for its toggle and each
 * member load is bound to the request that started it.
 *
 * Two defects are pinned here:
 *  - `nextSequence` used to advance the root counter without storing it on
 *    `parts`, so every response failed the `seq !== parts.requestSeq` check
 *    and the list stayed on "Loading members...".
 *  - both `workspace-inline.js` and `workspace-members.js` bound the same
 *    toggle, so one click opened and immediately closed the panel.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const INLINE = path.join(ROOT, "botui/ui/suite/workspace/workspace-inline.js");
const MEMBERS = path.join(ROOT, "botui/ui/suite/workspace/workspace-members.js");

let passed = 0;
let failed = 0;

function check(condition, label) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label);
  }
}

const document = createDocument();
document.readyState = "loading";
document.body.innerHTML =
  '<div class="workspace-app">' +
  '<aside class="members-panel collapsed" id="members-panel" aria-labelledby="members-panel-title">' +
  '<button class="panel-toggle" id="members-panel-toggle" type="button" aria-controls="members-panel-content" aria-expanded="false"></button>' +
  '<div class="panel-content" id="members-panel-content" inert aria-hidden="true">' +
  '<h3 id="members-panel-title" tabindex="-1">Members</h3>' +
  '<button class="panel-close" id="members-panel-close" type="button">Close</button>' +
  '<div class="members-list" id="members-list" aria-busy="false"></div>' +
  "</div></aside></div>";

const requests = [];
const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Number,
  Promise,
  Set,
};
sandbox.window = sandbox;
sandbox.matchMedia = () => ({ matches: false });
sandbox.fetch = (url) => {
  requests.push(url);
  return Promise.resolve({ status: 403, ok: false });
};
sandbox.gbT = (key, fallback) => fallback || key;

vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(INLINE, "utf8"), sandbox, { filename: "workspace-inline.js" });
vm.runInContext(fs.readFileSync(MEMBERS, "utf8"), sandbox, { filename: "workspace-members.js" });

document.dispatchEvent({ type: "DOMContentLoaded" });

(async function main() {
  const panel = document.getElementById("members-panel");
  const toggle = document.getElementById("members-panel-toggle");
  const content = document.getElementById("members-panel-content");
  const list = document.getElementById("members-list");

  check(panel.classList.contains("collapsed"), "the members panel starts collapsed");
  check(toggle.getAttribute("aria-expanded") === "false", "the toggle starts collapsed");

  // One click opens the panel exactly once; two bound handlers would net out.
  toggle.click();
  check(!panel.classList.contains("collapsed"), "one click expands the panel");
  check(toggle.getAttribute("aria-expanded") === "true", "one click updates aria-expanded");
  check(content.hasAttribute("inert") === false, "expanded contents leave the inert state");
  check(requests.length === 1, "expanding starts exactly one member load");

  // The response for the request that is still current must be rendered.
  await Promise.resolve();
  await Promise.resolve();
  check(!!list.querySelector('[data-state="restricted"]'),
    "the current member load is rendered instead of being dropped as stale");
  check(list.getAttribute("aria-busy") === "false", "the rendered list is no longer busy");

  toggle.click();
  check(panel.classList.contains("collapsed"), "a second click collapses the panel");
  check(toggle.getAttribute("aria-expanded") === "false", "a second click resets aria-expanded");
  check(content.hasAttribute("inert"), "collapsed contents return to inert");

  // The close control is bound once too and collapses without reloading.
  toggle.click();
  const beforeClose = requests.length;
  document.getElementById("members-panel-close").click();
  check(panel.classList.contains("collapsed"), "Close collapses the panel");
  check(requests.length === beforeClose, "closing does not start another load");

  console.log(passed + " passed, " + failed + " failed");
  if (failed) process.exitCode = 1;
})();
