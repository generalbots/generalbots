
/* #GHSA-pg7j-pqpj-87m3 — deck HTML snapshots are attacker-influenced: any
 * collaborator who can create a version supplies the content, and the restore
 * callback used to assign it to #slides-content wholesale. Every snapshot now
 * passes the shared Docs allowlist; if it is unavailable the markup is inserted
 * as inert text (fail closed) instead of being parsed. */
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

/* Slides collab comments — open threaded comments for the active deck. */
function openSlidesComments() {
    if (!window.GBCollabComments) return;
    var title = (document.getElementById("presTitle") && document.getElementById("presTitle").value) || "Presentation";
    window.GBCollabComments.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: "Comments on " + title,
        includeChildren: true,
    });
}
/* Slides activity log — audit timeline for the active deck. */
function openSlidesActivity() {
    if (!window.GBCollabActivity) return;
    var title = (document.getElementById("presTitle") && document.getElementById("presTitle").value) || "Presentation";
    window.GBCollabActivity.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: "Activity on " + title,
    });
}
/* Slides sharing — real access-control dialog (replaces the old stub). */
function openSlidesShare() {
    if (!window.GBCollabShare) return;
    var title = (document.getElementById("presTitle") && document.getElementById("presTitle").value) || "Presentation";
    window.GBCollabShare.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: "Share " + title,
    });
}
/* Slides version history — snapshot/restore the active deck. */
function openSlidesVersions() {
    if (!window.GBCollabVersions) return;
    var title = (document.getElementById("presTitle") && document.getElementById("presTitle").value) || "Presentation";
    window.GBCollabVersions.open({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
        title: "Version history — " + title,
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
            // #3058 — a snapshot taken from the deck JSON is restored by writing
            // it back through the save endpoint, so the server copy (and every
            // other user) sees the restored deck. Older HTML snapshots keep the
            // legacy DOM-only path.
            var deck = null;
            try { deck = JSON.parse(content); } catch (_) { deck = null; }
            if (!deck || (!deck.slides && !deck.theme) || !sid) { applyHtml(content); return; }
            var headers = (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
                ? window.GBSidebarConvos.authHeaders()
                : {};
            headers["Content-Type"] = "application/json";
            fetch("/api/slides/save", {
                method: "POST",
                headers: headers,
                body: JSON.stringify({ id: sid, name: deck.name, slides: deck.slides, theme: deck.theme })
            }).then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                if (window.loadDeckById) window.loadDeckById(sid);
            }).catch(function (e) {
                applyHtml(content);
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
        // #3058 — snapshot the authoritative deck JSON, not the rendered HTML,
        // so the version can actually be restored into the stored deck.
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
function checkSlidesDraftOnLoad() {
    if (!window.GBOfflineDraft || !window.GBOfflineDraft.has(slidesDraftKey())) return;
    window.GBOfflineDraft.showBanner(
        "You have unsaved changes from a previous session",
        { sticky: true, actionLabel: "Restore", onAction: restoreSlidesDraft }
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
/* Slides conflict watch — poll the op-log for concurrent/LLM edits. */
function startSlidesConflictWatch() {
    if (!window.GBCollabConflict) return;
    window.GBCollabConflict.start({
        resourceType: "slides",
        resourceId: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || ""
    });
}
if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { bindSlidesBadge(); startSlidesConflictWatch(); });
else { bindSlidesBadge(); startSlidesConflictWatch(); }
