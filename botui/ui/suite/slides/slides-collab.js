
function sanitizeSlidesHtml(html) {
    var source = String(html === null || html === undefined ? "" : html);
    if (typeof window.docsSanitizeHtml === "function") return window.docsSanitizeHtml(source);
    if (window.DocsSanitize && typeof window.DocsSanitize.sanitize === "function") {
        return window.DocsSanitize.sanitize(source);
    }
    var inert = document.createElement("div");
    inert.textContent = source;
    return inert.innerHTML;
}

function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === undefined || text === null) text = fallback;
    if (params && typeof text === "string") {
        Object.keys(params).forEach(function (name) {
            text = String(text).split("{" + name + "}").join(String(params[name]));
            text = text.split("{ $" + name + " }").join(String(params[name]));
            text = text.split("{$" + name + "}").join(String(params[name]));
        });
    }
    return String(text === undefined || text === null ? fallback : text);
}

function slidesDeckDisplayTitle() {
    var title = (document.getElementById("presTitle") && document.getElementById("presTitle").value) || "";
    return title || tr("slides-share-fallback-title", "Presentation");
}

function openSlidesComments() {
    if (!window.GBCollabComments) return;
    var title = slidesDeckDisplayTitle();
    window.GBCollabComments.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: tr("slides-comments-dialog-title", "Comments on {title}", { title: title }),
        includeChildren: true,
    });
}
function openSlidesActivity() {
    if (!window.GBCollabActivity) return;
    var title = slidesDeckDisplayTitle();
    window.GBCollabActivity.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: tr("slides-activity-dialog-title", "Activity on {title}", { title: title }),
    });
}
function openSlidesShare() {
    if (!window.GBCollabShare) return;
    var title = slidesDeckDisplayTitle();
    window.GBCollabShare.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: tr("slides-share-dialog-title", "Share {title}", { title: title }),
    });
}
function openSlidesVersions() {
    if (!window.GBCollabVersions) return;
    var title = slidesDeckDisplayTitle();
    window.GBCollabVersions.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: tr("slides-versions-dialog-title", "Version history — {title}", { title: title }),
        onRestore: function (content) {
            var sid = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
            var applyHtml = function (html) {
                var host = document.getElementById("slides-content");
                if (!host) return;
                host.innerHTML = sanitizeSlidesHtml(html);
                var els = host.querySelectorAll(".sl-element");
                if (window.SlidesCanvas && window.SlidesCanvas.bindElement) {
                    for (var i = 0; i < els.length; i++) window.SlidesCanvas.bindElement(els[i]);
                }
                if (window.recordSlidesEdit) window.recordSlidesEdit();
            };
            var deck = null;
            try { deck = JSON.parse(content); } catch (_) { deck = null; }
            if (!deck || (!deck.slides && !deck.theme) || !sid) { applyHtml(content); return; }
            var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
                ? window.GBSidebarConvos.authHeaders()
                : {};
            headers["Content-Type"] = "application/json";
            if (typeof slidesCsrfHeaders === "function") headers = slidesCsrfHeaders(headers);
            fetch("/api/slides/save", {
                method: "POST",
                headers: headers,
                body: JSON.stringify({ id: sid, name: deck.name, slides: deck.slides, theme: deck.theme })
            }).then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return r.json();
            }).then(function (saved) {
                // #3270 — a restored deck rewrites the .gbslides.pptx sibling;
                // surface the write target and the fidelity it achieved.
                if (window.GBOfficeSaveNotice) {
                    window.GBOfficeSaveNotice.show(saved, { app: "slides", dedupe: true });
                }
                if (window.loadDeckById) window.loadDeckById(sid);
            }).catch(function (e) {
                applyHtml(content);
                if (window.GBOfficeSaveNotice) {
                    window.GBOfficeSaveNotice.show({ success: false, message: e.message }, { app: "slides" });
                }
                if (window.gbToast) window.gbToast("Restore could not be saved: " + e.message);
            });
        }
    });
}
var _slidesSnapshotTimer = null;
function recordSlidesSnapshot() {
    if (!window.GBCollabVersions) return;
    clearTimeout(_slidesSnapshotTimer);
    _slidesSnapshotTimer = setTimeout(function () {
        var host = document.getElementById("slides-content");
        if (!host) return;
        var sid = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
        var publish = function (content) {
            window.GBCollabVersions.snapshot({
                resourceType: "slides",
                resourceId: sid,
                content: content
            }).then(function () {
                if (window.GBOfflineDraft) window.GBOfflineDraft.clear("slides:" + sid);
            }).catch(function () {
                if (window.GBOfflineDraft) window.GBOfflineDraft.save("slides:" + sid, content);
            });
        };
        var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
            ? window.GBSidebarConvos.authHeaders()
            : {};
        fetch("/api/slides/" + encodeURIComponent(sid), { headers: headers })
            .then(function (r) { return r.ok ? r.text() : null; })
            .then(function (text) { publish(text || host.innerHTML); })
            .catch(function () { publish(host.innerHTML); });
    }, 1500);
}
var _slidesEditTimer = null;
function slidesDraftKey() {
    return "slides:" + ((window.getSlidesPresentationId && window.getSlidesPresentationId()) || "");
}
function applySlidesContent(content) {
    var host = document.getElementById("slides-content");
    if (!host) return;
    host.innerHTML = sanitizeSlidesHtml(content);
    var els = host.querySelectorAll(".sl-element");
    if (window.SlidesCanvas && window.SlidesCanvas.bindElement) {
        for (var i = 0; i < els.length; i++) window.SlidesCanvas.bindElement(els[i]);
    }
    if (window.recordSlidesEdit) window.recordSlidesEdit();
}
function restoreSlidesDraft() {
    if (!window.GBOfflineDraft) return;
    var key = slidesDraftKey();
    var draft = window.GBOfflineDraft.load(key);
    if (!draft) return;
    if (window.GBOfflineDraft.isOnline() && window.GBCollabVersions) {
        window.GBCollabVersions.snapshot({ resourceType: "slides", resourceId: key.slice(7), content: draft.c })
            .then(function () {
                window.GBOfflineDraft.clear(key);
                window.GBOfflineDraft.hideBanner();
            })
            .catch(function () {
                window.gbLog && window.gbLog.warn ? window.gbLog.warn("restoreSlidesDraft: snapshot sync failed") : console.warn("restoreSlidesDraft: snapshot sync failed");
            });
    } else {
        applySlidesContent(draft.c);
    }
}
function slidesDraftMessage(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
}
function checkSlidesDraftOnLoad() {
    if (!window.GBOfflineDraft) return;
    var draftState = typeof window.GBOfflineDraft.loadState === "function"
        ? window.GBOfflineDraft.loadState(slidesDraftKey()).state
        : (window.GBOfflineDraft.has(slidesDraftKey()) ? "ok" : "missing");
    if (draftState === "missing" || draftState === "other-user" ||
        draftState === "unavailable") return;
    if (draftState !== "ok") {
        var fallbacks = {
            expired: "Your local draft expired and was removed.",
            legacy: "A local draft from an older version can't be restored safely.",
            corrupt: "A local draft could not be read and was removed.",
            newer: "A local draft was created by a newer version and can't be restored here."
        };
        if (fallbacks[draftState]) {
            window.GBOfflineDraft.showBanner(
                slidesDraftMessage("offline-draft-" + draftState, fallbacks[draftState])
            );
        }
        return;
    }
    window.GBOfflineDraft.showBanner(
        slidesDraftMessage("offline-draft-previous-session", "You have unsaved changes from a previous session"),
        {
            sticky: true,
            actionLabel: slidesDraftMessage("offline-draft-restore", "Restore"),
            onAction: restoreSlidesDraft
        }
    );
    window.GBOfflineDraft.onReconnect(restoreSlidesDraft);
}
function recordSlidesEdit() {
    if (!window.GBCollabActivity) return;
    clearTimeout(_slidesEditTimer);
    _slidesEditTimer = setTimeout(function () {
        window.GBCollabActivity.record({
            resourceType: "slides",
            resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
            action: "edit",
            payload: {}
        }).catch(function () {
            window.gbLog && window.gbLog.warn ? window.gbLog.warn("recordSlidesEdit: activity record failed") : console.warn("recordSlidesEdit: activity record failed");
        });
    }, 1500);
}
function bindSlidesBadge() {
    if (!window.GBCollabComments || !window.GBCollabComments.bindBadge) return;
    var btn = document.getElementById("commentsBtn");
    if (!btn) return;
    window.GBCollabComments.bindBadge(btn, {
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        includeChildren: true,
    });
}
function startSlidesConflictWatch() {
    if (!window.GBCollabConflict) return;
    window.GBCollabConflict.start({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || ""
    });
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { bindSlidesBadge(); startSlidesConflictWatch(); });
else { bindSlidesBadge(); startSlidesConflictWatch(); }
