"use strict";
(function () {
    var A = window.GBAssistant;
    var D = window.GBDrive;
    if (!D) { console.error("[drive] 06_drive.js not loaded"); return; }

    // Same endpoints and request shape as the Drive app
    // (suite/drive/modules/98_actions_versions.js and 98_actions_extra.js):
    // POST /api/files/versions/list  {path, bucket, scope}
    // POST /api/files/versions/restore {path, version, bucket, scope}
    // POST /api/files/share-link     {bucket, path, scope}  -> {token, url, ...}
    var LIST = "/versions/list";
    var RESTORE = "/versions/restore";
    var SHARE = "/share-link";
    var DIALOG_ID = "gbDrvVersions";
    var ANNOUNCE_ID = "gbDrvAnnounce";
    var announceTimer = null;
    var dialogKeyHandler = null;

    function t(key, fallback) { return A.t(key, fallback); }

    function copyText(value) {
        if (typeof window.gbCopyText === "function") {
            return Promise.resolve(window.gbCopyText(value));
        }
        var area = document.createElement("textarea");
        area.value = value;
        area.setAttribute("readonly", "readonly");
        area.setAttribute("aria-hidden", "true");
        area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
        document.body.appendChild(area);
        area.select();
        var copied = false;
        try { copied = document.execCommand("copy"); } catch (error) { copied = false; }
        area.remove();
        return Promise.resolve(!!copied);
    }

    function announce(message, isError) {
        var el = document.getElementById(ANNOUNCE_ID);
        if (!el) {
            el = document.createElement("div");
            el.id = ANNOUNCE_ID;
            el.className = "gb-drv-announce";
            el.setAttribute("role", "status");
            el.setAttribute("aria-live", "polite");
            el.setAttribute("aria-atomic", "true");
            document.body.appendChild(el);
        }
        el.textContent = message || "";
        el.classList.toggle("gb-drv-announce-error", !!isError);
        if (announceTimer) clearTimeout(announceTimer);
        announceTimer = setTimeout(function () {
            el.textContent = "";
            el.classList.remove("gb-drv-announce-error");
        }, isError ? 8000 : 4000);
    }

    function stampLabel(stamp) {
        var parts = /^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})(\d{3})Z$/.exec(stamp || "");
        if (!parts) return stamp || "";
        var when = new Date(parts[1] + "-" + parts[2] + "-" + parts[3] + "T" +
            parts[4] + ":" + parts[5] + ":" + parts[6] + "." + parts[7] + "Z");
        if (isNaN(when.getTime())) return stamp || "";
        try {
            return when.toLocaleString(A.locale || "pt-BR", { dateStyle: "short", timeStyle: "short" });
        } catch (error) {
            return when.toLocaleString();
        }
    }

    function closeDialog(restoreFocus) {
        var overlay = document.getElementById(DIALOG_ID);
        if (!overlay) return;
        var target = overlay.__gbReturnFocus;
        if (dialogKeyHandler) {
            document.removeEventListener("keydown", dialogKeyHandler, true);
            dialogKeyHandler = null;
        }
        overlay.remove();
        if (restoreFocus === false) return;
        /* A restore re-renders the list, so the button that opened the dialog
           may be gone: fall back to the first row menu of the view. */
        if (!target || !target.isConnected) {
            target = document.querySelector(".gb-drv-row .gb-drv-row-menu");
        }
        if (target && target.isConnected && typeof target.focus === "function") target.focus();
    }

    function openDialog(name, returnFocus) {
        closeDialog(false);
        var overlay = document.createElement("div");
        overlay.className = "gb-drv-modal";
        overlay.id = DIALOG_ID;
        overlay.setAttribute("role", "dialog");
        overlay.setAttribute("aria-modal", "true");
        overlay.setAttribute("aria-labelledby", DIALOG_ID + "-title");
        overlay.__gbReturnFocus = returnFocus || null;

        var box = document.createElement("div");
        box.className = "gb-drv-modal-box";
        var head = document.createElement("div");
        head.className = "gb-drv-modal-head";
        var title = document.createElement("h3");
        title.className = "gb-drv-modal-title";
        title.id = DIALOG_ID + "-title";
        title.textContent = t("drive.version-history", "Version history") + ": " + name;
        var close = document.createElement("button");
        close.type = "button";
        close.className = "gb-drv-modal-close";
        close.setAttribute("aria-label", t("drive.close", "Close"));
        close.textContent = "\u00d7";
        close.addEventListener("click", function () { closeDialog(true); });
        head.appendChild(title);
        head.appendChild(close);

        var body = document.createElement("div");
        body.className = "gb-drv-modal-body";
        var status = document.createElement("div");
        status.className = "gb-drv-modal-status";
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        status.setAttribute("aria-atomic", "true");

        box.appendChild(head);
        box.appendChild(body);
        box.appendChild(status);
        overlay.appendChild(box);
        overlay.addEventListener("click", function (event) {
            if (event.target === overlay) closeDialog(true);
        });
        document.body.appendChild(overlay);

        dialogKeyHandler = function (event) {
            if (event.key !== "Escape") return;
            event.preventDefault();
            event.stopPropagation();
            closeDialog(true);
        };
        document.addEventListener("keydown", dialogKeyHandler, true);
        close.focus();
        return { overlay: overlay, body: body, status: status, close: close };
    }

    function stateText(view, message) {
        view.body.textContent = "";
        var paragraph = document.createElement("p");
        paragraph.className = "gb-drv-modal-empty";
        paragraph.textContent = message;
        view.body.appendChild(paragraph);
    }

    function renderVersions(view, versions, path, name) {
        view.body.textContent = "";
        if (!versions.length) {
            stateText(view, t("drive.versions-empty",
                "No previous versions recorded. Versions are saved automatically when you overwrite a file."));
            return;
        }
        versions.forEach(function (version) {
            var row = document.createElement("div");
            row.className = "gb-drv-version";
            var info = document.createElement("div");
            info.className = "gb-drv-version-info";
            var when = document.createElement("span");
            when.className = "gb-drv-version-when";
            when.textContent = stampLabel(version.stamp) || String(version.version || "");
            var meta = document.createElement("span");
            meta.className = "gb-drv-version-meta";
            var parts = [];
            if (version.size) parts.push(D.fmtBytes(version.size));
            parts.push(t("drive.versions-stored", "stored in Drive"));
            meta.textContent = parts.join(" \u00b7 ");
            info.appendChild(when);
            info.appendChild(meta);
            var restore = document.createElement("button");
            restore.type = "button";
            restore.className = "gb-drv-btn gb-drv-btn-accent gb-drv-version-restore";
            restore.textContent = t("drive.versions-restore", "Restore");
            restore.addEventListener("click", function () {
                restore.disabled = true;
                restoreVersion(view, path, version.version, name);
            });
            row.appendChild(info);
            row.appendChild(restore);
            view.body.appendChild(row);
        });
    }

    function loadVersions(view, path, name, notice) {
        stateText(view, t("drive.versions-loading", "Loading versions\u2026"));
        view.status.textContent = "";
        D.req(LIST, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ path: path, bucket: D.bucket || undefined, scope: D.scope })
        }).then(function (payload) {
            renderVersions(view, (payload && payload.versions) || [], path, name);
            if (notice) view.status.textContent = notice;
        }).catch(function (error) {
            stateText(view, error && error.status === 403
                ? t("drive.versions-denied", "You do not have permission to see this file's history.")
                : t("drive.versions-failed", "Could not load the version history."));
        });
    }

    function restoreVersion(view, path, version, name) {
        view.status.textContent = t("drive.versions-loading", "Loading versions\u2026");
        D.req(RESTORE, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                path: path,
                version: version,
                bucket: D.bucket || undefined,
                scope: D.scope
            })
        }).then(function () {
            if (typeof D.refreshFiles === "function") D.refreshFiles();
            loadVersions(view, path, name, t("drive.versions-restored", "Version restored"));
        }).catch(function (error) {
            view.status.textContent = error && error.status === 403
                ? t("drive.versions-restore-denied", "You do not have permission to restore this version.")
                : t("drive.versions-restore-failed", "Could not restore this version.");
        });
    }

    D.showVersions = function (path, name) {
        var returnFocus = document.activeElement;
        var view = openDialog(name, returnFocus);
        loadVersions(view, path, name, "");
    };

    D.copyShareLink = function (path) {
        announce(t("drive.link-creating", "Creating link\u2026"), false);
        D.req(SHARE, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ bucket: D.bucket || undefined, path: path, scope: D.scope })
        }).then(function (link) {
            var raw = String((link && link.url) || "");
            if (!raw) throw new Error("share-link returned no url");
            var url = /^https?:\/\//i.test(raw) ? raw : window.location.origin + raw;
            return copyText(url).then(function (copied) {
                if (!copied) {
                    announce(t("drive.copy-failed", "Could not copy the link to the clipboard."), true);
                    return;
                }
                announce(t("drive.link-copied", "Link copied to clipboard"), false);
            });
        }).catch(function (error) {
            if (error && error.status === 403) {
                announce(t("drive.link-denied", "You do not have permission to share this file."), true);
                return;
            }
            announce(t("drive.link-failed", "Could not create the share link."), true);
        });
    };
})();
