"use strict";

/* #4545 — Archive bucket tab and move-to-archive action.
   Archived files live in the sibling {branch}.gbarchive bucket with the same
   folder structure as active Drive. This module keeps the Archive location
   completely separate from active folders and never mixes archived rows into
   active listings. */
(function () {
    var archiveState = { data: null, requestId: 0 };

    function archiveParams() {
        var params = new URLSearchParams();
        var bucket = (typeof currentGborgBucket !== "undefined" && currentGborgBucket) ||
            (typeof currentBucket !== "undefined" ? currentBucket : "");
        if (bucket) params.set("bucket", bucket);
        var scope = typeof currentScope !== "undefined" ? currentScope : "user";
        if (scope) params.set("scope", scope);
        var bot = window.__INITIAL_BOT_NAME__ ||
            (typeof currentGborgBranch !== "undefined" ? currentGborgBranch : "");
        if (bot) params.set("bot", bot);
        return params;
    }

    function archiveBucketFor(bucket) {
        if (bucket) return bucket;
        if (typeof getEffectiveBucket === "function") {
            var effective = getEffectiveBucket();
            if (effective) return effective;
        }
        if (typeof currentGborgBucket !== "undefined" && currentGborgBucket) return currentGborgBucket;
        if (typeof currentBucket !== "undefined" && currentBucket) return currentBucket;
        return "";
    }

    function archiveBody(path, bucket, scope) {
        var body = { path: path, scope: scope || "user" };
        var resolvedBucket = archiveBucketFor(bucket);
        if (resolvedBucket) body.bucket = resolvedBucket;
        var bot = window.__INITIAL_BOT_NAME__ ||
            (typeof currentGborgBranch !== "undefined" ? currentGborgBranch : "");
        if (bot) body.bot = bot;
        return body;
    }

    function archiveT(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    }

    function renderArchiveList(data) {
        var content = document.getElementById("drive-content") || document.getElementById("file-grid");
        if (!content) return;
        content.removeAttribute("aria-busy");
        var items = Array.isArray(data && data.items) ? data.items : [];
        var header = '<div class="drive-archive-header" style="padding:8px 12px;color:var(--id-muted);font-size:var(--id-text-sm);">' +
            escapeHtml(archiveT("drive-gbarchive-bucket", "Archive bucket")) + ": <strong>" +
            escapeHtml((data && data.archiveBucket) || "") + "</strong></div>";
        if (items.length === 0) {
            content.innerHTML = header +
                '<div class="empty-state" role="status" aria-live="polite"><h3>' +
                escapeHtml(archiveT("drive-gbarchive-empty", "No archived files")) +
                "</h3><p>" +
                escapeHtml(archiveT("drive-gbarchive-empty-desc", "Files you archive appear here with their original folder structure.")) +
                "</p></div>";
            return;
        }
        var html = header + '<div class="drive-files-list" role="list">';
        items.forEach(function (item) {
            var path = item.path || item.name || "";
            var meta = item.archivedAt ? escapeHtml(item.archivedAt) : "";
            if (item.reason) {
                meta += (meta ? " · " : "") +
                    escapeHtml(archiveT("drive-gbarchive-reason", "Reason")) + ": " +
                    escapeHtml(item.reason);
            }
            var size = typeof formatFileSize === "function"
                ? formatFileSize(item.size || 0)
                : String(item.size || 0);
            html += '<div class="drive-file-item" role="listitem" data-archive-path="' +
                escapeHtml(path) + '"><div class="file-col file-name-col"><span class="file-item-name" title="' +
                escapeHtml(path) + '">' + escapeHtml(item.name || path) +
                '</span></div><div class="file-col file-modified-col">' + meta +
                '</div><div class="file-col file-size-col">' + escapeHtml(size) +
                '</div><div class="file-col file-actions-col"><button type="button" class="btn-primary" onclick="window.DriveArchiveBucket && window.DriveArchiveBucket.restore(\'' +
                escapeJs(path) + '\')">' +
                escapeHtml(archiveT("drive-gbarchive-restore", "Restore")) + "</button></div></div>";
        });
        html += "</div>";
        content.innerHTML = html;
    }

    async function loadArchiveBucketTab() {
        var requestId = ++archiveState.requestId;
        var content = document.getElementById("drive-content") || document.getElementById("file-grid");
        if (!content) return;
        content.setAttribute("aria-busy", "true");
        content.innerHTML = '<div class="loading-state" role="status" aria-live="polite">' +
            '<div class="spinner" aria-hidden="true"></div><p>' +
            escapeHtml(archiveT("drive-gbarchive-loading", "Loading archive…")) +
            "</p></div>";
        try {
            var data = await apiRequest("/archive/list?" + archiveParams().toString());
            if (requestId !== archiveState.requestId) return;
            archiveState.data = data;
            renderArchiveList(data);
        } catch (err) {
            if (requestId !== archiveState.requestId) return;
            content.removeAttribute("aria-busy");
            content.innerHTML = '<div class="empty-state" role="alert"><h3>' +
                escapeHtml(archiveT("drive-gbarchive-error", "Could not load the archive.")) +
                "</h3><p>" + escapeHtml(err && err.message ? err.message : "") +
                '</p><button type="button" class="btn-primary" onclick="window.DriveArchiveBucket && window.DriveArchiveBucket.load()">' +
                escapeHtml(archiveT("drive-gbarchive-retry", "Retry")) + "</button></div>";
        }
    }

    async function restoreFromArchive(path) {
        if (!path) return;
        var scope = typeof currentScope !== "undefined" ? currentScope : "user";
        var bucket = archiveBucketFor("");
        try {
            var result = await apiRequest("/archive/restore", {
                method: "POST",
                body: JSON.stringify(archiveBody(path, bucket, scope)),
            });
            if (result && result.dryRun) {
                showNotification(archiveT("drive-gbarchive-dry-run", "Preview only"), "info");
            } else if (result && result.conflict) {
                showNotification(
                    archiveT("drive-gbarchive-restore-conflict", "An active file already exists at this path."),
                    "error"
                );
            } else {
                showNotification(
                    archiveT("drive-gbarchive-restore-success", "File restored to Drive"),
                    "success"
                );
            }
            loadArchiveBucketTab();
        } catch (err) {
            var message = err && err.status === 409
                ? archiveT("drive-gbarchive-restore-conflict", "An active file already exists at this path.")
                : archiveT("drive-gbarchive-restore-failed", "Could not restore the file.");
            showNotification(message, "error");
        }
    }

    async function moveToArchive(path, bucket) {
        if (!path) return;
        var scope = typeof currentScope !== "undefined" ? currentScope : "user";
        try {
            await apiRequest("/archive/move", {
                method: "POST",
                body: JSON.stringify(archiveBody(path, bucket, scope)),
            });
            showNotification(
                archiveT("drive-gbarchive-move-success", "File moved to archive"),
                "success"
            );
            if (typeof loadFiles === "function" && typeof currentPath !== "undefined") {
                loadFiles(currentPath, typeof currentBucket !== "undefined" ? currentBucket : "");
            }
        } catch (err) {
            var message = err && err.status === 409
                ? archiveT("drive-gbarchive-move-conflict", "An archived file already exists at this path.")
                : archiveT("drive-gbarchive-move-failed", "Could not archive the file.");
            showNotification(message, "error");
        }
    }

    function decorateContextMenu() {
        if (typeof window.showContextMenu !== "function") return;
        if (window.showContextMenu.__gbarchiveWrapped) return;
        var original = window.showContextMenu;
        var wrapped = function (x, y, path, type, bucket) {
            original.apply(this, arguments);
            if (type === "folder" || !path) return;
            var menu = document.getElementById("context-menu");
            if (!menu) return;
            var item = document.createElement("div");
            item.className = "context-menu-item";
            item.setAttribute("role", "menuitem");
            item.textContent = archiveT("drive-gbarchive-move", "Move to archive");
            item.addEventListener("click", function () {
                if (menu.style) menu.style.display = "none";
                moveToArchive(path, bucket);
            });
            var danger = menu.querySelector(".context-menu-item.danger");
            if (danger && danger.parentNode === menu) {
                menu.insertBefore(item, danger);
            } else {
                menu.appendChild(item);
            }
        };
        wrapped.__gbarchiveWrapped = true;
        window.showContextMenu = wrapped;
    }

    window.loadArchiveBucketTab = loadArchiveBucketTab;
    if (typeof window.showContextMenu === "function") {
        decorateContextMenu();
    } else if (typeof setTimeout === "function") {
        setTimeout(decorateContextMenu, 0);
    }
    window.DriveArchiveBucket = {
        load: loadArchiveBucketTab,
        restore: restoreFromArchive,
        move: moveToArchive,
        state: function () { return archiveState.data; },
    };
})();
