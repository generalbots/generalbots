"use strict";
// Exercise the shipped renderer without sending a consent decision.
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const assert = require("node:assert/strict");
const window = {};
const document = {
  readyState: "loading",
  addEventListener() {},
  createElement() {
    const nodes = {};
    return {
      setAttribute() {}, addEventListener() {},
      querySelector(selector) { return nodes[selector] ||= {}; },
    };
  },
};
const file = path.resolve(__dirname, "../chat/modules/40_consent_cards.js");
vm.runInNewContext(fs.readFileSync(file, "utf8"), { window, document, setTimeout() {} });
function choices(request) {
  const card = window.GBBuildConsentCard({ request_id: "test", ...request });
  return Array.from(card.innerHTML.matchAll(/data-decision="([^"]+)"/g), m => m[1]);
}
for (const req of [
  { action_class: "delete" },
  { detail: { action_class: "delete" } },
  { confirm_required: true },
  { detail: { confirm_required: true } },
  { action_class: "read", detail: { action_class: "delete" } },
]) {
  assert.deepEqual(choices(req), ["confirm", "cancel"], JSON.stringify(req));
}
assert.deepEqual(choices({ detail: { action_class: "read" } }),
  ["allow_once", "allow_run", "allow_workspace", "always", "deny"]);
console.log("#4344 consent choices: 6 passed");
