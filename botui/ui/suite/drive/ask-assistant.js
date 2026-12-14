"use strict";
/* #3494 — contextual Chat for a Drive selection. Only short display names are
 * attached; storage URLs and file bodies never leave the app. */
(function (window, document) {
    if (!window.GBAppAssist) return;
    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }
    function drive() {
        return window.DriveModule || null;
    }
    function selectedNames() {
        var module = drive();
        var selection = module && module.selectedFiles;
        if (!selection || !selection.size) return [];
        return Array.from(selection).map(function (path) {
            return String(path || "").split("/").filter(Boolean).pop();
        }).filter(Boolean);
    }
    function contextLabel() {
        var names = selectedNames();
        if (!names.length) return "";
        var shown = names.slice(0, 5).join(", ");
        return names.length > 5
            ? t("drive-assist-context-more", "{names} (+{count} more)", { names: shown, count: names.length - 5 })
            : shown;
    }
    function recheck() {
        var names = selectedNames();
        if (!names.length) return Promise.resolve(true);
        var module = drive();
        if (!module) return Promise.resolve(false);
        var params = new URLSearchParams();
        params.set("bucket", module.getEffectiveBucket() || module.getCurrentBucket() || "");
        if (module.getCurrentPath()) params.set("path", module.getCurrentPath());
        params.set("scope", module.getCurrentScope() || "bot");
        return window.apiRequest("/list?" + params.toString()).then(function (files) {
            var live = {};
            (files || []).forEach(function (file) { live[file.name] = true; });
            return names.every(function (name) { return !!live[name]; });
        }).catch(function () { return false; });
    }
    var root = document.getElementById("drive-app");
    var button = document.getElementById("drive-ask-assistant");
    if (!root || !button) return;
    window.GBAppAssist.mount(root, {
        app: "drive",
        appName: t("app-drive-name", "Drive"),
        button: button,
        context: contextLabel(),
        question: t("drive-assist-question", "How should I organize this selection?"),
        optIn: false,
        onOpen: function (api) {
            api.setContext(contextLabel());
        },
        recheck: recheck
    });
})(window, document);
