"use strict";
// #4582 — offline checks that Telegram limits surface in the shared
// Campaigns/Social/Video publishing UI and the worker route handles Telegram
// queued receipts through the shared adapter contract.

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
  mediaKind: "video",
  idPrefix: "campaigns-publishing",
  capabilities: { providers: [{
    provider_id: "telegram", display_name: "Telegram",
    supports_text: true, supports_image: true, supports_video: true, supports_link: true,
    max_bytes: 52428800, max_caption_chars: 1024, max_text_chars: 4096,
    max_image_bytes: 10485760, max_video_bytes: 52428800, max_attachments: 1,
    requires_connection: true, auth_kind: "token", async_publish: false
  }] },
  connections: [{
    provider: "telegram", can_publish: true, reconnect_required: false,
    selected_target: "channel:-1001234567890",
    target: { channel_id: "-1001234567890" }
  }],
  selection: {}
});
assert(dest.includes("Telegram"), "Telegram destination rendered in Campaign Studio");
assert(dest.includes("1024 chars"), "Telegram caption limit rendered");
assert(dest.includes("50.0 MB"), "Telegram video size limit rendered");
assert(dest.includes("channel:-1001234567890"), "selected Telegram chat target rendered");
assert(/value="telegram"[^>]*checked/.test(dest), "connected Telegram selectable");

var receipts = pub.renderReceipts({
  t: t,
  receipts: [
    { id: "t-failed", destination: "telegram", status: "failed", attempts: 2,
      error: "telegram permission denied for the selected chat",
      idempotency_key: "telegram-key-1", remote_id: null, permalink: null },
    { id: "t-sent", destination: "telegram", status: "published", attempts: 1,
      remote_id: "42", permalink: "https://t.me/c/1234567890/42",
      idempotency_key: "telegram-key-2", error: null }
  ]
});
assert(receipts.includes("telegram permission denied"), "explicit Telegram error shown");
assert(receipts.includes('data-publishing-retry="t-failed"'), "retry offered for failed Telegram receipt");
assert(!receipts.includes('data-publishing-retry="t-sent"'), "sent Telegram sibling has no retry");
assert(receipts.includes("https://t.me/c/1234567890/42"), "Telegram permalink visible");

var worker = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing_worker.rs"), "utf8");
["TelegramCredentials::from_stored", "TelegramPublishAdapter::with_provider", "\"telegram\"",
 "process_due_entries", "append_receipt"].forEach(function (needle) {
  assert(worker.includes(needle), "worker missing " + needle);
});
var routes = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "routes.rs"), "utf8");
assert(routes.includes("/telegram/chats"), "Telegram chat discovery route mounted");
assert(routes.includes("/telegram/chat"), "Telegram selection route mounted");
var capability = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing", "capability.rs"), "utf8");
assert(capability.includes("\"telegram\""), "Telegram capability registered");
console.log("PASS issue_4582_publishing_surfaces_offline");
