"use strict";
// #4588 — offline UI/state checks for the Reddit Integrations destination:
// capability limits, explicit video rejection, connect/publishing notes,
// subreddit picker, endpoint wiring and all ten locale catalogs.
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
loadModule("12e_reddit.js");
assert(typeof ns.redditPickerHtml === "function", "Reddit picker exported");
assert(typeof ns.redditConnectionPath === "function", "Reddit paths exported");
assert(typeof ns.loadRedditSubreddits === "function", "Reddit subreddit loader exported");
assert(typeof ns.saveRedditSubreddit === "function", "Reddit subreddit saver exported");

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
        provider_id: "reddit",
        display_name: "Reddit",
        supports_text: true,
        supports_image: true,
        supports_video: false,
        supports_link: true,
        max_bytes: 20971520,
        max_caption_chars: 300,
        max_image_bytes: 20971520,
        max_video_bytes: 0,
        max_video_duration_secs: 0,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: ["image/png", "image/jpeg", "image/gif"],
        video_mime_types: [],
        max_attachments: 1,
        async_publish: false,
        auth_kind: "oauth2",
        token_refresh: true,
        requires_connection: true,
        account_selection: ["subreddit"],
        scopes: ["identity", "read", "submit", "mysubreddits"]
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
assert(html.indexOf("Reddit") !== -1, "Reddit row rendered");
assert(html.indexOf("300 chars") !== -1, "title limit rendered");
assert(html.indexOf("Images up to 20.0 MB") !== -1, "image limit rendered");
assert(html.indexOf("Image types: image/png, image/jpeg, image/gif") !== -1, "image types rendered");
assert(html.indexOf("subreddit") !== -1, "subreddit target rendered");
assert(html.indexOf("Token refresh supported") !== -1, "Reddit refresh support rendered");
assert(html.indexOf("Video") === -1, "video is not advertised in the media chips");
assert(html.indexOf("Not connected") !== -1, "connection state rendered");

var emptyHtml = ns.redditPickerHtml(null, ns.redditPickerState);
assert(emptyHtml.indexOf("Connect Reddit") !== -1, "disconnected picker guidance");

var picker = ns.redditPickerHtml({
    id: "conn-reddit",
    provider_slug: "reddit",
    configuration: { subreddit: "rust" }
}, {
    subreddits: [
        { id: "rust", name: "rust", title: "The Rust Programming Language" },
        { id: "generalbots", name: "generalbots", title: "General Bots" }
    ],
    subreddit: "rust",
    loading: false,
    saving: false,
    status: "",
    error: ""
});
assert(picker.indexOf('data-reddit-load="conn-reddit"') !== -1, "load subreddits button rendered");
assert(picker.indexOf('data-reddit-subreddit="conn-reddit"') !== -1, "subreddit select rendered");
assert(picker.indexOf('data-reddit-save="conn-reddit"') !== -1, "save subreddit button rendered");
assert(picker.indexOf("r/rust") !== -1 && picker.indexOf("r/generalbots") !== -1, "subreddit options rendered");
assert(picker.indexOf("Selected subreddit: r/rust") !== -1, "selected subreddit shown");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
var htmlSource = fs.readFileSync(path.join(integrationsDir, "integrations.html"), "utf8");
assert(connectSource.indexOf("integrations-reddit-connect-note") !== -1, "Reddit connect note wired");
assert(publishingSource.indexOf("integrations-reddit-publishing-note") !== -1, "Reddit publishing note wired");
assert(htmlSource.indexOf("/suite/integrations/modules/12e_reddit.js") !== -1, "Reddit picker module loaded");

var requiredKeys = [
    "integrations-reddit-connect-note",
    "integrations-reddit-publishing-note",
    "integrations-reddit-picker-title",
    "integrations-reddit-picker-desc",
    "integrations-reddit-picker-connect-first",
    "integrations-reddit-picker-subreddit",
    "integrations-reddit-picker-load",
    "integrations-reddit-picker-loading",
    "integrations-reddit-picker-save",
    "integrations-reddit-picker-saving",
    "integrations-reddit-picker-saved",
    "integrations-reddit-picker-error",
    "integrations-reddit-picker-no-subreddits",
    "integrations-reddit-picker-select",
    "integrations-reddit-picker-selected"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4588_reddit_integrations_offline");
