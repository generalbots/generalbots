"use strict";
// #4581 — offline checks that Bluesky destination limits surface in the
// shared Campaigns/Social/Video publishing UI and the worker route handles
// Bluesky queued receipts through the shared adapter contract.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var suite = path.join(root, "botui", "ui", "suite");
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var BOT = "11111111-1111-4111-8111-111111111111";

var sandbox = { window: {}, console: console, document: { querySelector: function () { return null; } } };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-render.js"), "utf8"), sandbox, { filename: "publishing-render.js" });
var pub = sandbox.window.GBPublishingRender;
var t = pub.makeTranslator("video-publishing");
var html = pub.renderDestinations({
  t: t,
  mediaKind: "video",
  idPrefix: "video-publishing",
  capabilities: { providers: [{
    provider_id: "bluesky", display_name: "Bluesky",
    supports_text: true, supports_image: true, supports_video: true, supports_link: true,
    max_bytes: 300000000, max_caption_chars: 300, max_image_bytes: 1000000,
    max_video_bytes: 300000000, max_video_duration_secs: 180,
    requires_connection: true, auth_kind: "protocol", async_publish: true
  }] },
  connections: [],
  selection: {}
});
assert(html.includes("Bluesky"), "Bluesky row rendered in Video review");
assert(html.includes("300 chars"), "Bluesky caption limit rendered");
assert(html.includes("up to 180s"), "Bluesky video duration limit rendered");
assert(html.includes("286.1 MB"), "Bluesky video size limit rendered");
assert(/value="bluesky"[^>]*disabled/.test(html), "unconnected Bluesky is disabled until connected");

// Worker route is provider-aware: Discord, Bluesky and deterministic doubles
// are all wired through the shared adapter/outbox worker.
var worker = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing_worker.rs"), "utf8");
["process_publishing_outbox", "\"bluesky\"", "\"discord\"", "\"deterministic\"",
 "BlueskyCredentials::from_envelope", "BlueskyPublishAdapter::new", "RestAtpTransport",
 "DiscordCredentials::from_stored", "DiscordPublishAdapter::with_provider",
 "DeterministicPublishAdapter::new", "process_due_entries", "append_receipt"
].forEach(function (needle) {
  assert(worker.includes(needle), "worker missing " + needle);
});
assert(!worker.includes("process_discord_outbox"), "worker route is no longer Discord-only");
var routes = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "routes.rs"), "utf8");
assert(routes.includes('"/api/bots/:bot_id/publishing/outbox/process"'), "process route mounted");
assert(routes.includes("process_publishing_outbox"), "process route points at provider-aware handler");

// Surface adapters use the shared client and video review exposes the publish action.
var videoModule = fs.readFileSync(path.join(suite, "video", "modules", "10_image_to_video.js"), "utf8");
assert(videoModule.includes("gb:video-publish-ready"), "video review emits publish-ready event");
assert(videoModule.includes("video-publishing-review-clip"), "completed clip offers publish control");
var videoPublishing = fs.readFileSync(path.join(suite, "video", "modules", "30_publishing.js"), "utf8");
assert(videoPublishing.includes("GBPublishing.create"), "video review mounts shared publishing client");
assert(videoPublishing.includes("sourceKind: \"video_asset\""), "video review uses video_asset source kind");

// Bluesky-specific locale strings exist across all ten catalogs.
locales.forEach(function (locale) {
  ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
  var video = fs.readFileSync(path.join(root, "botlib", "locales", locale, "video.ftl"), "utf8");
  assert(video.includes("video-publishing-review-clip ="), locale + " missing video publish clip label");
  assert(video.includes("video-publishing-limits-video-duration ="), locale + " missing video duration limit label");
  var social = fs.readFileSync(path.join(root, "botlib", "locales", locale, "suite-social.ftl"), "utf8");
  assert(social.includes("social-publishing-destinations-title ="), locale + " missing social destination title");
});
console.log("PASS issue_4581_publishing_surfaces_offline");
