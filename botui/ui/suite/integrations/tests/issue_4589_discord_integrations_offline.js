"use strict";
// #4589 — offline UI/state checks for the Discord Integrations destination:
// connection note, explicit capability limits, channel picker and all 10 locales.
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
loadModule("12b_discord.js");
assert(typeof ns.renderPublishingPanel === "function", "publishing panel exported");
assert(typeof ns.discordPickerHtml === "function", "discord picker exported");
assert(typeof ns.discordConnectionPath === "function", "discord picker paths exported");
assert(typeof ns.discordPickerState === "object", "discord picker state exported");

ns.escapeHtml = function (value) {
    return String(value === null || value === undefined ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
};
ns.text = function (value, fallback) { return value || fallback || ""; };
ns.titleCase = function (value) { return String(value || ""); };
ns.context = { botId: "bot-1" };

ns.publishingState.capabilities = {
    contract_version: 1,
    providers: [{
        provider_id: "discord",
        display_name: "Discord",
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
        image_mime_types: ["image/png", "image/jpeg", "image/gif", "image/webp"],
        video_mime_types: ["video/mp4", "video/webm"],
        max_attachments: 1,
        async_publish: false,
        auth_kind: "token",
        token_refresh: false,
        requires_connection: true,
        account_selection: ["channel", "guild"],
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
var matrixHtml = host.innerHTML;
assert(matrixHtml.indexOf("Discord") !== -1, "Discord row rendered");
assert(matrixHtml.indexOf("Images up to 10.0 MB") !== -1, "image byte limit rendered");
assert(matrixHtml.indexOf("Video up to 10.0 MB") !== -1, "video byte limit rendered");
assert(matrixHtml.indexOf("2000 chars") !== -1, "text character limit rendered");
assert(matrixHtml.indexOf("Image types: image/png, image/jpeg, image/gif, image/webp") !== -1, "image types rendered");
assert(matrixHtml.indexOf("Video types: video/mp4, video/webm") !== -1, "video types rendered");
assert(matrixHtml.indexOf("Up to 1 attachment(s) per post") !== -1, "attachment limit rendered");
assert(matrixHtml.indexOf("Not connected") !== -1, "Discord connection state rendered");

assert.strictEqual(
    ns.discordConnectionPath("conn-1", "/discord/guilds"),
    "/api/bots/bot-1/integration-connections/conn-1/discord/guilds",
    "discord guild endpoint path"
);
assert.strictEqual(
    ns.discordConnectionPath("conn-1", "/discord/channel"),
    "/api/bots/bot-1/integration-connections/conn-1/discord/channel",
    "discord channel selection endpoint path"
);

var webhookHtml = ns.discordPickerHtml({
    id: "conn-webhook",
    provider_slug: "discord",
    configuration: { auth_mode: "webhook", channel_id: "222222222222222222" }
}, { guilds: [], channels: [], guildId: "", channelId: "" });
assert(webhookHtml.indexOf("fixed channel") !== -1, "webhook picker explains fixed channel");
assert(webhookHtml.indexOf("Selected channel: 222222222222222222") !== -1, "webhook selected channel shown");
assert(webhookHtml.indexOf("data-discord-load") === -1, "webhook picker has no guild discovery");

var botHtml = ns.discordPickerHtml({
    id: "conn-bot",
    provider_slug: "discord",
    configuration: { auth_mode: "bot", guild_id: "111111111111111111", channel_id: "222222222222222222" }
}, {
    guilds: [{ id: "111111111111111111", name: "Community" }],
    channels: [{ id: "222222222222222222", name: "announcements" }],
    guildId: "111111111111111111",
    channelId: "222222222222222222",
    loading: false,
    saving: false,
    status: "",
    error: ""
});
assert(botHtml.indexOf('data-discord-load="conn-bot"') !== -1, "guild load button rendered");
assert(botHtml.indexOf('data-discord-guild="conn-bot"') !== -1, "guild picker rendered");
assert(botHtml.indexOf('data-discord-channel="conn-bot"') !== -1, "channel picker rendered");
assert(botHtml.indexOf('data-discord-save="conn-bot"') !== -1, "channel save button rendered");
assert(botHtml.indexOf("Community") !== -1, "guild option rendered");
assert(botHtml.indexOf("#announcements") !== -1, "channel option rendered");
assert(botHtml.indexOf("Selected channel: 222222222222222222") !== -1, "saved channel shown");

var emptyHtml = ns.discordPickerHtml(null, ns.discordPickerState);
assert(emptyHtml.indexOf("Connect a Discord bot token") !== -1, "disconnected picker guidance");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
var htmlSource = fs.readFileSync(path.join(integrationsDir, "integrations.html"), "utf8");
assert(connectSource.indexOf("integrations-discord-connect-note") !== -1, "Discord connect note wired");
assert(publishingSource.indexOf("integrations-discord-publishing-note") !== -1, "Discord detail note wired");
assert(publishingSource.indexOf("integrations-publishing-image-types") !== -1, "image types limit wired");
assert(publishingSource.indexOf("integrations-publishing-video-types") !== -1, "video types limit wired");
assert(htmlSource.indexOf("/suite/integrations/modules/12b_discord.js") !== -1, "Discord picker module loaded");

var requiredKeys = [
    "integrations-discord-connect-note",
    "integrations-discord-publishing-note",
    "integrations-discord-picker-title",
    "integrations-discord-picker-desc",
    "integrations-discord-picker-connect-first",
    "integrations-discord-picker-guild",
    "integrations-discord-picker-channel",
    "integrations-discord-picker-load",
    "integrations-discord-picker-loading",
    "integrations-discord-picker-save",
    "integrations-discord-picker-saving",
    "integrations-discord-picker-saved",
    "integrations-discord-picker-error",
    "integrations-discord-picker-webhook-fixed",
    "integrations-discord-picker-no-guilds",
    "integrations-discord-picker-no-channels",
    "integrations-discord-picker-select-guild",
    "integrations-discord-picker-select-channel",
    "integrations-discord-picker-selected",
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
console.log("PASS issue_4589_discord_integrations_offline");
