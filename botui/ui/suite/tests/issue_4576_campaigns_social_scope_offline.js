#!/usr/bin/env node
"use strict";
/* #4576 — Campaign Studio documents its recipient-list channels and the
 * shared external publishing panel without claiming unsupported destinations. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const ui = read("botui/ui/suite/campaigns/campaigns.html");
const backend = read("botserver/crates/botmarketing/src/publish.rs");
const docs = read("botbook/src/07-user-interface/apps/campaigns.md");
const socialRow = docs.match(/\| Social \|([^\n]+)\|/);
assert.ok(socialRow, "Campaigns Social channel row is documented");
assert.match(socialRow[1], /Publish to destinations/,
  "docs point Social to the shared publishing panel");
assert.doesNotMatch(socialRow[1], /not available from Campaigns/,
  "docs no longer claim external publishing is unavailable");
assert.match(docs, /### Publishing destinations/,
  "Campaigns BotBook documents the shared destination panel");
assert.match(docs, /Implemented destinations are LinkedIn Organic, Threads, Bluesky, Telegram,\s+Google Business Profile, Mastodon, Reddit and Discord/,
  "BotBook lists the implemented worker destinations");
assert.match(docs, /Pinterest and the other declared-only capability rows do\s+not have a shared publishing worker adapter yet/,
  "BotBook states the honest declared-only limitation");
assert.match(docs, /WhatsApp Channels is unsupported/,
  "unsupported providers are not advertised as destinations");
for (const channel of ["email", "whatsapp", "instagram"]) {
  assert.ok(ui.includes(`data-publish-channel="${channel}"`), `${channel} is offered in the publish UI`);
}
assert.ok(ui.includes("campaigns-publishing.js"), "Campaigns mounts the shared publishing panel");
assert.match(ui, /id="studio-publish-dialog"[^>]*role="dialog"[^>]*aria-modal="true"[^>]*aria-labelledby="studio-publish-title"/,
  "Campaigns publish modal exposes an accessible dialog name");
assert.match(ui, /<h2 id="studio-publish-title"[^>]*>[^<]*<span data-icon="rocket" aria-hidden="true"><\/span>/,
  "dialog title is stable and decorative icon is hidden from assistive technology");
assert.match(backend, /vec!\["email"\.into\(\), "whatsapp"\.into\(\), "instagram"\.into\(\)\]/,
  "default recipient-list send agrees with the current list channels");
console.log("issue 4576 Campaigns external social scope: PASS");
