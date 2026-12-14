"use strict";
/* #3495 — save path and concurrent-change resolution for the tab buffers. */
(function (window, document) {
    var E = window.GBEditorChanges;
    if (!E) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    async function saveBuffer(buffer, force) {
        if (!buffer) return;
        if (!force) {
            var check = await E.api(E.fileUrl(buffer.path));
            if (check.ok) {
                var data = await check.json();
                var disk = data && typeof data.content === "string" ? data.content : "";
                if (disk !== buffer.saved) {
                    buffer.server = disk;
                    E.showConflict(buffer);
                    E.showState(t("editor-concurrent-change",
                        "This file changed on disk. Compare both versions before saving."), true);
                    return;
                }
            }
        }
        var spinner = document.getElementById("save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        try {
            var response = await E.api("/api/vibe/projects/" + encodeURIComponent(E.projectId()) + "/files", {
                method: "POST",
                body: JSON.stringify({ path: buffer.path, content: buffer.value })
            });
            if (!response.ok) throw new Error("HTTP " + response.status);
            buffer.saved = buffer.value;
            buffer.server = buffer.value;
            E.hideConflict();
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: true } });
            }
            E.showState(t("editor-file-saved", "Saved."), false);
            E.renderTabs();
            E.renderChangedList();
            E.updateBar();
            E.syncDirtyIndicator();
        } catch (err) {
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: false } });
            }
            E.showState(t("editor-save-failed-inline",
                "Save failed: {error}. Your draft is kept.", { error: err.message }), true);
        } finally {
            if (spinner) spinner.style.display = "none";
        }
    }

    E.saveBuffer = saveBuffer;

    function init() {
        E.boot();
        var originalSave = window.saveEditorFile;
        window.saveEditorFile = function () {
            var path = E.activePath();
            var buffer = path ? E.buffers[path] : null;
            if (!buffer) return typeof originalSave === "function" ? originalSave.apply(this, arguments) : undefined;
            return saveBuffer(buffer, false);
        };
        document.addEventListener("keydown", function (event) {
            if (!(event.ctrlKey || event.metaKey) || String(event.key).toLowerCase() !== "s") return;
            var path = E.activePath();
            if (!path || !E.buffers[path]) return;
            event.preventDefault();
            saveBuffer(E.buffers[path], false);
        });
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})(window, document);
