"use strict";
// #4589 — offline checks for Discord publishing surfaces and the generic
// outbox process route that processes queued Discord receipts with explicit
// per-destination failures, never a silent fallback.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var suite = path.join(root, "botui", "ui", "suite");
var sandbox = { window: {}, console: console, document: { querySelector: function () { return null; } } };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-render.js"), "utf8"), sandbox, { filename: "publishing-render.js" });
var pub = sandbox.window.GBPublishingRender;
var t = pub.makeTranslator("campaigns-publishing");
var dest = pub.renderDestinations({
  t: t,
  mediaKind: "text",
  idPrefix: "campaigns-publishing",
  capabilities: { providers: [{
    provider_id: "discord", display_name: "Discord",
    supports_text: true, supports_image: true, supports_video: true, supports_link: true,
    max_bytes: 10485760, max_caption_chars: 2000, max_image_bytes: 10485760,
    max_video_bytes: 10485760, max_attachments: 1,
    requires_connection: true, auth_kind: "token", async_publish: false
  }] },
  connections: [{ provider: "discord", can_publish: true, reconnect_required: false,
    selected_target: "channel:222222222222222222", target: { channel_id: "222222222222222222" } }],
  selection: {}
});
assert(dest.includes("Discord"), "Discord destination rendered");
assert(dest.includes("2000 chars"), "Discord caption limit rendered");
assert(dest.includes("10.0 MB"), "Discord attachment limit rendered");
assert(dest.includes("channel:222222222222222222"), "selected channel target rendered");
assert(/value="discord"[^>]*checked/.test(dest), "connected Discord selectable");

var receipts = pub.renderReceipts({
  t: t,
  receipts: [
    { id: "d-failed", destination: "discord", status: "failed", attempts: 2,
      error: "discord permission denied for the selected channel",
      idempotency_key: "discord-key-1", remote_id: null, permalink: null },
    { id: "d-sent", destination: "discord", status: "published", attempts: 1,
      remote_id: "900000000000000099",
      permalink: "https://discord.com/channels/1/2/900000000000000099",
      idempotency_key: "discord-key-2", error: null }
  ]
});
assert(receipts.includes("discord permission denied"), "explicit Discord error shown");
assert(receipts.includes('data-publishing-retry="d-failed"'), "retry offered for failed Discord receipt");
assert(!receipts.includes('data-publishing-retry="d-sent"'), "sent Discord sibling has no retry");
assert(receipts.includes("discord-key-1") && receipts.includes("discord-key-2"), "idempotency keys visible per receipt");
assert(receipts.includes("https://discord.com/channels/1/2/900000000000000099"), "Discord permalink visible");

var worker = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing_worker.rs"), "utf8");
assert(worker.includes("connect {label} in Integrations before processing its publishing outbox"), "missing connection produces explicit error");
assert(worker.includes("provider_errors"), "per-provider connection errors stay scoped");
assert(worker.includes("outbox.fail"), "failed destinations are recorded explicitly");
var production = worker.split("#[cfg(test)]")[0];
assert(!production.includes("unwrap(") && !production.includes("expect(") && !production.includes("panic!("), "worker production code has no unwrap/expect/panic");

// Campaigns publishing integration is shared-client based and keeps legacy flow.
var campaignScript = fs.readFileSync(path.join(suite, "campaigns", "campaigns-publishing.js"), "utf8");
assert(campaignScript.includes("GBPublishing.create"), "campaigns uses shared publishing client");
assert(campaignScript.includes("studio.actions"), "campaigns keeps legacy openPublish hook");
["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"].forEach(function (locale) {
  var cat = fs.readFileSync(path.join(root, "botlib", "locales", locale, "campaigns-publishing.ftl"), "utf8");
  assert(cat.includes("campaigns-publishing-col-idempotency ="), locale + " missing campaign idempotency column");
  assert(cat.includes("campaigns-publishing-status-sent ="), locale + " missing campaign sent status");
});
console.log("PASS issue_4589_publishing_surfaces_offline");
