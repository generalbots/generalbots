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

    async function performSave(buffer, force) {
        var submittedValue = buffer.value;
        var submittedRevision = buffer.editRevision || 0;
        var submittedPath = buffer.path;
        var submittedProject = E.projectId();
        var spinner = document.getElementById("save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        try {
            if (!force) {
                var check = await E.api("/api/vibe/projects/" + encodeURIComponent(submittedProject) +
                    "/files/content?path=" + encodeURIComponent(submittedPath));
                if (!check || !check.ok) {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                var data = await check.json();
                if (!data || typeof data.content !== "string") {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                var disk = data.content;
                if (disk !== buffer.saved) {
                    buffer.server = disk;
                    E.showConflict(buffer);
                    E.showState(t("editor-concurrent-change",
                        "This file changed on disk. Compare both versions before saving."), true);
                    return;
                }
            }
            var response = await E.api("/api/vibe/projects/" + encodeURIComponent(E.projectId()) + "/files", {
                method: "POST",
                body: JSON.stringify({ path: submittedPath, content: submittedValue })
            });
            if (!response.ok) throw new Error("HTTP " + response.status);
            var result = await response.json();
            if (!result || !result.success) throw new Error(t("editor-save-verify-failed",
                "Could not verify the latest file version. No changes were written."));
            buffer.saved = submittedValue;
            buffer.server = submittedValue;
            E.hideConflict(buffer);
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: true } });
            }
            var stillCurrent = (buffer.editRevision || 0) === submittedRevision && buffer.value === submittedValue;
            if (stillCurrent && typeof E.clearDraft === "function") E.clearDraft(buffer);
            else if (typeof E.persistDraft === "function") E.persistDraft(buffer);
            E.showState(stillCurrent
                ? t("editor-file-saved", "Saved.")
                : t("editor-save-ahead", "Saved. Newer edits remain unsaved."), false);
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

    function saveBuffer(buffer, force) {
        if (!buffer) return;
        if (buffer.shared && buffer.shared.engaged()) {
            buffer.shared.schedule(0);
            return;
        }
        if (buffer.savePromise) {
            buffer.saveQueued = true;
            buffer.queuedForce = buffer.queuedForce || !!force;
            return buffer.savePromise.then(function () {
                if (!buffer.saveQueued) return;
                var queuedForce = buffer.queuedForce;
                buffer.saveQueued = false;
                buffer.queuedForce = false;
                return saveBuffer(buffer, queuedForce);
            });
        }
        var promise = performSave(buffer, force).finally(function () {
            if (buffer.savePromise === promise) buffer.savePromise = null;
        });
        buffer.savePromise = promise;
        return promise;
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
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})(window, document);
