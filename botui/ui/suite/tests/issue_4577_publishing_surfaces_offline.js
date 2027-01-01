"use strict";
// #4577 — offline contract checks for the shared Campaigns/Social/Video
// publishing UI: destinations, capability limits, idempotent enqueue, receipts,
// retry-only-failed, scoped bot id resolution and honest error states.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var suite = path.join(root, "botui", "ui", "suite");
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var BOT = "11111111-1111-4111-8111-111111111111";
var SOURCE = "22222222-2222-4222-8222-222222222222";

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: async function () { return body; }
  };
}

function loadPublishing(win) {
  var sandbox = { window: win, console: console, document: win.document || { querySelector: function () { return null; }, readyState: "complete" } };
  sandbox.window.window = sandbox.window;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-render.js"), "utf8"), sandbox, { filename: "publishing-render.js" });
  vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-client.js"), "utf8"), sandbox, { filename: "publishing-client.js" });
  return sandbox.window.GBPublishing;
}

function capabilities() {
  return {
    contract_version: 1,
    providers: [
      {
        provider_id: "bluesky", display_name: "Bluesky",
        supports_text: true, supports_image: true, supports_video: true, supports_link: true,
        max_bytes: 300000000, max_caption_chars: 300, max_image_bytes: 1000000,
        max_video_bytes: 300000000, max_video_duration_secs: 180,
        requires_connection: true, auth_kind: "protocol", async_publish: true
      },
      {
        provider_id: "discord", display_name: "Discord",
        supports_text: true, supports_image: true, supports_video: true, supports_link: true,
        max_bytes: 10485760, max_caption_chars: 2000, max_image_bytes: 10485760,
        max_video_bytes: 10485760, max_attachment: 1, max_attachments: 1,
        requires_connection: true, auth_kind: "token", async_publish: false
      },
      {
        provider_id: "deterministic", display_name: "Deterministic double",
        supports_text: true, supports_image: true, supports_video: true, supports_link: true,
        max_bytes: 4096, max_caption_chars: 120, requires_connection: false,
        auth_kind: "offline_double", async_publish: false
      }
    ]
  };
}

function connections() {
  return {
    contract_version: 1,
    items: [{
      id: "33333333-3333-4333-8333-333333333333",
      provider: "discord", display_name: "Community server", can_publish: true,
      reconnect_required: false, selected_target: "channel:444444444444444444",
      target: { channel_id: "444444444444444444" }, health: "healthy"
    }]
  };
}

function element() {
  return {
    innerHTML: "", textContent: "", attrs: {},
    setAttribute: function (name, value) { this.attrs[name] = value; },
    addEventListener: function () {},
    querySelector: function () { return null; },
    querySelectorAll: function () { return []; }
  };
}

(async function main() {
  // Page context resolution prefers a real UUID and ignores unsafe values.
  var win = {
    __GB_SESSION__: { bot_id: "not-a-uuid" },
    currentProjectBotId: BOT,
    document: { querySelector: function () { return null; } }
  };
  var pub = loadPublishing(win);
  var resolved = pub.resolveBotIdFromPage(win);
  assert(resolved && resolved.id === BOT && resolved.source === "page", "project mapping resolves scoped bot id");
  delete win.currentProjectBotId;
  win.__GB_SESSION__ = { bot_id: "not-a-uuid" };
  assert.strictEqual(pub.resolveBotIdFromPage(win), null, "invalid bot ids are ignored");

  win.__GB_SESSION__ = { bot_id: BOT, bot_name: "default" };
  assert.strictEqual(pub.resolveBotIdFromPage(win), null, "gateway default must defer to workspace context");
  win.__GB_SESSION__.active_bot_id = BOT;
  assert.strictEqual(pub.resolveBotIdFromPage(win).id, BOT, "explicit active bot is preserved");

  // Shared destination rendering exposes capabilities, limits and disabled rows.
  var t = pub.makeTranslator("campaigns-publishing");
  var destHtml = pub.renderDestinations({
    capabilities: capabilities(), connections: connections().items, mediaKind: "video", t: t, idPrefix: "campaigns-publishing"
  });
  assert(destHtml.includes('data-publishing-destination'), "destination checkboxes rendered");
  assert(destHtml.includes('aria-describedby="campaigns-publishing-meta-bluesky"'), "accessible description wired");
  assert(destHtml.includes("Bluesky"), "Bluesky destination rendered");
  assert(destHtml.includes("up to 180s"), "video duration limit rendered");
  assert(destHtml.includes("286.1 MB"), "video byte limit rendered");
  assert(destHtml.includes("10.0 MB"), "Discord byte limit rendered");
  assert(destHtml.includes("Not connected"), "unconnected destination health rendered");
  assert(/value="bluesky"[^>]*disabled/.test(destHtml), "unconnected destination is disabled");
  assert(/value="discord"[^>]*checked/.test(destHtml), "healthy connected destination is selectable");
  assert(/value="deterministic"[^>]*checked/.test(destHtml), "offline double is selectable without connection");

  // Receipt rendering shows status, attempts, remote id/permalink, error,
  // idempotency key and a Retry button only for failed destinations.
  var receiptHtml = pub.renderReceipts({
    t: t,
    labelFor: function (id) { return id === "discord" ? "Discord" : id; },
    receipts: [
      { id: "r1", destination: "discord", status: "published", attempts: 2,
        remote_id: "999", permalink: "https://discord.com/channels/1/2/999",
        idempotency_key: "key-sent", error: null },
      { id: "r2", destination: "bluesky", status: "failed", attempts: 1,
        remote_id: null, permalink: null, idempotency_key: "key-failed",
        error: "provider rejected <script>" },
      { id: "r3", destination: "deterministic", status: "queued", attempts: 0,
        idempotency_key: "key-queued" }
    ]
  });
  assert(receiptHtml.includes("Per-destination publishing receipts"), "receipt table caption");
  assert(receiptHtml.includes("col-idempotency") === false && receiptHtml.includes("Idempotency key"), "idempotency column");
  assert(receiptHtml.includes("key-sent") && receiptHtml.includes("key-failed") && receiptHtml.includes("key-queued"), "idempotency keys visible");
  assert(receiptHtml.includes("https://discord.com/channels/1/2/999"), "permalink visible");
  assert(receiptHtml.includes("provider rejected &lt;script&gt;"), "errors escaped");
  assert(receiptHtml.includes('data-publishing-retry="r2"'), "failed receipt has retry");
  assert(!receiptHtml.includes('data-publishing-retry="r1"'), "sent receipt has no retry");
  assert(!receiptHtml.includes('data-publishing-retry="r3"'), "queued receipt has no retry");
  assert(receiptHtml.includes('data-label="Destination"') && receiptHtml.includes('data-label="Status"'), "compact receipts retain column labels");
  assert(receiptHtml.includes(">Sent<") && receiptHtml.includes(">Failed<") && receiptHtml.includes(">Queued<"), "status labels visible");

  // Controller end-to-end with a mocked fetch: prepare, enqueue, process,
  // stable idempotency, explicit caption error and retry-only-failed.
  var requests = [];
  var serverReceipts = [];
  var calls = { capability: 0, connections: 0, outboxGet: 0, outboxPost: 0, process: 0, retry: 0 };
  var seq = 0;
  var mockWin = {
    __GB_SESSION__: { bot_id: SOURCE },
    document: { cookie: "theme=dark; csrf_token=local%2Bcsrf", querySelector: function () { return null; } },
    location: { origin: "https://example.invalid" },
    fetch: async function (url, init) {
      var method = (init && init.method) || "GET";
      var body = init && init.body ? JSON.parse(init.body) : null;
      requests.push({ url: url, method: method, body: body, csrf: init && init.headers && init.headers["X-CSRF-Token"] });
      if (url === "/api/apps/integrations/context") return response(200, { bot_id: BOT });
      if (url === "/api/apps/integrations/publishing/capabilities") {
        calls.capability += 1;
        return response(200, capabilities());
      }
      if (url === "/api/bots/" + BOT + "/publishing/connections") {
        calls.connections += 1;
        return response(200, connections());
      }
      if (url.indexOf("/api/bots/" + BOT + "/publishing/outbox?") === 0) {
        calls.outboxGet += 1;
        return response(200, { items: serverReceipts.slice() });
      }
      if (url === "/api/bots/" + BOT + "/publishing/outbox" && method === "POST") {
        calls.outboxPost += 1;
        seq += 1;
        var receipt = {
          id: "aaaaaaaa-aaaa-4aaa-8aaa-" + String(seq).padStart(12, "0"),
          source_id: body.source_id, source_kind: body.source_kind,
          destination: body.destination, status: "queued", attempts: 0,
          idempotency_key: body.idempotency_key, error: null
        };
        serverReceipts.push(receipt);
        return response(200, { receipt: receipt, deduped: false, queued: true });
      }
      if (url === "/api/bots/" + BOT + "/publishing/outbox/process" && method === "POST") {
        calls.process += 1;
        serverReceipts = serverReceipts.map(function (row) {
          if (row.status !== "queued") return row;
          return Object.assign({}, row, {
            status: "published", attempts: row.attempts + 1,
            remote_id: "remote-" + row.destination,
            permalink: "https://example.invalid/p/" + row.destination
          });
        });
        return response(200, { processed: serverReceipts.map(function (r) { return r.id; }), items: serverReceipts });
      }
      if (url.indexOf("/api/bots/" + BOT + "/publishing/outbox/") === 0 && url.endsWith("/retry")) {
        calls.retry += 1;
        var rid = url.split("/").slice(-2)[0];
        serverReceipts = serverReceipts.map(function (row) {
          return row.id === rid ? Object.assign({}, row, { status: "queued", error: null }) : row;
        });
        return response(200, { receipt: serverReceipts.find(function (r) { return r.id === rid; }), queued: true });
      }
      throw new Error("unexpected request " + method + " " + url);
    }
  };
  var pub2 = loadPublishing(mockWin);
  var controller = pub2.create({
    prefix: "campaigns-publishing", sourceKind: "campaign",
    getContent: function () { return { media_kind: "text", caption: "Launch note", metadata: { campaign_id: SOURCE } }; }
  });
  await controller.prepare(SOURCE);
  assert.strictEqual(calls.capability, 1, "capabilities loaded");
  assert.strictEqual(calls.connections, 1, "connections loaded");
  assert.strictEqual(controller.state.botId, BOT, "scoped bot id resolved");

  var first = await controller.publishTo(["discord", "deterministic"], { media_kind: "text", caption: "Launch note" });
  assert.strictEqual(calls.outboxPost, 2, "one outbox request per selected destination");
  assert.strictEqual(calls.process, 1, "queued receipts processed through the shared route");
  assert(first.receipts.length === 2 && first.receipts.every(function (r) { return r.status === "published"; }), "both destinations sent");
  var posts = requests.filter(function (r) { return r.url.endsWith("/publishing/outbox") && r.method === "POST"; });
  assert(posts.every(function (r) { return r.body.idempotency_key && r.body.source_id === SOURCE && r.body.source_kind === "campaign"; }), "idempotency key and source sent");
  assert(posts.some(function (r) { return r.body.destination === "discord" && r.body.target_channel === "444444444444444444"; }), "connection target sent");

  var keysBefore = posts.map(function (r) { return r.body.idempotency_key; });
  await controller.publishTo(["discord", "deterministic"], { media_kind: "text", caption: "Launch note" });
  var postsAgain = requests.filter(function (r) { return r.url.endsWith("/publishing/outbox") && r.method === "POST"; }).slice(-2);
  assert.deepStrictEqual(postsAgain.map(function (r) { return r.body.idempotency_key; }), keysBefore, "same intent replays same idempotency keys");

  var postCount = calls.outboxPost;
  var emojiAtLimit = await controller.publishTo(["deterministic"], { media_kind: "text", caption: "😀".repeat(120) });
  assert.strictEqual(calls.outboxPost, postCount + 1, "emoji at the Unicode character limit is accepted");
  assert.strictEqual(emojiAtLimit.localErrors.length, 0, "UTF-16 surrogate pairs are counted as one character");
  postCount = calls.outboxPost;
  var emojiOverLimit = await controller.publishTo(["deterministic"], { media_kind: "text", caption: "😀".repeat(121) });
  assert.strictEqual(calls.outboxPost, postCount, "emoji over the Unicode character limit is rejected locally");
  assert(emojiOverLimit.localErrors.length === 1 && /121/.test(emojiOverLimit.localErrors[0].error) && /120/.test(emojiOverLimit.localErrors[0].error), "over-limit Unicode error reports code point count");

  postCount = calls.outboxPost;
  var longResult = await controller.publishTo(["bluesky"], { media_kind: "text", caption: "x".repeat(301) });
  assert.strictEqual(calls.outboxPost, postCount, "over-limit caption is rejected locally without posting");
  assert.strictEqual(controller.state.statusKind, "error", "failed submissions never announce completion");
  assert(longResult.localErrors.length === 1 && /301/.test(longResult.localErrors[0].error) && /300/.test(longResult.localErrors[0].error), "caption error is explicit");

  serverReceipts.push({
    id: "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb", source_id: SOURCE, source_kind: "campaign",
    destination: "discord", status: "failed", attempts: 1, error: "discord permission denied",
    idempotency_key: "failed-key"
  });
  await controller.prepare(SOURCE);
  await controller.retry("bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb");
  assert.strictEqual(calls.retry, 1, "retry called once for failed receipt");
  assert(requests.some(function (r) { return r.url.endsWith("/outbox/bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb/retry"); }), "retry targets receipt id");
  assert(controller.state.receipts.some(function (r) { return r.id === "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb" && r.status === "published"; }), "failed destination recovered after retry");

  assert(requests.every(function (r) {
    return r.method === "POST" ? r.csrf === "local+csrf" : !r.csrf;
  }), "cookie-only sessions send the decoded CSRF token on publishing writes");
  const previousFetch = mockWin.fetch;
  mockWin.fetch = async function (url, options) {
    if (url === "/api/apps/integrations/context") return response(200, { bot_id: null });
    return previousFetch(url, options);
  };
  await controller.prepare(SOURCE);
  assert.strictEqual(controller.state.botId, "", "no stale bot after workspace access changes");
  assert.strictEqual(controller.state.receipts.length, 0, "clear receipts from previous workspace");
  assert.strictEqual(controller.state.connections.length, 0, "clear previous connections");

  // No scoped bot id: honest error state, no /api/bots route.
  var noBotRequests = [];
  var errHost = element();
  var noBotWin = {
    __GB_SESSION__: { bot_id: BOT },
    document: { querySelector: function () { return null; } },
    fetch: async function (url) {
      noBotRequests.push(url);
      if (url === "/api/apps/integrations/context") {
        return response(200, { bot_id: null, reason: "no_active_bot" });
      }
      throw new Error("unexpected unscoped route " + url);
    }
  };
  var pub3 = loadPublishing(noBotWin);
  var noBotController = pub3.create({ prefix: "campaigns-publishing", sourceKind: "campaign", container: errHost });
  noBotController.mount(errHost);
  await noBotController.prepare(SOURCE);
  assert.strictEqual(noBotController.state.botId, "", "no bot id resolved");
  assert(/No active workspace/.test(noBotController.state.botError), "honest no-workspace error");
  assert(errHost.innerHTML.includes("No active workspace"), "error rendered in panel");
  assert(noBotRequests.every(function (url) { return url !== "/api/bots//publishing/connections" && !/\/api\/bots\/[^/]*\/publishing/.test(url); }), "no unscoped bot route called");

  // Surface wiring: HTML loads shared modules and each app mounts them.
  var campaignsHtml = fs.readFileSync(path.join(suite, "campaigns", "campaigns.html"), "utf8");
  var socialHtml = fs.readFileSync(path.join(suite, "social", "social.html"), "utf8");
  var videoHtml = fs.readFileSync(path.join(suite, "video", "video.html"), "utf8");
  [campaignsHtml, socialHtml, videoHtml].forEach(function (markup) {
    assert(markup.includes("/suite/css/identity-tokens.css"), "standalone publishing loads shared tokens");
    assert(markup.includes("/suite/css/publishing-receipts.css"), "receipt layout follows the pane width");
  });
  assert(campaignsHtml.indexOf("publishing-render.js") < campaignsHtml.indexOf("publishing-client.js"), "campaigns load order render before client");
  assert(campaignsHtml.indexOf("publishing-client.js") < campaignsHtml.indexOf("campaigns-publishing.js"), "campaigns client before integration");
  assert(socialHtml.indexOf("publishing-client.js") < socialHtml.indexOf("social-publishing.js"), "social shared client loaded before mount");
  assert(socialHtml.indexOf("social-publishing.js") > socialHtml.indexOf("social.js"), "social module mounts after inline composer");
  assert(videoHtml.indexOf("publishing-client.js") < videoHtml.indexOf("30_publishing.js"), "video shared client loaded before review module");
  assert(fs.readFileSync(path.join(suite, "video", "video.html"), "utf8").includes('id="videoPublishingPanel"'), "video review carries publishing panel");
  var socialPub = fs.readFileSync(path.join(suite, "social", "social-publishing.js"), "utf8");
  assert(socialPub.includes("socialInlinePublishing") && socialPub.includes("ensureHost"), "social composer mounts shared host");
  assert(socialPub.includes('prefix: "social-publishing"') && socialPub.includes('sourceKind: "social_post"'), "social uses shared contract prefix/source kind");
  var videoPub = fs.readFileSync(path.join(suite, "video", "modules", "30_publishing.js"), "utf8");
  assert(videoPub.includes('prefix: "video-publishing"') && videoPub.includes('sourceKind: "video_asset"'), "video uses shared contract prefix/source kind");

  // New strings exist in all ten locale catalogs for each affected app.
  var sharedKeys = [
    "destinations-title", "destinations-hint", "submit", "refresh", "process", "loading",
    "media-text", "media-image", "media-video", "media-link", "double", "connected",
    "reconnect-needed", "not-connected", "unsupported-media", "unsupported-destination", "status-sent", "status-failed",
    "status-queued", "status-in-progress", "status-skipped", "retry", "no-receipts",
    "receipts-caption", "col-destination", "col-status", "col-attempts", "col-reference",
    "col-error", "col-idempotency", "col-action", "no-workspace", "load-error",
    "pick-destination", "sending", "failed", "done", "retrying", "retried", "retry-error",
    "failed-http", "content-required", "caption-too-long", "missing-asset", "invalid-source",
    "process-failed", "processing", "processed", "limits-chars", "limits-video-duration",
    "no-destinations", "connection-unavailable", "ready"
  ];
  locales.forEach(function (locale) {
    var prefixFiles = [
      ["campaigns-publishing", "campaigns-publishing.ftl", sharedKeys],
      ["social-publishing", "suite-social.ftl", sharedKeys],
      ["video-publishing", "video.ftl", sharedKeys.concat(["review-clip", "review-clip-label", "default-caption", "load-error-extra"])]
    ];
    prefixFiles.forEach(function (row) {
      var catalog = fs.readFileSync(path.join(root, "botlib", "locales", locale, row[1]), "utf8");
      row[2].forEach(function (key) {
        assert(catalog.includes(row[0] + "-" + key + " ="), locale + "/" + row[1] + " missing " + row[0] + "-" + key);
      });
    });
  });
  console.log("PASS issue_4577_publishing_surfaces_offline");
})().catch(function (error) {
  console.error(error && error.stack || error);
  process.exit(1);
});
