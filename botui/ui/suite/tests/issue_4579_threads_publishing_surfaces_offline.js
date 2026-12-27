"use strict";
// #4579 — offline checks that Threads limits surface in the shared
// Campaigns/Social/Video publishing UI and that the worker route wires the
// Threads adapter through the shared #4577 contract.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var suite = path.join(root, "botui", "ui", "suite");
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var sandbox = { window: {}, console: console, document: { querySelector: function () { return null; } } };
sandbox.window.window = sandbox.window;
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-render.js"), "utf8"), sandbox, { filename: "publishing-render.js" });
var pub = sandbox.window.GBPublishingRender;
var t = pub.makeTranslator("video-publishing");
var capability = {
  provider_id: "threads", display_name: "Threads",
  supports_text: true, supports_image: true, supports_video: true, supports_link: true,
  max_bytes: 1073741824, max_caption_chars: 500, max_image_bytes: 8388608,
  max_video_bytes: 1073741824, max_video_duration_secs: 300,
  requires_connection: true, auth_kind: "oauth2", async_publish: true, token_refresh: true
};
var html = pub.renderDestinations({
  t: t,
  mediaKind: "video",
  idPrefix: "video-publishing",
  capabilities: { providers: [capability] },
  connections: [],
  selection: {}
});
assert(html.includes("Threads"), "Threads row rendered in Video review");
assert(html.includes("500 chars"), "Threads caption limit rendered");
assert(html.includes("up to 300s"), "Threads video duration limit rendered");
assert(html.includes("1024.0 MB"), "Threads video size limit rendered");
assert(/value="threads"[^>]*disabled/.test(html), "unconnected Threads is disabled until connected");

var connected = pub.renderDestinations({
  t: t,
  mediaKind: "image",
  idPrefix: "campaign-publishing",
  capabilities: { providers: [capability] },
  connections: [{
    id: "44444444-4444-4444-8444-444444444444",
    provider: "threads", display_name: "Threads", can_publish: true,
    reconnect_required: false, selected_target: "account:12345678901234567",
    target: { account_id: "12345678901234567" }, health: "healthy"
  }],
  selection: {}
});
assert(/value="threads"[^>]*checked/.test(connected), "connected Threads is selectable in Campaigns");
assert(connected.includes("account:12345678901234567"), "Threads target account rendered");
assert(connected.includes("8.0 MB"), "Threads image size limit rendered");

var worker = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing_worker.rs"), "utf8");
["process_publishing_outbox", "threads_adapter", "\"threads\"",
 "ThreadsCredentials::from_stored", "ThreadsPublishAdapter::with_provider",
 "ThreadsProvider::new", "process_due_entries", "append_receipt"
].forEach(function (needle) {
  assert(worker.includes(needle), "worker missing " + needle);
});
var capabilitySource = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing", "capability.rs"), "utf8");
assert(capabilitySource.includes("\"threads\""), "Threads capability row registered");
assert(capabilitySource.includes("threads_basic"), "Threads basic scope wired");
assert(capabilitySource.includes("threads_content_publish"), "Threads publish scope wired");
var providerConfig = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "oauth", "provider_config.rs"), "utf8");
assert(providerConfig.includes("\"threads\""), "Threads OAuth provider entry wired");
assert(providerConfig.includes("threads.net/oauth/authorize"), "Threads OAuth consent URL wired");
assert(providerConfig.includes("graph.threads.net/oauth/access_token"), "Threads OAuth token URL wired");
var publishSource = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "providers", "threads", "publish.rs"), "utf8");
["create_container", "wait_for_container", "publish_container", "permalink_for", "MAX_IMAGE_BYTES", "validate_video"].forEach(function (needle) {
  assert(publishSource.includes(needle), "threads publisher missing " + needle);
});
var connectionSource = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "providers", "threads", "connection.rs"), "utf8");
["normalize_request_secrets", "merge_rotation", "refresh_long_lived_token", "verify_with_provider", "fetch_profile"].forEach(function (needle) {
  assert(connectionSource.includes(needle), "threads connection missing " + needle);
});

locales.forEach(function (locale) {
  var integrations = fs.readFileSync(path.join(root, "botlib", "locales", locale, "integrations.ftl"), "utf8");
  assert(integrations.includes("integrations-threads-connect-note ="), locale + " missing Threads connect note");
  assert(integrations.includes("integrations-threads-publishing-note ="), locale + " missing Threads publishing note");
});
console.log("PASS issue_4579_threads_publishing_surfaces_offline");
