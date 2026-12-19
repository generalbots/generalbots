"use strict";
/* #3495 / #4505 — contextual Chat for the active buffer of this Editor window.
 * The panel binds to the window root and disposes its listener with the window. */
(function (window, document) {
    if (!window.GBAppAssist) return;
    var RT = window.GBEditorRuntime || null;
    var moduleRoot = RT ? RT.scriptRoot() : ((document.currentScript && document.currentScript.closest)
        ? document.currentScript.closest('[id^="window-body-"]') : null);

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function rootOf(el) {
        if (RT) return RT.resolveRoot(el || moduleRoot);
        var node = el && el.nodeType ? el : (el && el.target ? el.target : null);
        if (node && node.closest) {
            return node.closest('[id^="window-body-"]') || node.closest(".editor-container") || node;
        }
        return moduleRoot || document;
    }

    function editorInstance(root) {
        var E = window.GBEditorChanges;
        if (!E || typeof E.instanceFor !== "function") return null;
        var instance = E.instanceFor(root);
        if (!instance) return null;
        var scope = instance.scope || root;
        if (scope && root && scope !== root && root.contains && !root.contains(scope) && !scope.contains(root)) {
            return null;
        }
        return instance;
    }

    function paneQuery(root, selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }

    function activeSurface(root) {
        var instance = editorInstance(root);
        if (instance && instance.buffers && typeof instance.activePath === "function" &&
            typeof instance.selectionOf === "function") {
            var buffer = instance.buffers[instance.activePath()];
            if (buffer) {
                return { value: buffer.value || "", selection: instance.selectionOf(buffer) };
            }
        }
        var pane = paneQuery(root, ".editor-file-pane:not([hidden]) .editor-file-textarea");
        if (!pane) return null;
        return {
            value: pane.value || "",
            selection: { start: pane.selectionStart || 0, end: pane.selectionEnd || 0 }
        };
    }

    function range(root) {
        var surface = activeSurface(root);
        if (!surface) return { start: 1, end: 1 };
        var value = surface.value || "";
        var start = value.slice(0, surface.selection.start || 0).split("\n").length;
        var end = value.slice(0, surface.selection.end || 0).split("\n").length;
        return { start: start, end: end };
    }

    function activePath(root) {
        var instance = editorInstance(root);
        if (instance && typeof instance.activePath === "function") {
            var path = instance.activePath();
            if (path) return path;
        }
        if (root && root.__vibeFilePath) return root.__vibeFilePath;
        if (!RT && !moduleRoot) return window.vibeFilePath || "";
        return "";
    }

    function contextLabel(root) {
        var path = activePath(root);
        if (!path) return "";
        var lines = range(root);
        return lines.start === lines.end
            ? t("editor-ask-context-line", "{path} \u00b7 line {line}", { path: path, line: lines.start })
            : t("editor-ask-context-range", "{path} \u00b7 lines {start}-{end}", {
                path: path, start: lines.start, end: lines.end
            });
    }

    function recheck(root) {
        var path = activePath(root);
        var instance = editorInstance(root);
        var project = instance && typeof instance.projectId === "function" ? instance.projectId()
            : (root && root.__vibeProjectId) || "";
        if (!path || !project) return Promise.resolve(false);
        return fetch("/api/vibe/projects/" + encodeURIComponent(project) +
            "/files/content?path=" + encodeURIComponent(path),
            { credentials: "same-origin" }).then(function (res) { return res.ok; })
            .catch(function () { return false; });
    }

    var root = rootOf(moduleRoot);
    var container = root && root.classList && root.classList.contains("editor-container")
        ? root : paneQuery(root, ".editor-container");
    var button = root && root.querySelector ? root.querySelector("#editor-ask") : document.getElementById("editor-ask");
    if (!container || !button || container.__gbEditorAskMounted) return;
    container.__gbEditorAskMounted = true;
    var handle = window.GBAppAssist.mount(container, {
        app: "editor",
        appName: t("app-editor-name", "Editor"),
        button: button,
        context: contextLabel(root),
        question: t("editor-ask-question", "Explain this change."),
        optIn: true,
        optInLabel: t("editor-use-change-context", "Use the path and line range as context"),
        onOpen: function (api) { api.setContext(contextLabel(root)); },
        recheck: function () { return recheck(root); }
    });
    if (RT && root) {
        RT.onCleanup(root, function () {
            if (handle && typeof handle.dispose === "function") handle.dispose();
            if (container) delete container.__gbEditorAskMounted;
        });
    }
})(window, document);
