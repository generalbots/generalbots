"use strict";

var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");

var root = path.resolve(__dirname, "../../../..");
var locales = ["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
var badgePath = "botui/ui/suite/drive/modules/06_file_badge.js";
var convPath = "botui/ui/suite/drive/modules/05_files_conversation.js";
var htmlPath = "botui/ui/suite/drive/drive.html";
var loaderPath = "botui/ui/suite/drive/drive-module-loader.js";
var initPath = "botui/ui/suite/drive/modules/99_init.js";
var composerPath = "botui/ui/suite/assistant/modules/05_composer.js";

function read(rel) { return fs.readFileSync(path.join(root, rel), "utf8"); }

function catalogs() {
    var all = {};
    locales.forEach(function (loc) {
        var dir = path.join(root, "botlib/locales", loc);
        all[loc] = fs.readdirSync(dir).filter(function (f) { return /\.ftl$/.test(f); })
            .map(function (f) { return fs.readFileSync(path.join(dir, f), "utf8"); }).join("\n");
    });
    return all;
}

function assertKeyInAll(localesText, key, where) {
    locales.forEach(function (loc) {
        var pattern = new RegExp("^" + key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*=", "m");
        assert(pattern.test(localesText[loc]), where + ": missing i18n key " + key + " in " + loc);
    });
}

var all = catalogs();

var jsKeys = [
    "sidebar-conversations", "email-attachments", "chat-no-conversations-yet",
    "drive-state-no-recent-files", "action-download", "drive-loading-files",
    "chat-parity-attach-download-failed", "drive-list-error-title"
];
jsKeys.forEach(function (key) { assertKeyInAll(all, key, "JS"); });

var html = read(htmlPath);
var dataAttr = "data-" + "i18n";
["sidebar-conversations", "email-attachments"].forEach(function (key) {
    var pattern = new RegExp(dataAttr + '="' + key + '"');
    assert(pattern.test(html), "HTML: missing data-i18n attribute for " + key);
    assertKeyInAll(all, key, "HTML");
});

var loader = read(loaderPath);
assert(loader.indexOf("/suite/drive/modules/06_file_badge.js") >= 0, "loader: badge module");
assert(loader.indexOf("/suite/drive/modules/05_files_conversation.js") >= 0, "loader: conversation module");
var events = read("botui/ui/suite/drive/modules/07_events.js");
assert(events.indexOf('case "conversations":') >= 0, "click: opens conversations tab");
assert(events.indexOf('case "attachments":') >= 0, "click: opens attachments tab");
var init = read(initPath);
assert(init.indexOf('case "conversations":') >= 0, "init: restores conversations tab");
assert(init.indexOf('case "attachments":') >= 0, "init: restores attachments tab");

function sandbox(extra) {
    var scope = {
        window: {}, document: { addEventListener: function () {}, getElementById: function () { return null; } },
        sessionStorage: { getItem: function () { return null; } },
        localStorage: { getItem: function () { return null; } },
        escapeHtml: function (s) { return String(s); },
        console: console
    };
    Object.keys(extra || {}).forEach(function (k) { scope[k] = extra[k]; });
    scope.window = Object.assign(scope.window, (extra || {}).window || {});
    vm.createContext(scope);
    return scope;
}

var badgeScope = sandbox({ renderFiles: function () {} });
vm.runInContext(read(badgePath), badgeScope, { filename: badgePath });
var badge = badgeScope.driveFileBadge;
assert(/DOC/.test(badge("report.docx", false)), "docx badge says DOC");
assert(/XLS/.test(badge("plan.xlsx", false)), "xlsx badge says XLS");
assert(/PDF/.test(badge("a.pdf", false)), "pdf badge says PDF");
assert(/drive-file-badge-danger/.test(badge("a.pdf", false)), "pdf tone");
assert(/drive-file-badge-image/.test(badge("pic.png", false)), "image tone");
assert(/drive-file-badge-dir/.test(badge("folder", true)), "folder badge");
assert(!/undefined/.test(badge("noext", false)), "no undefined in badge");

var convScope = sandbox({});
vm.runInContext(read(convPath), convScope, { filename: convPath });
var title = convScope.driveConversationTitle;
assert.strictEqual(title("quarterly-report-1a2b3c4d"), "quarterly report", "slug + id8");
assert.strictEqual(title("conversation-1a2b3c4d"), "Conversations", "id-only falls back to tab label");
assert.strictEqual(title("budget-2026"), "budget 2026", "slug without id");

var conv = read(convPath);
assert(conv.indexOf('/list?" + driveListParams(root)') >= 0, "conversation folders use /api/files/list");
assert(conv.indexOf("/api/chat/history/sessions?") >= 0, "attachments use chat history");
assert(conv.indexOf("/api/chat/attachments/preview?download=1") >= 0, "inbox download uses chat preview");

// #3256: the assistant's static Drive action must fail closed when the
// compiled feature is absent, while remaining keyboard reachable when it is
// present. Exercise the shipped function body in a tiny DOM-compatible stub
// so this regression stays runnable in Node and browser harnesses alike.
var composer = read(composerPath);
var syncMatch = composer.match(/function syncDriveButton\(button\) \{[\s\S]*?\n    \}/);
assert(syncMatch, "assistant composer: Drive feature gate exists");
function makeSyncDriveButton(features) {
    return new Function("A", "return (function () {\n" + syncMatch[0] +
        "\nreturn syncDriveButton;\n})();")({ compiledFeatures: features });
}
function fakeDriveButton() {
    return {
        hidden: false,
        tabIndex: 0,
        attrs: {},
        setAttribute: function (key, value) { this.attrs[key] = value; }
    };
}
var unavailableDrive = fakeDriveButton();
makeSyncDriveButton([])(unavailableDrive);
assert.strictEqual(unavailableDrive.hidden, true, "Drive action hidden without compiled Drive feature");
assert.strictEqual(unavailableDrive.tabIndex, -1, "unavailable Drive action removed from tab order");
assert.strictEqual(unavailableDrive.attrs["aria-hidden"], "true", "unavailable Drive action is aria-hidden");
var availableDrive = fakeDriveButton();
makeSyncDriveButton(["drive"])(availableDrive);
assert.strictEqual(availableDrive.hidden, false, "Drive action visible with compiled Drive feature");
assert.strictEqual(availableDrive.tabIndex, 0, "available Drive action is keyboard reachable");
assert.strictEqual(availableDrive.attrs["aria-hidden"], "false", "available Drive action is exposed to assistive tech");

console.log("webtest-drive-assistant-parity: all assertions passed");
