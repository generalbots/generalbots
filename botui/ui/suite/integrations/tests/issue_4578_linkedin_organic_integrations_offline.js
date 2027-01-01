"use strict";
// #4578 — offline UI/state checks for the LinkedIn Organic Integrations
// destination: capability limits, OAuth connect note, publishing note and all
// ten locale catalogs. No browser, network or live credentials.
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
        provider_id: "linkedin_organic",
        display_name: "LinkedIn Organic",
        supports_text: true,
        supports_image: true,
        supports_video: true,
        supports_link: true,
        max_bytes: 5368709120,
        max_caption_chars: 3000,
        max_image_bytes: 10485760,
        max_video_bytes: 5368709120,
        max_video_duration_secs: 900,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: ["image/png", "image/jpeg", "image/gif"],
        video_mime_types: ["video/mp4"],
        max_attachments: 1,
        async_publish: true,
        auth_kind: "oauth2",
        token_refresh: true,
        requires_connection: true,
        account_selection: ["member", "page"],
        scopes: ["openid", "profile", "email", "w_member_social", "r_organization_social", "w_organization_social", "r_organization_admin"]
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
assert(html.indexOf("LinkedIn Organic") !== -1, "LinkedIn Organic row rendered");
assert(html.indexOf("3000 chars") !== -1, "LinkedIn caption limit rendered");
assert(html.indexOf("Images up to 10.0 MB") !== -1, "LinkedIn image byte limit rendered");
assert(html.indexOf("Video up to 5120.0 MB") !== -1, "LinkedIn video byte limit rendered");
assert(html.indexOf("Video up to 900s") !== -1, "LinkedIn video duration rendered");
assert(html.indexOf("Image types: image/png, image/jpeg, image/gif") !== -1, "LinkedIn image types rendered");
assert(html.indexOf("Token refresh supported") !== -1, "LinkedIn refresh support rendered");
assert(html.indexOf("member, page") !== -1, "LinkedIn member/page targets rendered");
assert(html.indexOf("Not connected") !== -1, "LinkedIn connection state rendered");
assert(html.indexOf("No token refresh") === -1, "LinkedIn is not shown as non-refreshing");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
assert(connectSource.indexOf("integrations-linkedin-organic-connect-note") !== -1, "LinkedIn connect note wired");
assert(source.indexOf("integrations-linkedin-organic-publishing-note") !== -1, "LinkedIn detail note wired");
assert(connectSource.indexOf("linkedin_organic") !== -1, "LinkedIn provider note mapping wired");

var requiredKeys = [
    "integrations-linkedin-organic-connect-note",
    "integrations-linkedin-organic-publishing-note"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4578_linkedin_organic_integrations_offline");
