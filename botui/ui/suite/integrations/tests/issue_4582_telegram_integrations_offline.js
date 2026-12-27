"use strict";
// #4582 — offline UI/state checks for the Telegram Integrations destination:
// bot-token note, manual chat id fallback, picker and all 10 locale catalogs.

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
loadModule("12c_telegram.js");
assert(typeof ns.telegramPickerHtml === "function", "telegram picker exported");
assert(typeof ns.telegramConnectionPath === "function", "telegram picker paths exported");
assert(typeof ns.telegramPickerState === "object", "telegram picker state exported");
assert(typeof ns.loadTelegramChats === "function", "telegram discovery exported");
assert(typeof ns.saveTelegramChat === "function", "telegram selection exported");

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
        provider_id: "telegram",
        display_name: "Telegram",
        supports_text: true,
        supports_image: true,
        supports_video: true,
        supports_link: true,
        max_bytes: 52428800,
        max_caption_chars: 1024,
        max_text_chars: 4096,
        max_image_bytes: 10485760,
        max_video_bytes: 52428800,
        max_video_duration_secs: 0,
        min_image_aspect_ratio_milli: 0,
        max_image_aspect_ratio_milli: 0,
        image_mime_types: ["image/jpeg", "image/png"],
        video_mime_types: ["video/mp4"],
        max_attachments: 1,
        async_publish: false,
        auth_kind: "token",
        token_refresh: false,
        requires_connection: true,
        account_selection: ["channel", "group"],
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
assert(matrixHtml.indexOf("Telegram") !== -1, "Telegram row rendered");
assert(matrixHtml.indexOf("Images up to 10.0 MB") !== -1, "image byte limit rendered");
assert(matrixHtml.indexOf("Video up to 50.0 MB") !== -1, "video byte limit rendered");
assert(matrixHtml.indexOf("1024 chars") !== -1, "caption limit rendered");
assert(matrixHtml.indexOf("Text up to 4096 chars") !== -1, "text limit rendered");
assert(matrixHtml.indexOf("Image types: image/jpeg, image/png") !== -1, "image types rendered");
assert(matrixHtml.indexOf("Video types: video/mp4") !== -1, "video types rendered");
assert(matrixHtml.indexOf("Up to 1 attachment(s) per post") !== -1, "attachment limit rendered");
assert(matrixHtml.indexOf("Not connected") !== -1, "Telegram connection state rendered");

assert.strictEqual(
    ns.telegramConnectionPath("conn-1", "/telegram/chats"),
    "/api/bots/bot-1/integration-connections/conn-1/telegram/chats",
    "telegram chats endpoint path"
);
assert.strictEqual(
    ns.telegramConnectionPath("conn-1", "/telegram/chat"),
    "/api/bots/bot-1/integration-connections/conn-1/telegram/chat",
    "telegram chat selection endpoint path"
);

var emptyHtml = ns.telegramPickerHtml(null, ns.telegramPickerState);
assert(emptyHtml.indexOf("Connect a Telegram bot token") !== -1, "disconnected picker guidance");

var botHtml = ns.telegramPickerHtml({
    id: "conn-bot",
    provider_slug: "telegram",
    configuration: { chat_id: "-1001234567890" }
}, {
    chats: [
        { id: "-1001234567890", type: "channel", title: "Announcements" },
        { id: "-1009876543210", type: "supergroup", title: "Community" }
    ],
    chatId: "-1001234567890",
    manual: "-1001111111111",
    loading: false,
    saving: false,
    status: "",
    error: ""
});
assert(botHtml.indexOf('data-telegram-load="conn-bot"') !== -1, "chat load button rendered");
assert(botHtml.indexOf('data-telegram-chat="conn-bot"') !== -1, "chat picker rendered");
assert(botHtml.indexOf('data-telegram-chat-input="conn-bot"') !== -1, "manual chat id input rendered");
assert(botHtml.indexOf('data-telegram-save="conn-bot"') !== -1, "chat save button rendered");
assert(botHtml.indexOf("Announcements") !== -1, "channel option rendered");
assert(botHtml.indexOf("Community") !== -1, "group option rendered");
assert(botHtml.indexOf("Selected chat: -1001234567890") !== -1, "saved chat shown");
assert(botHtml.indexOf("-1001111111111") !== -1, "manual chat value rendered");

var connectSource = fs.readFileSync(path.join(integrationsDir, "modules", "03b_connect_form.js"), "utf8");
var publishingSource = fs.readFileSync(path.join(integrationsDir, "modules", "12_publishing.js"), "utf8");
var htmlSource = fs.readFileSync(path.join(integrationsDir, "integrations.html"), "utf8");
assert(connectSource.indexOf("integrations-telegram-connect-note") !== -1, "Telegram connect note wired");
assert(publishingSource.indexOf("integrations-telegram-publishing-note") !== -1, "Telegram detail note wired");
assert(publishingSource.indexOf("integrations-publishing-text-limit") !== -1, "text limit key wired");
assert(htmlSource.indexOf("/suite/integrations/modules/12c_telegram.js") !== -1, "Telegram picker module loaded");

var requiredKeys = [
    "integrations-publishing-text-limit",
    "integrations-telegram-connect-note",
    "integrations-telegram-publishing-note",
    "integrations-telegram-picker-title",
    "integrations-telegram-picker-desc",
    "integrations-telegram-picker-connect-first",
    "integrations-telegram-picker-chat",
    "integrations-telegram-picker-chat-id",
    "integrations-telegram-picker-load",
    "integrations-telegram-picker-loading",
    "integrations-telegram-picker-save",
    "integrations-telegram-picker-saving",
    "integrations-telegram-picker-saved",
    "integrations-telegram-picker-error",
    "integrations-telegram-picker-no-chats",
    "integrations-telegram-picker-select-chat",
    "integrations-telegram-picker-selected"
];
locales.forEach(function (locale) {
    var catalog = fs.readFileSync(path.join(suiteDir, "..", "..", "..", "botlib", "locales", locale, "integrations.ftl"), "utf8");
    requiredKeys.forEach(function (key) {
        assert(catalog.indexOf(key + " =") !== -1, locale + " missing key " + key);
    });
});
console.log("PASS issue_4582_telegram_integrations_offline");
