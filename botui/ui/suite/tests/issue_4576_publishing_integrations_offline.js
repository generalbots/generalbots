#!/usr/bin/env node
"use strict";
/* #4576 — offline gate for the additional social/broadcast destinations wired
 * through Integrations: capability matrix, Vault-backed worker adapters,
 * shared outbox routes and Campaigns/Social/Video mounts. */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const root = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const workerDestinations = [
  "linkedin_organic", "threads", "bluesky", "telegram",
  "google_business_profile", "mastodon", "reddit", "discord"
];
const capability = read("botserver/crates/botintegrations/src/publishing/capability.rs");
const worker = read("botserver/crates/botintegrations/src/publishing_worker.rs");
const routes = read("botserver/crates/botintegrations/src/routes.rs");
const publishingRoutes = read("botserver/crates/botintegrations/src/publishing/routes.rs");
const catalog = read("botserver/src/apps/integration_catalog/providers/social_messaging.rs");
const integrationsUi = read("botui/ui/suite/integrations/modules/12_publishing.js");

const redditProvider = read("botserver/crates/botintegrations/src/providers/reddit.rs");
for (const id of workerDestinations) {
  assert.ok(
    capability.includes(`"${id}"`) || (id === "reddit" && /reddit_capability\(\)/.test(capability) && redditProvider.includes("reddit")),
    `capability matrix registers ${id}`);
  assert.ok(worker.includes(`"${id}"`), `worker dispatches ${id}`);
  assert.ok(catalog.includes(`"${id}"`), `Integrations catalog exposes ${id}`);
}
assert.match(worker, /load_provider_secret/, "worker loads credentials from Vault");
assert.match(worker, /find_active_by_provider/, "worker resolves the active tenant connection");
assert.match(worker, /append_receipt/, "worker records per-destination receipts");
assert.match(worker, /provider_errors/, "missing connection fails only its own destination");
assert.match(routes, /"\/api\/bots\/:bot_id\/publishing\/outbox\/process"/, "worker route mounted");
assert.match(routes, /"\/api\/apps\/integrations\/publishing\/capabilities"/, "capability route mounted");
assert.match(routes, /"\/api\/bots\/:bot_id\/publishing\/connections"/, "connections route mounted");
assert.match(routes, /"\/api\/bots\/:bot_id\/publishing\/outbox"/, "outbox route mounted");
assert.match(routes, /"\/api\/bots\/:bot_id\/publishing\/outbox\/:receipt_id\/retry"/, "retry route mounted");
assert.match(publishingRoutes, /find_by_idempotency|matches_idempotency/, "enqueue dedupes by source + destination + idempotency key");
assert.match(publishingRoutes, /only failed receipts can be retried/, "retry rejects published siblings");
assert.match(integrationsUi, /data-publishing-matrix/, "Integrations renders the capability matrix");
assert.match(integrationsUi, /data-publishing-disconnect/, "Integrations exposes connection actions");

for (const file of [
  "botui/ui/suite/campaigns/campaigns-publishing.js",
  "botui/ui/suite/social/social-publishing.js",
  "botui/ui/suite/video/modules/30_publishing.js"
]) {
  const source = read(file);
  assert.ok(/\bGBPublishing\b/.test(source), `${file} uses the shared publishing client`);
  assert.ok(/sourceKind/.test(source), `${file} declares a source kind`);
}
console.log("issue 4576 Integrations publishing destinations: PASS");
