"use strict";
// #4583 — offline UI/state checks for the Google Business Profile Integrations
// destination: capability limits, explicit video gap, connect/publishing notes,
// account/location picker, endpoint wiring and all ten locale catalogs.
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
var ns = sandbox.window.GBIntegrationsCatalog;

function loadModule(name) {
    var source = fs.readFileSync(path.join(integrationsDir, "modules", name), "utf8");
    vm.runInContext(source, sandbox, { filename: name });
}

loadModule("12_publishing.js");
loadModule("12d_google_business.js");
assert(typeof ns.googleBusinessPickerHtml === "function", "Google Business picker exported");
assert(typeof ns.googleBusinessConnectionPath === "function", "Google Business paths exported");
assert(typeof ns.loadGoogleBusinessAccounts === "function", "Google Business account loader exported");
assert(typeof ns.saveGoogleBusinessLocation === "function", "Google Business location saver exported");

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
        provider_id: "google_business_profile",
        display_name: "Google Business Profile",
        supports_text: true,
        supports_image: true,
        supports_video: false,
        supports_link: true,
        max_bytes: 5242880,
        max_caption_chars: 1500,
        max_image_bytes: 5242880,
        max_video_bytes: 0,
        max_video_duration_secs: 0,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: ["image/jpeg", "image/png"],
        video_mime_types: [],
        max_attachments: 1,
        async_publish: false,
        auth_kind: "oauth2",
        token_refresh: true,
        requires_connection: true,
        account_selection: ["account", "location"],
        scopes: ["https://www.googleapis.com/auth/business.manage"]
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
assert(html.indexOf("Google Business Profile") !== -1, "profile row rendered");
assert(html.indexOf("1500 chars") !== -1, "caption limit rendered");
assert(html.indexOf("Images up to 5.0 MB") !== -1, "image limit rendered");
assert(html.indexOf("Image types: image/jpeg, image/png") !== -1, "image types rendered");
assert(html.indexOf("account, location") !== -1, "target selectors rendered");
assert(html.indexOf("Video") === -1, "video is not advertised in the media chips");
assert(html.indexOf("Not connected") !== -1, "connection state rendered");

var agent = ns.googleBusinessPickerHtml(null, ns.googleBusinessPickerState);
assert(agent.indexOf("Connect Google Business Profile") !== -1, "disconnected picker guidance");

var picker = ns.googleBusinessPickerHtml({
    id: "conn-gbp",
    provider_slug: "google_business_profile",
    configuration: { account_id: "111222333", location_id: "444555666", location_title: "Fixture Downtown" }
}, {
    accounts: [{ id: "111222333", name: "Fixture Account" }],
    locations: [{ id: "444555666", title: "Fixture Downtown", address: "1 Main St" }],
    accountId: "111222333",
    locationId: "444555666",
    loading: false,
    saving: false,
    status: "",
    error: ""
});
assert(picker.indexOf('data-gbp-load="conn-gbp"') !== -1, "load accounts button rendered");
assert(picker.indexOf('data-gbp-account="conn-gbp"') !== -1, "account select rendered");
assert(picker.indexOf('data-gbp-location="conn-gbp"') !== -1, "location select rendered");
assert(picker.indexOf('data-gbp-save="conn-gbp"') !== -1, "save location button rendered");
assert(picker.indexOf("Fixture Account") !== -1, "account option rendered");
assert(picker.indexOf("Fixture Downtown") !== -1, "location option rendered");
assert(picker.indexOf("Selected location: Fixture Downtown") !== -1, "selected location shown");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
var htmlSource = fs.readFileSync(path.join(integrationsDir, "integrations.html"), "utf8");
assert(connectSource.indexOf("integrations-google-business-connect-note") !== -1, "Google Business connect note wired");
assert(publishingSource.indexOf("integrations-google-business-publishing-note") !== -1, "Google Business publishing note wired");
assert(htmlSource.indexOf("/suite/integrations/modules/12d_google_business.js") !== -1, "Google Business picker module loaded");

var requiredKeys = [
    "integrations-google-business-connect-note",
    "integrations-google-business-publishing-note",
    "integrations-google-business-picker-title",
    "integrations-google-business-picker-desc",
    "integrations-google-business-picker-connect-first",
    "integrations-google-business-picker-account",
    "integrations-google-business-picker-location",
    "integrations-google-business-picker-load",
    "integrations-google-business-picker-loading",
    "integrations-google-business-picker-save",
    "integrations-google-business-picker-saving",
    "integrations-google-business-picker-saved",
    "integrations-google-business-picker-error",
    "integrations-google-business-picker-no-accounts",
    "integrations-google-business-picker-no-locations",
    "integrations-google-business-picker-select-account",
    "integrations-google-business-picker-select-location",
    "integrations-google-business-picker-selected"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4583_google_business_profile_integrations_offline");
