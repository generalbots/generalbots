"use strict";
// #4579 — offline UI/state checks for the Threads Integrations destination:
// capability limits, OAuth connect note and all ten locale catalogs.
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
        querySelector: function () { return null; }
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

ns.escapeHtml = function (value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
};
ns.text = function (value, fallback) { return value || fallback || ""; };
ns.titleCase = function (value) { return String(value || ""); };

ns.publishingState.capabilities = {
    contract_version: 1,
    providers: [{
        provider_id: "threads",
        display_name: "Threads",
        supports_text: true,
        supports_image: true,
        supports_video: true,
        supports_link: true,
        max_bytes: 1073741824,
        max_caption_chars: 500,
        max_image_bytes: 8388608,
        max_video_bytes: 1073741824,
        max_video_duration_secs: 300,
        min_image_aspect_ratio_milli: 177,
        max_image_aspect_ratio_milli: 4500,
        image_mime_types: ["image/jpeg", "image/png"],
        video_mime_types: ["video/mp4", "video/quicktime"],
        max_attachments: 1,
        async_publish: true,
        auth_kind: "oauth2",
        token_refresh: true,
        requires_connection: true,
        account_selection: ["account"],
        scopes: ["threads_basic", "threads_content_publish"]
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
assert(html.indexOf("Threads") !== -1, "Threads row rendered");
assert(html.indexOf("500 chars") !== -1, "caption character limit rendered");
assert(html.indexOf("Images up to 8.0 MB") !== -1, "image byte limit rendered");
assert(html.indexOf("Video up to 1024.0 MB") !== -1, "video byte limit rendered");
assert(html.indexOf("Video up to 300s") !== -1, "video duration limit rendered");
assert(html.indexOf("Aspect 0.177–4.5") !== -1, "aspect ratio range rendered");
assert(html.indexOf("Image types: image/jpeg, image/png") !== -1, "image types rendered");
assert(html.indexOf("Video types: video/mp4, video/quicktime") !== -1, "video types rendered");
assert(html.indexOf("Up to 1 attachment(s) per post") !== -1, "attachment limit rendered");
assert(html.indexOf("Async upload + polling") !== -1, "container polling rendered");
assert(html.indexOf("Token refresh supported") !== -1, "token refresh rendered");
assert(html.indexOf("Not connected") !== -1, "Threads connection state rendered");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
assert(connectSource.indexOf("integrations-threads-connect-note") !== -1, "Threads connect note wired");
assert(source.indexOf("integrations-threads-publishing-note") !== -1, "Threads detail note wired");

var requiredKeys = [
    "integrations-threads-connect-note",
    "integrations-threads-publishing-note",
    "integrations-publishing-image-limit",
    "integrations-publishing-video-limit",
    "integrations-publishing-video-duration-limit",
    "integrations-publishing-aspect-range",
    "integrations-publishing-image-types",
    "integrations-publishing-video-types",
    "integrations-publishing-attachments-limit"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4579_threads_integrations_offline");
