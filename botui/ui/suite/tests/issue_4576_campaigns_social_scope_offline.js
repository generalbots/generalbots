#!/usr/bin/env node
"use strict";
/* #4576 — Campaign Studio docs must not claim external providers it cannot publish to. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const docs = read("botbook/src/07-user-interface/apps/campaigns.md");
const ui = read("botui/ui/suite/campaigns/campaigns.html");
const backend = read("botserver/crates/botmarketing/src/publish.rs");
const socialRow = docs.match(/\| Social \|([^\n]+)\|/);
assert.ok(socialRow, "Campaigns Social channel row is documented");
assert.match(socialRow[1], /External social-platform publishing is not available/,
  "docs state that external Social publishing is unavailable");
assert.doesNotMatch(socialRow[1], /LinkedIn|Twitter|Facebook/,
  "docs do not claim unsupported platform publishing");
for (const channel of ["email", "whatsapp", "instagram"]) {
  assert.ok(ui.includes(`data-publish-channel="${channel}"`), `${channel} is offered in the publish UI`);
}
assert.match(backend, /vec!\["email"\.into\(\), "whatsapp"\.into\(\), "instagram"\.into\(\)\]/,
  "default multi-channel send agrees with current UI scope");
console.log("issue 4576 Campaigns external social scope: PASS");
