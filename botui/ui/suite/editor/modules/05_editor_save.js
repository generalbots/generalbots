"use strict";
/* #4505 — save path and concurrent-change resolution for the tab buffers.
 * The toolbar save hook is registered once per mounted window through the
 * buffer owner, never by stacking wrappers on window.saveEditorFile.
 * #4507 — every save step stays bound to one immutable project + path
 * identity, keeps the draft on abort/failure and sends the verified revision. */
(function (window, document) {
    var E = window.GBEditorChanges;
    if (!E) return;

    var SAVE_TIMEOUT_MS = 30000;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    async function readJson(response) {
        if (!response || typeof response.json !== "function") return null;
        try { return await response.json(); } catch (err) { return null; }
    }

    function utf8ByteLength(value) {
        var text = String(value == null ? "" : value);
        if (typeof TextEncoder === "function") {
            try { return new TextEncoder().encode(text).length; } catch (err) {}
        }
        try { return unescape(encodeURIComponent(text)).length; } catch (err) { return text.length; }
    }

    function responseError(response, payload) {
        var detail = payload && (payload.error || payload.message);
        var code = payload && payload.code;
        var rid = payload && payload.request_id;
        var parts = ["HTTP " + response.status];
        if (detail) parts.push(String(detail));
        if (code && String(code) !== String(detail || "")) parts.push("(" + String(code) + ")");
        if (rid) parts.push("request " + String(rid));
        return new Error(parts.join(" "));
    }

    function invalidAcknowledgement() {
        return new Error(t("editor-save-invalid-response",
            "The server did not confirm the save."));
    }

    function validateAcknowledgement(payload, submittedProject, submittedPath, submittedValue) {
        if (!payload || typeof payload !== "object" || Array.isArray(payload)) {
            throw invalidAcknowledgement();
        }
        if (payload.success === false) {
            throw new Error(String(payload.error || payload.message || invalidAcknowledgement().message));
        }
        var confirmed = payload.success === true ||
            (payload.success === undefined && payload.ok === true);
        if (!confirmed) throw invalidAcknowledgement();
        if (payload.success === true) {
            if (String(payload.path == null ? "" : payload.path) !== String(submittedPath)) {
                throw invalidAcknowledgement();
            }
            if (payload.project_id != null &&
                String(payload.project_id) !== String(submittedProject)) {
                throw invalidAcknowledgement();
            }
            if (payload.bytes != null &&
                Number(payload.bytes) !== utf8ByteLength(submittedValue)) {
                throw invalidAcknowledgement();
            }
        }
        return payload;
    }

    function timedRequest(owner, path, options) {
        var init = options || {};
        var controller = typeof AbortController === "function" ? new AbortController() : null;
        if (controller) init.signal = controller.signal;
        var request = owner.api(path, init);
        return new Promise(function (resolve, reject) {
            var settled = false;
            var timer = setTimeout(function () {
                if (settled) return;
                settled = true;
                if (controller) { try { controller.abort(); } catch (err) {} }
                reject(new Error(t("editor-save-timeout", "Saving timed out.")));
            }, SAVE_TIMEOUT_MS);
            Promise.resolve(request).then(function (value) {
                if (settled) return;
                settled = true;
                clearTimeout(timer);
                resolve(value);
            }, function (err) {
                if (settled) return;
                settled = true;
                clearTimeout(timer);
                reject(err);
            });
        });
    }

    function ownerFor(buffer) {
        return buffer && buffer.owner && buffer.owner.root
            ? buffer.owner : window.GBEditorChanges;
    }

    function identityOf(buffer, owner) {
        if (owner && typeof owner.identityOf === "function") {
            var identity = owner.identityOf(buffer);
            if (identity && identity.project && identity.path) return identity;
        }
        if (!buffer || !buffer.path) return null;
        var project = buffer.project != null && buffer.project !== ""
            ? buffer.project : owner.projectId();
        if (project == null || project === "") return null;
        return { project: String(project), path: String(buffer.path) };
    }

    function ownsBuffer(buffer, owner, identity) {
        if (owner && typeof owner.ownsBuffer === "function") {
            return !!owner.ownsBuffer(buffer);
        }
        if (!identity) return false;
        if (owner && owner.buffers) return owner.buffers[identity.path] === buffer;
        return true;
    }

    function isActiveBuffer(buffer, owner, identity) {
        if (owner && typeof owner.isActiveBuffer === "function") {
            return !!owner.isActiveBuffer(buffer);
        }
        if (!identity || !ownsBuffer(buffer, owner, identity)) return false;
        return String(owner.projectId() || "") === identity.project &&
            owner.activePath() === identity.path;
    }

    function refreshUi(owner) {
        if (typeof owner.syncDirtyIndicator === "function") owner.syncDirtyIndicator();
        if (typeof owner.renderTabs === "function") owner.renderTabs();
        if (typeof owner.renderChangedList === "function") owner.renderChangedList();
        if (typeof owner.updateBar === "function") owner.updateBar();
    }

    function abortSave(buffer, owner, identity) {
        var reason = "editor-save-buffer-invalid";
        if (buffer && identity && ownsBuffer(buffer, owner, identity) &&
            String(owner.projectId() || "") !== identity.project) {
            reason = "editor-save-project-changed";
        }
        if (buffer && typeof owner.persistDraft === "function") owner.persistDraft(buffer, true);
        if (buffer && isActiveBuffer(buffer, owner, identity)) {
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification(
                    { detail: { successful: false } }, buffer.scope || buffer.root);
            }
            owner.showState(reason === "editor-save-project-changed"
                ? t(reason, "The active project changed during save. Your draft is kept.")
                : t(reason, "This file is no longer open for saving. Your draft is kept."), true);
        }
        refreshUi(owner);
    }

    async function performSave(buffer, force) {
        var E = buffer.owner && buffer.owner.root ? buffer.owner : window.GBEditorChanges;
        var identity = identityOf(buffer, E);
        var submittedValue = buffer.value;
        var submittedPath = buffer.path;
        var submittedProject = buffer.project || E.projectId();
        var submittedRevision = buffer.editRevision;
        var spinner = buffer.root && buffer.root.querySelector
            ? buffer.root.querySelector("#save-spinner")
            : document.getElementById("save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        function canHonor() {
            if (!buffer || !identity || !ownsBuffer(buffer, E, identity)) return false;
            var currentIdentity = identityOf(buffer, E);
            if (!currentIdentity ||
                currentIdentity.project !== identity.project ||
                currentIdentity.path !== identity.path) return false;
            return String(E.projectId() || "") === identity.project;
        }
        try {
            if (!canHonor()) {
                abortSave(buffer, E, identity);
                return;
            }
            var expectedRevision = "";
            if (!force) {
                var check = await timedRequest(E, "/api/vibe/projects/" +
                    encodeURIComponent(submittedProject) +
                    "/files/content?path=" + encodeURIComponent(submittedPath));
                if (!canHonor()) {
                    abortSave(buffer, E, identity);
                    return;
                }
                if (!check || !check.ok) {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                var data = await readJson(check);
                if (!canHonor()) {
                    abortSave(buffer, E, identity);
                    return;
                }
                if (!data || typeof data !== "object" || data.success === false ||
                    typeof data.content !== "string") {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                if (data.path != null && String(data.path) !== String(submittedPath)) {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                if (data.project_id != null && String(data.project_id) !== String(submittedProject)) {
                    throw new Error(t("editor-save-verify-failed",
                        "Could not verify the latest file version. No changes were written."));
                }
                var disk = data.content;
                if (disk !== buffer.saved) {
                    buffer.server = disk;
                    if (typeof data.revision === "string") buffer.serverRevision = data.revision;
                    else if (typeof data.etag === "string") buffer.serverRevision = data.etag;
                    E.showConflict(buffer);
                    if (isActiveBuffer(buffer, E, identity)) {
                        E.showState(t("editor-concurrent-change",
                            "This file changed on disk. Compare both versions before saving."), true);
                    }
                    if (typeof E.persistDraft === "function") E.persistDraft(buffer, true);
                    refreshUi(E);
                    return;
                }
                if (typeof data.revision === "string") expectedRevision = data.revision;
                else if (typeof data.etag === "string") expectedRevision = data.etag;
            } else if (buffer.conflict &&
                buffer.conflict.project === identity.project &&
                buffer.conflict.path === identity.path) {
                expectedRevision = buffer.conflict.revision || "";
            } else if (typeof buffer.serverRevision === "string") {
                expectedRevision = buffer.serverRevision;
            }
            if (!canHonor()) {
                abortSave(buffer, E, identity);
                return;
            }
            var request = {
                method: "POST",
                body: JSON.stringify({ path: submittedPath, content: submittedValue })
            };
            if (expectedRevision) {
                request.body = JSON.stringify({
                    path: submittedPath,
                    content: submittedValue,
                    expected_revision: expectedRevision
                });
            }
            var response = await timedRequest(E, "/api/vibe/projects/" +
                encodeURIComponent(submittedProject) + "/files", request);
            var payload = await readJson(response);
            if (!buffer || !ownsBuffer(buffer, E, identity)) {
                refreshUi(E);
                return;
            }
            if (response && response.status === 409) {
                if (payload && typeof payload.content === "string") {
                    buffer.server = payload.content;
                }
                if (payload && typeof payload.revision === "string") {
                    buffer.serverRevision = payload.revision;
                }
                if (payload && typeof payload.error === "string") buffer.saveError = payload.error;
                E.showConflict(buffer);
                if (isActiveBuffer(buffer, E, identity)) {
                    E.showState(t("editor-concurrent-change",
                        "This file changed on disk. Compare both versions before saving."), true);
                }
                if (typeof E.persistDraft === "function") E.persistDraft(buffer, true);
                refreshUi(E);
                return;
            }
            if (!response || !response.ok) {
                throw response ? responseError(response, payload)
                    : new Error(t("editor-save-invalid-response", "The server did not confirm the save."));
            }
            validateAcknowledgement(payload, submittedProject, submittedPath, submittedValue);
            if (!ownsBuffer(buffer, E, identity)) {
                refreshUi(E);
                return;
            }
            buffer.saved = submittedValue;
            buffer.server = submittedValue;
            if (payload && typeof payload.revision === "string") {
                buffer.serverRevision = payload.revision;
            }
            if (typeof submittedRevision === "number") buffer.submittedRevision = submittedRevision;
            E.hideConflict(buffer);
            var stillCurrent = buffer.value === submittedValue;
            var isActive = isActiveBuffer(buffer, E, identity);
            if (isActive && typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: true } }, buffer.scope || buffer.root);
            }
            if (stillCurrent && typeof E.clearDraft === "function") E.clearDraft(buffer);
            else if (typeof E.persistDraft === "function") E.persistDraft(buffer);
            if (isActive) {
                E.showState(stillCurrent
                    ? t("editor-file-saved", "Saved.")
                    : t("editor-save-ahead", "Saved. Newer edits remain unsaved."), false);
            }
            refreshUi(E);
        } catch (err) {
            var stillDirty = !!buffer && buffer.value !== buffer.saved;
            var isActiveOnError = !!buffer && !!identity && ownsBuffer(buffer, E, identity) &&
                isActiveBuffer(buffer, E, identity);
            if (stillDirty) {
                buffer.saveError = err && err.message ? err.message : String(err);
                if (isActiveOnError && typeof window.showSaveNotification === "function") {
                    window.showSaveNotification({ detail: { successful: false } }, buffer.scope || buffer.root);
                }
                if (isActiveOnError) {
                    E.showState(t("editor-save-failed-inline",
                        "Save failed: {error}. Your draft is kept.", { error: buffer.saveError }), true);
                }
                if (typeof E.persistDraft === "function") E.persistDraft(buffer, true);
            } else if (buffer) {
                // Reverted to the saved baseline while the failing write was in
                // flight: reconcile the timer, recovery row and failure notice.
                if (typeof E.clearDraft === "function") E.clearDraft(buffer);
                if (typeof E.clearSaveFailureNotice === "function") E.clearSaveFailureNotice(buffer);
                else delete buffer.saveError;
                if (isActiveOnError) E.showState("", false);
            }
            refreshUi(E);
        } finally {
            if (spinner) spinner.style.display = "none";
        }
    }

    function saveBuffer(buffer, force) {
        if (!buffer) return;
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
        var changes = window.GBEditorChanges;
        if (!changes || typeof changes.boot !== "function") return;
        var root = null;
        if (window.GBEditorRuntime && typeof window.GBEditorRuntime.scriptRoot === "function") {
            root = window.GBEditorRuntime.scriptRoot();
            if (root && !window.GBEditorRuntime.entryFor(root)) window.GBEditorRuntime.mount(root);
        }
        changes.boot(root);
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})(window, document);
