"use strict";
/* #3495 — contextual Chat for the active buffer. Only the approved path and
 * line range are offered; the snippet itself stays in the app. */
(function (window, document) {
    if (!window.GBAppAssist) return;
    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }
    function activePane() {
        return document.querySelector(".editor-file-textarea:not([hidden])") ||
            document.querySelector(".editor-file-pane:not([hidden]) .editor-file-textarea");
    }
    function range() {
        var pane = activePane();
        if (!pane) return { start: 1, end: 1 };
        var value = pane.value || "";
        var start = value.slice(0, pane.selectionStart || 0).split("\n").length;
        var end = value.slice(0, pane.selectionEnd || 0).split("\n").length;
        return { start: start, end: end };
    }
    function contextLabel() {
        var path = window.vibeFilePath || "";
        if (!path) return "";
        var lines = range();
        return lines.start === lines.end
            ? t("editor-ask-context-line", "{path} · line {line}", { path: path, line: lines.start })
            : t("editor-ask-context-range", "{path} · lines {start}-{end}", {
                path: path, start: lines.start, end: lines.end
            });
    }
    function recheck() {
        var path = window.vibeFilePath || "";
        var project = window.vibeProjectId || "";
        if (!path || !project) return Promise.resolve(false);
        return fetch("/api/vibe/projects/" + encodeURIComponent(project) +
            "/files/content?path=" + encodeURIComponent(path),
            { credentials: "same-origin" }).then(function (res) { return res.ok; })
            .catch(function () { return false; });
    }
    var root = document.querySelector(".editor-container");
    var button = document.getElementById("editor-ask");
    if (!root || !button) return;
    window.GBAppAssist.mount(root, {
        app: "editor",
        appName: t("app-editor-name", "Editor"),
        button: button,
        context: contextLabel(),
        question: t("editor-ask-question", "Explain this change."),
        optIn: true,
        optInLabel: t("editor-use-change-context", "Use the path and line range as context"),
        onOpen: function (api) { api.setContext(contextLabel()); },
        recheck: recheck
    });
})(window, document);
