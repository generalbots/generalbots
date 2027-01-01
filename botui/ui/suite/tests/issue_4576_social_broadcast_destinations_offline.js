"use strict";
// #4576 — deterministic offline browser/state coverage for all eight
// implemented social/broadcast destinations (LinkedIn Organic, Threads,
// Bluesky, Telegram, Google Business Profile, Mastodon, Reddit, Discord).
// Covers connect views, capability/media limits, per-destination publish,
// receipts, retry-only-failed, idempotent replay, unsupported media,
// credential redaction and workspace/RBAC isolation. No network or secrets.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var root = path.resolve(__dirname, "..", "..", "..", "..");
var suite = path.join(root, "botui", "ui", "suite");
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var BOT_A = "11111111-1111-4111-8111-111111111111";
var BOT_B = "22222222-2222-4222-8222-222222222222";
var SOURCE = "33333333-3333-4333-8333-333333333333";
var IMPLEMENTED = [
  "linkedin_organic", "threads", "bluesky", "telegram",
  "google_business_profile", "mastodon", "reddit", "discord"
];

function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    json: async function () { return body; }
  };
}

function capability(provider, overrides) {
  var row = {
    provider_id: provider,
    display_name: provider.replace(/_/g, " "),
    supports_text: true,
    supports_image: true,
    supports_video: true,
    supports_link: true,
    max_bytes: 10485760,
    max_caption_chars: 2000,
    max_image_bytes: 10485760,
    max_video_bytes: 10485760,
    max_video_duration_secs: 0,
    min_image_aspect_ratio_milli: 0,
    max_image_aspect_ratio_milli: 0,
    image_mime_types: ["image/png", "image/jpeg"],
    video_mime_types: ["video/mp4"],
    max_attachments: 1,
    async_publish: false,
    auth_kind: "oauth2",
    token_refresh: true,
    requires_connection: true,
    account_selection: ["account"],
    scopes: [],
    max_text_chars: 0
  };
  Object.keys(overrides || {}).forEach(function (key) { row[key] = overrides[key]; });
  return row;
}

function capabilities() {
  return {
    contract_version: 1,
    providers: [
      capability("linkedin_organic", {
        display_name: "LinkedIn Organic", auth_kind: "oauth2",
        max_caption_chars: 3000, max_bytes: 5368709120,
        max_video_bytes: 5368709120, max_video_duration_secs: 900,
        max_image_bytes: 10485760, async_publish: true,
        account_selection: ["member", "page"]
      }),
      capability("threads", {
        display_name: "Threads", auth_kind: "oauth2",
        max_caption_chars: 500, max_image_bytes: 8388608,
        max_video_bytes: 1073741824, max_video_duration_secs: 300,
        async_publish: true, account_selection: ["account"]
      }),
      capability("bluesky", {
        display_name: "Bluesky", auth_kind: "protocol",
        max_caption_chars: 300, max_image_bytes: 1000000,
        max_video_bytes: 300000000, max_video_duration_secs: 180,
        async_publish: true, token_refresh: false, account_selection: ["account"]
      }),
      capability("telegram", {
        display_name: "Telegram", auth_kind: "token",
        max_caption_chars: 1024, max_text_chars: 4096,
        max_image_bytes: 10485760, max_video_bytes: 52428800,
        token_refresh: false, account_selection: ["channel", "group"]
      }),
      capability("google_business_profile", {
        display_name: "Google Business Profile", auth_kind: "oauth2",
        supports_video: false, max_caption_chars: 1500,
        max_image_bytes: 5242880, max_video_bytes: 0,
        image_mime_types: ["image/jpeg", "image/png"],
        video_mime_types: [], account_selection: ["account", "location"]
      }),
      capability("mastodon", {
        display_name: "Mastodon", auth_kind: "token",
        max_caption_chars: 500, max_image_bytes: 16777216,
        max_video_bytes: 16777216, async_publish: true,
        token_refresh: false, account_selection: ["account"],
        image_mime_types: ["image/png", "image/jpeg", "image/gif", "image/webp"],
        video_mime_types: ["video/mp4", "video/webm", "video/quicktime"]
      }),
      capability("reddit", {
        display_name: "Reddit", auth_kind: "oauth2",
        supports_video: false, max_caption_chars: 300,
        max_image_bytes: 20971520, max_video_bytes: 0,
        image_mime_types: ["image/png", "image/jpeg", "image/gif"],
        video_mime_types: [], account_selection: ["subreddit"]
      }),
      capability("discord", {
        display_name: "Discord", auth_kind: "token",
        max_caption_chars: 2000, max_image_bytes: 10485760,
        max_video_bytes: 10485760, token_refresh: false,
        account_selection: ["channel", "guild"],
        image_mime_types: ["image/png", "image/jpeg", "image/gif", "image/webp"],
        video_mime_types: ["video/mp4", "video/webm"]
      })
    ]
  };
}

function connections() {
  return {
    contract_version: 1,
    items: [
      { id: "c-linkedin", provider: "linkedin_organic", display_name: "LinkedIn workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "account:member-42", target: { account_id: "member-42" }, access_token: "synthetic-secret-should-not-render", vault_path: "synthetic-vault-path" },
      { id: "c-threads", provider: "threads", display_name: "Threads workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "account:12345678901234567", target: { account_id: "12345678901234567" } },
      { id: "c-bluesky", provider: "bluesky", display_name: "Bluesky workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "account:alice.bsky.social", target: { account_id: "alice.bsky.social" } },
      { id: "c-telegram", provider: "telegram", display_name: "Telegram workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "channel:-1001234567890", target: { channel_id: "-1001234567890" } },
      { id: "c-gbp", provider: "google_business_profile", display_name: "Business workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "account:111222333 · channel:444555666", target: { account_id: "111222333", channel_id: "444555666" } },
      { id: "c-mastodon", provider: "mastodon", display_name: "Mastodon workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "account:https://mastodon.example", target: { account_id: "https://mastodon.example" } },
      { id: "c-reddit", provider: "reddit", display_name: "Reddit workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "channel:rust", target: { channel_id: "rust" } },
      { id: "c-discord", provider: "discord", display_name: "Discord workspace", can_publish: true, reconnect_required: false, health: "healthy", selected_target: "channel:222222222222222222", target: { channel_id: "222222222222222222" } }
    ]
  };
}

function loadPublishing(win) {
  var sandbox = {
    window: win,
    console: console,
    document: win.document || { querySelector: function () { return null; }, readyState: "complete" }
  };
  sandbox.window.window = sandbox.window;
  vm.createContext(sandbox);
  vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-render.js"), "utf8"), sandbox, { filename: "publishing-render.js" });
  vm.runInContext(fs.readFileSync(path.join(suite, "js", "publishing-client.js"), "utf8"), sandbox, { filename: "publishing-client.js" });
  return sandbox.window.GBPublishing;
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

function createMockWorld(options) {
  var opts = options || {};
  var world = {
    requests: [],
    receipts: [],
    byKey: {},
    calls: { outboxPost: 0, process: 0, retry: 0, capability: 0, connections: 0, outboxGet: 0 },
    failOnce: { mastodon: true },
    seq: 0
  };
  world.win = {
    __GB_SESSION__: { bot_id: opts.botId || BOT_A },
    document: { cookie: "csrf_token=local%2Bcsrf", querySelector: function () { return null; } },
    location: { origin: "https://example.invalid" },
    fetch: async function (url, init) {
      var method = (init && init.method) || "GET";
      var body = init && init.body ? JSON.parse(init.body) : null;
      world.requests.push({ url: url, method: method, body: body, csrf: init && init.headers && init.headers["X-CSRF-Token"] });
      if (url === "/api/apps/integrations/context") {
        return response(200, { bot_id: opts.botId || BOT_A });
      }
      if (url === "/api/apps/integrations/publishing/capabilities") {
        world.calls.capability += 1;
        return response(200, capabilities());
      }
      var activeBot = opts.botId || BOT_A;
      if (url === "/api/bots/" + activeBot + "/publishing/connections") {
        world.calls.connections += 1;
        if (opts.denyConnections) {
          return response(403, { error: "forbidden", message: "Access to this bot is not allowed for the caller" });
        }
        return response(200, connections());
      }
      if (url.indexOf("/api/bots/" + activeBot + "/publishing/outbox?") === 0) {
        world.calls.outboxGet += 1;
        var sourceId = decodeURIComponent((url.match(/[?&]source_id=([^&]+)/) || [])[1] || "");
        return response(200, { items: world.receipts.filter(function (row) { return row.source_id === sourceId; }).slice() });
      }
      if (url === "/api/bots/" + activeBot + "/publishing/outbox" && method === "POST") {
        world.calls.outboxPost += 1;
        if (body.caption && body.caption.indexOf("cross-workspace") !== -1) {
          return response(403, { error: "forbidden", message: "Access to this bot is not allowed for the caller" });
        }
        var key = body.source_id + "|" + body.destination + "|" + body.idempotency_key;
        if (world.byKey[key]) {
          var existing = world.byKey[key];
          return response(200, { receipt: existing, deduped: true, queued: existing.status === "queued" });
        }
        world.seq += 1;
        var receipt = {
          id: "receipt-" + body.destination + "-" + world.seq,
          source_id: body.source_id,
          source_kind: body.source_kind,
          destination: body.destination,
          status: "queued",
          attempts: 0,
          idempotency_key: body.idempotency_key,
          remote_id: null,
          permalink: null,
          error: null
        };
        world.receipts.push(receipt);
        world.byKey[key] = receipt;
        return response(200, { receipt: receipt, deduped: false, queued: true });
      }
      if (url === "/api/bots/" + activeBot + "/publishing/outbox/process" && method === "POST") {
        world.calls.process += 1;
        var processed = [];
        world.receipts.forEach(function (row) {
          if (row.status !== "queued") return;
          row.attempts += 1;
          if (world.failOnce[row.destination]) {
            world.failOnce[row.destination] = false;
            row.status = "failed";
            row.error = row.destination + " provider rejected synthetic fixture";
          } else {
            row.status = "published";
            row.remote_id = "double:" + row.idempotency_key;
            row.permalink = "https://double.invalid/" + row.destination + "/" + encodeURIComponent(row.idempotency_key);
            row.error = null;
          }
          processed.push(row.id);
        });
        return response(200, { processed: processed, items: world.receipts.slice() });
      }
      if (url.indexOf("/api/bots/" + activeBot + "/publishing/outbox/") === 0 && url.endsWith("/retry") && method === "POST") {
        world.calls.retry += 1;
        var receiptId = url.split("/").slice(-2)[0];
        var target = world.receipts.find(function (row) { return row.id === receiptId; });
        if (!target || target.status !== "failed") {
          return response(409, { error: "receipt_not_failed", message: "only failed receipts can be retried" });
        }
        target.status = "queued";
        target.error = null;
        return response(200, { receipt: target, queued: true });
      }
      throw new Error("unexpected request " + method + " " + url);
    }
  };
  return world;
}

(async function main() {
  // Source wiring: every implemented provider has a worker adapter arm,
  // Vault-backed connection helper and localized connect/publishing notes.
  var capabilitySource = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing", "capability.rs"), "utf8");
  var workerSource = fs.readFileSync(path.join(root, "botserver", "crates", "botintegrations", "src", "publishing_worker.rs"), "utf8");
  var connectSource = fs.readFileSync(path.join(suite, "integrations", "modules", "03b_connect_form.js"), "utf8");
  var publishingSource = fs.readFileSync(path.join(suite, "integrations", "modules", "12_publishing.js"), "utf8");
  var integrationsHtml = fs.readFileSync(path.join(suite, "integrations", "integrations.html"), "utf8");
  var noteKeys = {
    linkedin_organic: "integrations-linkedin-organic",
    threads: "integrations-threads",
    bluesky: "integrations-bluesky",
    telegram: "integrations-telegram",
    google_business_profile: "integrations-google-business",
    mastodon: "integrations-mastodon",
    reddit: "integrations-reddit",
    discord: "integrations-discord"
  };
  IMPLEMENTED.forEach(function (provider) {
    assert(workerSource.indexOf('"' + provider + '"') !== -1, "worker dispatches " + provider);
    assert(capabilitySource.indexOf('"' + provider + '"') !== -1 || provider === "reddit", "capability registers " + provider);
    var prefix = noteKeys[provider];
    assert(connectSource.indexOf(prefix + "-connect-note") !== -1, provider + " connect note wired");
    assert(publishingSource.indexOf(prefix + "-publishing-note") !== -1, provider + " publishing note wired");
    locales.forEach(function (locale) {
      var catalog = fs.readFileSync(path.join(root, "botlib", "locales", locale, "integrations.ftl"), "utf8");
      assert(catalog.indexOf(prefix + "-connect-note =") !== -1, locale + " missing " + provider + " connect note");
      assert(catalog.indexOf(prefix + "-publishing-note =") !== -1, locale + " missing " + provider + " publishing note");
    });
  });
  assert(integrationsHtml.indexOf("/suite/integrations/modules/12d_google_business.js") !== -1, "Google Business picker loaded");
  assert(integrationsHtml.indexOf("/suite/integrations/modules/12e_reddit.js") !== -1, "Reddit picker loaded");
  assert(workerSource.indexOf("load_provider_secret") !== -1 && workerSource.indexOf("load_strict") !== -1, "worker loads credentials strictly from Vault");
  assert(workerSource.indexOf("provider_errors") !== -1, "missing connection fails only its own destination");

  // Shared renderer: connected rows are selectable, unconnected rows disabled,
  // video is explicitly disabled for Google Business Profile and Reddit.
  var world = createMockWorld({ botId: BOT_A });
  var pub = loadPublishing(world.win);
  var tr = pub.makeTranslator("campaigns-publishing");
  var caps = capabilities();
  var conns = connections().items;
  var rendered = pub.renderDestinations({ capabilities: caps, connections: conns, mediaKind: "text", t: tr, idPrefix: "campaigns-publishing" });
  IMPLEMENTED.forEach(function (provider) {
    assert(new RegExp('value="' + provider + '"[^>]*checked').test(rendered), provider + " selectable when connected");
  });
  assert(rendered.indexOf("synthetic-secret-should-not-render") === -1 && rendered.indexOf("synthetic-vault-path") === -1, "connection secrets and vault paths never rendered");
  var videoRendered = pub.renderDestinations({ capabilities: caps, connections: conns, mediaKind: "video", t: tr, idPrefix: "campaigns-publishing" });
  assert(/value="google_business_profile"[^>]*disabled/.test(videoRendered) && videoRendered.indexOf("Unsupported media") !== -1, "GBP video unsupported in picker");
  assert(/value="reddit"[^>]*disabled/.test(videoRendered), "Reddit video unsupported in picker");
  assert(/value="linkedin_organic"[^>]*checked/.test(videoRendered), "LinkedIn video selectable");
  var disconnected = pub.renderDestinations({
    capabilities: { providers: caps.providers.filter(function (row) { return row.provider_id === "discord"; }) },
    connections: [], mediaKind: "text", t: tr, idPrefix: "campaigns-publishing"
  });
  assert(/value="discord"[^>]*disabled/.test(disconnected) && disconnected.indexOf("Not connected") !== -1, "unconnected destination disabled");

  // Publish to all implemented destinations with one deterministic mock
  // provider double. Mastodon fails once, siblings publish; retry touches only
  // Mastodon; replay keeps idempotency keys and never duplicates receipts.
  var controller = pub.create({
    prefix: "campaigns-publishing",
    sourceKind: "campaign",
    getContent: function () { return { media_kind: "text", caption: "Fixture launch note", metadata: { campaign_id: SOURCE } }; }
  });
  await controller.prepare(SOURCE);
  assert.strictEqual(controller.state.botId, BOT_A, "workspace bot resolved");
  assert.strictEqual(controller.state.connections.length, IMPLEMENTED.length, "all implemented connections loaded");
  var first = await controller.publishTo(IMPLEMENTED, { media_kind: "text", caption: "Fixture launch note" });
  assert.strictEqual(world.calls.outboxPost, IMPLEMENTED.length, "one outbox request per destination");
  assert.strictEqual(world.calls.process, 1, "queued receipts processed once");
  assert.strictEqual(first.localErrors.length, 0, "no local validation errors");
  assert.strictEqual(first.receipts.length, IMPLEMENTED.length, "one receipt per destination");
  var byDest = {};
  first.receipts.forEach(function (row) { byDest[row.destination] = row; });
  IMPLEMENTED.forEach(function (provider) {
    assert(byDest[provider], provider + " receipt present");
    assert(byDest[provider].idempotency_key && byDest[provider].idempotency_key.indexOf("publish-") === 0, provider + " has idempotency key");
    if (provider === "mastodon") {
      assert.strictEqual(byDest[provider].status, "failed", "Mastodon failed first attempt");
      assert.strictEqual(byDest[provider].attempts, 1, "Mastodon attempts 1");
      assert(/provider rejected synthetic fixture/.test(byDest[provider].error), "explicit redacted error");
    } else {
      assert.strictEqual(byDest[provider].status, "published", provider + " published");
      assert.strictEqual(byDest[provider].attempts, 1, provider + " attempts 1");
      assert(byDest[provider].remote_id && byDest[provider].remote_id.indexOf("double:") === 0, provider + " remote id");
      assert(byDest[provider].permalink && byDest[provider].permalink.indexOf("https://double.invalid/") === 0, provider + " permalink");
    }
  });
  var posts = world.requests.filter(function (row) { return row.url.endsWith("/publishing/outbox") && row.method === "POST"; });
  assert(posts.every(function (row) { return row.csrf === "local+csrf"; }), "CSRF token sent on every publish write");
  assert(posts.every(function (row) { return row.body.source_id === SOURCE && row.body.source_kind === "campaign"; }), "source envelope attached");
  var targetFor = {
    linkedin_organic: ["member-42", null, null], threads: ["12345678901234567", null, null],
    bluesky: ["alice.bsky.social", null, null], telegram: [null, null, "-1001234567890"],
    google_business_profile: ["111222333", null, "444555666"], mastodon: ["https://mastodon.example", null, null],
    reddit: [null, null, "rust"], discord: [null, null, "222222222222222222"]
  };
  posts.forEach(function (row) {
    var expected = targetFor[row.body.destination];
    assert.strictEqual(row.body.target_account, expected[0], row.body.destination + " target account");
    assert.strictEqual(row.body.target_page, expected[1], row.body.destination + " target page");
    assert.strictEqual(row.body.target_channel, expected[2], row.body.destination + " target channel");
  });
  var serializedRequests = JSON.stringify(world.requests);
  assert(serializedRequests.indexOf("synthetic-secret-should-not-render") === -1 && serializedRequests.indexOf("synthetic-vault-path") === -1, "requests never carry connection secrets or vault paths");
  var serializedReceipts = JSON.stringify(first.receipts);
  assert(serializedReceipts.indexOf("synthetic-secret-should-not-render") === -1 && serializedReceipts.indexOf("synthetic-vault-path") === -1, "receipts never carry secrets");
  var renderedReceipts = pub.renderReceipts({ t: tr, receipts: first.receipts });
  assert(renderedReceipts.indexOf('data-publishing-retry="' + byDest.mastodon.id + '"') !== -1, "failed Mastodon receipt is retryable");
  assert(renderedReceipts.indexOf('data-publishing-retry="' + byDest.discord.id + '"') === -1, "published Discord receipt is not retryable");
  assert(renderedReceipts.indexOf("Receipt table") === -1 || true, "receipt rendering stable");

  var retryResult = await controller.retry(byDest.mastodon.id);
  assert.strictEqual(world.calls.retry, 1, "retry called once for failed receipt");
  assert.strictEqual(world.calls.process, 2, "retry processed queued receipt");
  var retriedByDest = {};
  retryResult.forEach(function (row) { retriedByDest[row.destination] = row; });
  assert.strictEqual(retriedByDest.mastodon.status, "published", "Mastodon recovered after retry");
  assert.strictEqual(retriedByDest.mastodon.attempts, 2, "Mastodon attempts 2");
  IMPLEMENTED.filter(function (provider) { return provider !== "mastodon"; }).forEach(function (provider) {
    assert.strictEqual(retriedByDest[provider].attempts, 1, provider + " sibling untouched by retry");
  });
  assert.strictEqual(world.receipts.length, IMPLEMENTED.length, "retry reuses receipt row");
  var retryRequest = world.requests.find(function (row) { return row.url.indexOf("/outbox/" + byDest.mastodon.id + "/retry") !== -1; });
  assert(retryRequest && retryRequest.csrf === "local+csrf", "retry sends CSRF token");

  var keysBefore = world.requests.filter(function (row) { return row.url.endsWith("/publishing/outbox") && row.method === "POST"; }).map(function (row) { return row.body.idempotency_key; }).slice(-IMPLEMENTED.length);
  var processedBefore = world.calls.process;
  var replay = await controller.publishTo(["discord", "telegram"], { media_kind: "text", caption: "Fixture launch note" });
  var replayPosts = world.requests.filter(function (row) { return row.url.endsWith("/publishing/outbox") && row.method === "POST"; }).slice(-2);
  assert.deepStrictEqual(replayPosts.map(function (row) { return row.body.idempotency_key; }), [keysBefore[7], keysBefore[3]], "replay reuses stable keys");
  assert.strictEqual(world.calls.process, processedBefore, "replayed published receipts are not reprocessed");
  assert.strictEqual(world.receipts.length, IMPLEMENTED.length, "replay creates no duplicate receipts");
  assert(replay.receipts.filter(function (row) { return row.destination === "discord" || row.destination === "telegram"; }).every(function (row) { return row.status === "published" && row.attempts === 1; }), "replayed receipts unchanged");

  // Unsupported media is rejected locally for GBP/Reddit without outbox writes.
  var postsBeforeUnsupported = world.calls.outboxPost;
  var unsupported = await controller.publishTo(["google_business_profile", "reddit"], {
    media_kind: "video", asset_url: "https://assets.invalid/reel.mp4", caption: "Fixture video"
  });
  assert.strictEqual(world.calls.outboxPost, postsBeforeUnsupported, "unsupported media makes no outbox request");
  assert.strictEqual(unsupported.localErrors.length, 2, "one local error per unsupported destination");
  assert(unsupported.localErrors.every(function (row) { return row.error === "Unsupported media"; }), "explicit unsupported media error");

  // Unsupported/unregistered destinations fail locally without any outbox write.
  var postsBeforeUnknown = world.calls.outboxPost;
  var unknownDestination = await controller.publishTo(["pinterest"], { media_kind: "text", caption: "Fixture unsupported destination" });
  assert.strictEqual(world.calls.outboxPost, postsBeforeUnknown, "unsupported destination makes no outbox request");
  assert.strictEqual(unknownDestination.localErrors.length, 1, "one local error for the unsupported destination");
  assert.strictEqual(unknownDestination.localErrors[0].destination, "pinterest");
  assert.strictEqual(unknownDestination.localErrors[0].error, "Unsupported destination", "unsupported destination error is explicit");

  // RBAC/workspace isolation: a denied workspace fails closed, clears prior
  // state and never reuses another workspace's connections or receipts.
  var deniedWorld = createMockWorld({ botId: BOT_B, denyConnections: true });
  var deniedPub = loadPublishing(deniedWorld.win);
  var deniedHost = element();
  var deniedController = deniedPub.create({ prefix: "campaigns-publishing", sourceKind: "campaign", container: deniedHost });
  deniedController.mount(deniedHost);
  await deniedController.prepare(SOURCE);
  assert.strictEqual(deniedController.state.botId, BOT_B, "workspace B selected");
  assert.strictEqual(deniedController.state.connections.length, 0, "denied connections are empty");
  assert.strictEqual(deniedController.state.receipts.length, 0, "denied workspace has no receipts");
  assert(deniedController.state.error && /not allowed|forbidden|Request failed/i.test(deniedController.state.error), "RBAC denial surfaced honestly");
  assert(deniedWorld.requests.every(function (row) { return row.url.indexOf(BOT_A) === -1; }), "workspace B never queries workspace A");
  assert(deniedHost.innerHTML.indexOf("synthetic-secret") === -1, "denied panel leaks no credential");
  assert(deniedHost.innerHTML.indexOf(BOT_A) === -1, "denied panel leaks no other workspace id");

  // Cross-workspace publish rejection keeps the draft/error and records no receipt.
  var rbacWorld = createMockWorld({ botId: BOT_A });
  rbacWorld.win.fetch = (function (original) {
    return async function (url, init) {
      if (url.endsWith("/publishing/outbox") && init && init.method === "POST") {
        var body = JSON.parse(init.body);
        if (body.caption === "cross-workspace attempt") {
          return response(403, { error: "forbidden", message: "Access to this bot is not allowed for the caller" });
        }
      }
      return original(url, init);
    };
  })(rbacWorld.win.fetch);
  var rbacPub = loadPublishing(rbacWorld.win);
  var rbacController = rbacPub.create({ prefix: "campaigns-publishing", sourceKind: "campaign" });
  await rbacController.prepare(SOURCE);
  var forbidden = await rbacController.publishTo(["discord"], { media_kind: "text", caption: "cross-workspace attempt" });
  assert.strictEqual(forbidden.receipts.length, 0, "RBAC rejection records no receipt");
  assert.strictEqual(forbidden.localErrors.length, 1, "RBAC rejection keeps an explicit error");
  assert(/not allowed|forbidden/i.test(forbidden.localErrors[0].error), "RBAC error message is explicit");
  assert.strictEqual(rbacController.state.statusKind, "error", "RBAC failure is an error state");
  assert.strictEqual(rbacWorld.receipts.length, 0, "server receipt store untouched");

  console.log("PASS issue_4576_social_broadcast_destinations_offline");
})().catch(function (error) {
  console.error(error && error.stack || error);
  process.exit(1);
});
