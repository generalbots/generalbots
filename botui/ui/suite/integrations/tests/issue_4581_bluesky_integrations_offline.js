"use strict";
// #4581 — offline UI/state checks for Bluesky Integrations connection and
// publishing capability limits. No browser, network or live credentials.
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

assert.strictEqual(typeof ns.escapeHtml, "undefined", "escapeHtml supplied by host namespace");
ns.escapeHtml = function (value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
};
ns.text = function (value, fallback) { return value || fallback || ""; };
ns.titleCase = function (value) { return String(value || ""); };

ns.publishingState.capabilities = {
    contract_version: 1,
    providers: [{
        provider_id: "bluesky",
        display_name: "Bluesky",
        supports_text: true,
        supports_image: true,
        supports_video: true,
        supports_link: true,
        max_bytes: 300000000,
        max_caption_chars: 300,
        max_image_bytes: 1000000,
        max_video_bytes: 300000000,
        max_video_duration_secs: 180,
        min_image_aspect_ratio_milli: 50,
        max_image_aspect_ratio_milli: 20000,
        async_publish: true,
        auth_kind: "protocol",
        token_refresh: false,
        requires_connection: true,
        account_selection: ["account"],
        scopes: []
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
assert(html.indexOf("Images up to") !== -1, "image byte limit rendered");
assert(html.indexOf("Video up to") !== -1, "video byte limit rendered");
assert(html.indexOf("Video up to 180s") !== -1, "video duration limit rendered");
assert(html.indexOf("Aspect 0.05–20") !== -1, "aspect ratio range rendered");
assert(html.indexOf("Links + facets") !== -1, "link facet capability rendered");
assert(html.indexOf("Async upload + polling") !== -1, "video polling rendered");
assert(html.indexOf("Not connected") !== -1, "Bluesky publishing connection state rendered");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
assert(connectSource.indexOf("integrations-bluesky-connect-note") !== -1, "Bluesky connect note wired");
assert(publishingSource.indexOf("integrations-bluesky-publishing-note") !== -1, "Bluesky detail note wired");

var requiredKeys = [
    "integrations-bluesky-connect-note",
    "integrations-bluesky-publishing-note",
    "integrations-publishing-image-limit",
    "integrations-publishing-video-limit",
    "integrations-publishing-video-duration-limit",
    "integrations-publishing-aspect-range",
    "integrations-publishing-link-facets"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4581_bluesky_integrations_offline");
