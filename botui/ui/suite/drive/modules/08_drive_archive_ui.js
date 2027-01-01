"use strict";

/* #4663 — Shared DOM/i18n helpers for Drive archive dialogs and actions. */
(function () {
    var STYLESHEET = "/suite/drive/styles/drive-archive-actions.css";
    var REASON_FALLBACK = {
        "unsupported_format": "This archive format is not supported for listing or extraction yet. Download the file to inspect it locally.",
        "codec_unavailable": "This compression codec is not available on the server. Download the file to inspect it locally.",
        "multi_volume_archive": "Multi-volume archives are not supported. Combine all volumes locally first.",
        "document_container_not_archive": "This is an Office document package, not a file archive. Open it in its app instead.",
        "encrypted_archive": "This archive or entry is password-protected. Content cannot be read without the password.",
        "password_required": "A password is required to read this archive.",
        "corrupt_archive": "The archive is corrupt and cannot be extracted safely.",
        "truncated_archive": "The archive is truncated or incomplete.",
        "traversal_blocked": "An entry tries to escape the destination folder (path traversal) and was refused.",
        "symlink_blocked": "The archive contains links; links are never extracted as active files.",
        "special_file_blocked": "The archive contains a special file or setuid entry and was refused.",
        "duplicate_entry": "The archive contains duplicate or case-colliding entry names.",
        "budget_exceeded": "The archive exceeds the entry or size budget.",
        "archive_bomb": "The archive compression ratio is unsafe (possible archive bomb).",
        "invalid_name": "The archive name or entry path is invalid.",
        "no_entries": "No extractable entries were selected.",
        "conflict": "A file with this name already exists in the destination.",
        "invalid_conflict_policy": "The conflict policy is not supported.",
        "not_found": "The archive or entry could not be found."
    };

    function t(key, fallback) {
        try {
            if (typeof window.gbT === "function") {
                var value = window.gbT(key, fallback);
                if (value) return value;
            }
        } catch (error) { /* fall back */ }
        return fallback;
    }

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined && text !== null) node.textContent = String(text);
        return node;
    }

    function notify(message, type) {
        if (typeof showNotification === "function") showNotification(message, type || "info");
        var region = document.getElementById("drive-live-status");
        if (region) region.textContent = message;
    }

    function ensureStyles() {
        if (document.getElementById("gb-archive-actions-style")) return;
        if (!document.head || !document.createElement) return;
        var link = document.createElement("link");
        link.id = "gb-archive-actions-style";
        link.rel = "stylesheet";
        link.href = STYLESHEET;
        document.head.appendChild(link);
    }

    function reasonMessage(error) {
        var code = error && error.code ? String(error.code) : "not_found";
        var key = "drive-archive-reason-" + code.replace(/_/g, "-");
        return t(key, REASON_FALLBACK[code] || (error && error.message) ||
            t("drive-archive-extract-failed", "Could not extract the archive"));
    }

    function currentFolder() {
        return typeof currentPath === "string" ? currentPath : "";
    }

    function resolveBucket(bucket) {
        if (bucket) return bucket;
        if (typeof getEffectiveBucket === "function") return getEffectiveBucket();
        return typeof currentBucket === "string" ? currentBucket : "";
    }

    function fileName(path) {
        return String(path || "").split("/").pop() || "archive";
    }

    function stripExtension(name) {
        var dot = name.lastIndexOf(".");
        return dot > 0 ? name.slice(0, dot) : name;
    }

    function defaultArchiveName(files, folders) {
        var total = files.length + folders.length;
        if (total !== 1) return "archive.zip";
        if (folders.length === 1) return fileName(folders[0]) + ".zip";
        return stripExtension(fileName(files[0])) + ".zip";
    }

    function reloadFolder(folder, bucket) {
        if (typeof loadFiles !== "function") return;
        try {
            var pending = loadFiles(folder || "", bucket || resolveBucket());
            if (pending && typeof pending.catch === "function") pending.catch(function () {});
        } catch (error) { /* listing refresh is best effort */ }
    }

    function closeOverlay(overlay, keyHandler) {
        if (keyHandler) document.removeEventListener("keydown", keyHandler, true);
        if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
    }

    function saveBlob(blob, name) {
        if (window.GBShared && typeof window.GBShared.saveBlob === "function") {
            window.GBShared.saveBlob(blob, name).catch(function () {
                notify(t("drive-archive-entry-unavailable", "This entry cannot be previewed"), "error");
            });
            return;
        }
        var url = URL.createObjectURL(blob);
        var link = document.createElement("a");
        link.href = url;
        link.download = name;
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(function () { URL.revokeObjectURL(url); }, 5000);
    }

    function serverArchiveSummary(metadata, summary) {
        if (!metadata || !metadata.format || !summary || typeof summary !== "object") return null;
        if (typeof summary.format !== "string" || !summary.format) return null;
        if (!Array.isArray(summary.entries) && !summary.status && !summary.reason) return null;
        var original = metadata.facts && metadata.facts.archive ? metadata.facts.archive : {};
        var entries = (Array.isArray(summary.entries) ? summary.entries : []).map(function (entry) {
            var name = String(entry && entry.name || "");
            var directory = !!(entry && entry.directory) || /\/$/.test(name);
            return {
                name: name,
                size: Number(entry && entry.size) || 0,
                compressedSize: entry && entry.compressedSize !== undefined && entry.compressedSize !== null
                    ? Number(entry.compressedSize) : null,
                modified: entry && entry.modified ? entry.modified : null,
                encrypted: !!(entry && entry.encrypted),
                directory: directory,
                entryType: entry && entry.entryType ? entry.entryType : (directory ? "directory" : "file")
            };
        });
        var topNames = [];
        entries.forEach(function (entry) {
            var top = entry.name.split("/")[0];
            if (top && topNames.indexOf(top) === -1 && topNames.length < 100) topNames.push(top);
        });
        var archive = {
            format: summary.format,
            entryCount: typeof summary.entryCount === "number" ? summary.entryCount : entries.length,
            totalUncompressed: typeof summary.totalUncompressed === "number"
                ? summary.totalUncompressed : original.totalUncompressed,
            totalCompressed: typeof summary.totalCompressed === "number"
                ? summary.totalCompressed : original.totalCompressed,
            ratio: summary.ratio !== undefined ? summary.ratio : original.ratio,
            encrypted: summary.encrypted === true,
            originalName: summary.originalName || original.originalName || null,
            entries: entries,
            topLevelNames: topNames.length ? topNames : (original.topLevelNames || []),
            truncated: summary.truncated === true,
            corrupt: summary.corrupt === true,
            reason: summary.reason || null,
            status: summary.status || "ok"
        };
        var merged = Object.assign({}, metadata, { facts: Object.assign({}, metadata.facts || {}) });
        merged.facts.archive = archive;
        var status = String(summary.status || "ok");
        if (status === "encrypted" || status === "truncated" || status === "corrupt" || status === "ok") {
            merged.status = status;
            merged.status_code = "metadata-" + status;
        }
        return merged;
    }

    window.DriveArchiveUi = {
        t: t,
        el: el,
        notify: notify,
        ensureStyles: ensureStyles,
        reasonMessage: reasonMessage,
        currentFolder: currentFolder,
        resolveBucket: resolveBucket,
        fileName: fileName,
        stripExtension: stripExtension,
        defaultArchiveName: defaultArchiveName,
        reloadFolder: reloadFolder,
        closeOverlay: closeOverlay,
        saveBlob: saveBlob,
        serverArchiveSummary: serverArchiveSummary
    };
})();
