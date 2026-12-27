"use strict";
// #4587 — offline UI/state checks for the Mastodon Integrations destination:
// capability limits, connection notes, account verification endpoint wiring
// and all 10 locale catalogs. No browser, network or live credentials.
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var assert = require("assert");

var suiteDir = path.resolve(__dirname, "..", "..");
var integrationsDir = path.join(suiteDir, "integrations");
var locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function element() {
    return {
        innerHTML: "",
        textContent: "",
        attrs: {},
        setAttribute: function (name, value) { this.attrs[name] = value; },
        querySelector: function () { return null; },
        querySelectorAll: function () { return []; }
    };
}

var sandbox = {
    window: {},
    console: console,
    document: {
        readyState: "complete",
        addEventListener: function () {},
        querySelectorAll: function () { return []; },
        querySelector: function () { return null; }
    }
};
sandbox.window.GBIntegrationsCatalog = {};
sandbox.window.confirm = function () { return false; };
vm.createContext(sandbox);
var source = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
vm.runInContext(source, sandbox, { filename: "12_publishing.js" });
var ns = sandbox.window.GBIntegrationsCatalog;
assert(ns && typeof ns.renderPublishingPanel === "function", "publishing panel exported");
assert(typeof ns.publishingState === "object", "publishing state exported");
assert(typeof ns.loadMastodonAccount === "function", "Mastodon account loader exported");

ns.escapeHtml = function (value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
};
ns.text = function (value, fallback) { return value || fallback || ""; };
ns.titleCase = function (value) { return String(value || ""); };
ns.context = { botId: "bot-1" };

ns.publishingState.capabilities = {
    contract_version: 1,
    providers: [{
        provider_id: "mastodon",
        display_name: "Mastodon",
        supports_text: true,
        supports_image: true,
        supports_video: true,
        supports_link: true,
        max_bytes: 16777216,
        max_caption_chars: 500,
        max_image_bytes: 16777216,
        max_video_bytes: 16777216,
        max_video_duration_secs: 0,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: ["image/png", "image/jpeg", "image/gif", "image/webp"],
        video_mime_types: ["video/mp4", "video/webm", "video/quicktime"],
        max_attachments: 1,
        async_publish: true,
        auth_kind: "token",
        token_refresh: false,
        requires_connection: true,
        account_selection: ["account"],
        scopes: ["read:accounts", "read:statuses", "write:media", "write:statuses"]
    }]
};
ns.publishingState.connections = [];
ns.publishingState.status = "ready";
ns.publishingState.error = "";
var host = element();
var status = element();
host.querySelector = function (selector) {
    if (selector === "[data-publishing-matrix]") return host;
    if (selector === "[data-publishing-status]") return status;
    return null;
};
ns.renderPublishingPanel(host);
var html = host.innerHTML;
assert(html.indexOf("Mastodon") !== -1, "Mastodon row rendered");
assert(html.indexOf("Images up to 16.0 MB") !== -1, "image byte limit rendered");
assert(html.indexOf("Video up to 16.0 MB") !== -1, "video byte limit rendered");
assert(html.indexOf("500 chars") !== -1, "text character limit rendered");
assert(html.indexOf("Image types: image/png, image/jpeg, image/gif, image/webp") !== -1, "image types rendered");
assert(html.indexOf("Video types: video/mp4, video/webm, video/quicktime") !== -1, "video types rendered");
assert(html.indexOf("Up to 1 attachment(s) per post") !== -1, "attachment limit rendered");
assert(html.indexOf("Async upload + polling") !== -1, "media polling rendered");
assert(html.indexOf("Not connected") !== -1, "Mastodon connection state rendered");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
assert(connectSource.indexOf("integrations-mastodon-connect-note") !== -1, "Mastodon connect note wired");
assert(publishingSource.indexOf("integrations-mastodon-publishing-note") !== -1, "Mastodon publishing note wired");
assert(publishingSource.indexOf("integrations-mastodon-account-label") !== -1, "Mastodon account label wired");
assert(publishingSource.indexOf("/mastodon/account") !== -1, "Mastodon account endpoint wired");

var requiredKeys = [
    "integrations-mastodon-connect-note",
    "integrations-mastodon-publishing-note",
    "integrations-mastodon-account-label",
    "integrations-mastodon-account-error"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4587_mastodon_integrations_offline");
