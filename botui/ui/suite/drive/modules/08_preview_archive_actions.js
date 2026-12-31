"use strict";

/* #4663 — Archive extraction, entry preview/download and Compress-to-ZIP
   entry points (context menu, selection toolbar and preview actions). */
(function () {
    function ui() {
        return window.DriveArchiveUi;
    }

    async function extractArchive(context, options) {
        var u = ui();
        if (!window.DriveArchiveApi || !u) return null;
        var opts = options || {};
        var mode = opts.mode || "all";
        var destination = opts.destination !== undefined ? opts.destination : u.currentFolder();
        var payload = {
            bucket: u.resolveBucket(context && context.bucket),
            path: context && context.path ? context.path : opts.path,
            destination: destination,
            create_folder: opts.createFolder === undefined
                ? (mode === "all" || mode === "selected")
                : !!opts.createFolder,
            conflict_policy: opts.conflictPolicy || "keep_both"
        };
        if (opts.entries && opts.entries.length) payload.entries = opts.entries;
        if (!payload.path) return null;
        u.notify(u.t("drive-archive-extract-progress", "Extracting archive…"), "info");
        try {
            var result = await window.DriveArchiveApi.extract(payload);
            var message = u.t("drive-archive-extract-success", "Archive extracted");
            if (result && typeof result.created === "number") {
                message += " (" + result.created + " / " + (result.created + (result.skipped || 0)) + ")";
            }
            u.notify(message, "success");
            u.reloadFolder(destination, payload.bucket);
            return result;
        } catch (error) {
            u.notify(u.reasonMessage(error), "error");
            return null;
        }
    }

    function extractAll(context) {
        return extractArchive(context, { mode: "all", conflictPolicy: "keep_both" });
    }

    function extractHere(context) {
        return extractArchive(context,
            { mode: "here", createFolder: false, conflictPolicy: "keep_both" });
    }

    function extractSelected(context, entries) {
        var u = ui();
        if (!u) return null;
        if (!entries || !entries.length) {
            u.notify(u.t("drive-archive-reason-no-entries",
                "No extractable entries were selected."), "warning");
            return null;
        }
        return extractArchive(context,
            { mode: "selected", entries: entries, conflictPolicy: "keep_both" });
    }

    function extractEntry(context, entry) {
        var u = ui();
        if (!window.DriveArchiveApi || !u || !context || !context.path || !entry) return null;
        u.notify(u.t("drive-archive-extract-progress", "Extracting archive…"), "info");
        return window.DriveArchiveApi.extractEntry({
            bucket: u.resolveBucket(context.bucket),
            path: context.path,
            entry: entry,
            destination: u.currentFolder(),
            conflict_policy: "keep_both"
        }).then(function (result) {
            u.notify(u.t("drive-archive-extract-success", "Archive extracted"), "success");
            u.reloadFolder(u.currentFolder(), context.bucket);
            return result;
        }).catch(function (error) {
            u.notify(u.reasonMessage(error), "error");
            return null;
        });
    }

    function closeEntryPreview() {
        var overlay = document.getElementById("gb-archive-entry-preview");
        if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
        if (closeEntryPreview.keyHandler) {
            document.removeEventListener("keydown", closeEntryPreview.keyHandler, true);
            closeEntryPreview.keyHandler = null;
        }
        if (closeEntryPreview.objectUrl) {
            URL.revokeObjectURL(closeEntryPreview.objectUrl);
            closeEntryPreview.objectUrl = null;
        }
    }

    function downloadEntry(context, entry) {
        var u = ui();
        if (!window.DriveArchiveApi || !u || !context || !context.path) return null;
        return window.DriveArchiveApi.entry(context.path, entry, {
            bucket: u.resolveBucket(context.bucket),
            download: true
        }).then(function (got) {
            u.saveBlob(got.blob, got.fileName || u.fileName(entry));
            return got;
        }).catch(function (error) {
            u.notify(u.reasonMessage(error), "error");
            return null;
        });
    }

    function previewEntry(context, entry) {
        var u = ui();
        if (!window.DriveArchiveApi || !u || !context || !context.path) return null;
        u.ensureStyles();
        closeEntryPreview();
        var overlay = u.el("div", "gb-archive-overlay");
        overlay.id = "gb-archive-entry-preview";
        overlay.setAttribute("role", "dialog");
        overlay.setAttribute("aria-modal", "true");
        overlay.setAttribute("aria-label", u.t("drive-archive-entry-preview", "Preview"));
        var box = u.el("div", "gb-archive-dialog");
        var head = u.el("div", "gb-archive-dialog-head");
        head.appendChild(u.el("h3", "gb-archive-dialog-title", u.fileName(entry)));
        var close = u.el("button", "gb-archive-icon-btn", "\u00d7");
        close.type = "button";
        close.setAttribute("aria-label", u.t("drive-archive-close", "Close"));
        head.appendChild(close);
        box.appendChild(head);
        var body = u.el("div", "gb-archive-dialog-body");
        body.appendChild(u.el("p", "gb-archive-status",
            u.t("drive-archive-preview-loading", "Loading entry…")));
        var footer = u.el("div", "gb-archive-dialog-actions");
        var download = u.el("button", "gb-archive-btn",
            u.t("drive-archive-entry-download", "Download"));
        download.type = "button";
        footer.appendChild(download);
        box.appendChild(body);
        box.appendChild(footer);
        overlay.appendChild(box);
        document.body.appendChild(overlay);
        var keyHandler = function (event) {
            if (event.key === "Escape") { event.preventDefault(); closeEntryPreview(); }
        };
        document.addEventListener("keydown", keyHandler, true);
        close.addEventListener("click", function () { u.closeOverlay(overlay, keyHandler); });
        overlay.addEventListener("click", function (event) {
            if (event.target === overlay) u.closeOverlay(overlay, keyHandler);
        });
        download.addEventListener("click", function () { downloadEntry(context, entry); });
        closeEntryPreview.keyHandler = keyHandler;
        close.focus();
        return window.DriveArchiveApi.entry(context.path, entry, {
            bucket: u.resolveBucket(context.bucket)
        }).then(function (got) {
            while (body.firstChild) body.removeChild(body.firstChild);
            var type = String(got.contentType || "").toLowerCase();
            if (type.indexOf("text/") === 0) {
                return got.blob.text().then(function (text) {
                    body.appendChild(u.el("pre", "gb-archive-entry-text", text));
                    return got;
                });
            }
            if (type.indexOf("image/") === 0) {
                var url = URL.createObjectURL(got.blob);
                closeEntryPreview.objectUrl = url;
                var img = u.el("img", "gb-archive-entry-image");
                img.src = url;
                img.alt = u.fileName(entry);
                body.appendChild(img);
                return got;
            }
            body.appendChild(u.el("p", "gb-archive-status",
                u.t("drive-archive-entry-unavailable", "This entry cannot be previewed")));
            return got;
        }).catch(function (error) {
            while (body.firstChild) body.removeChild(body.firstChild);
            var boxError = u.el("div", "gb-archive-error", u.reasonMessage(error));
            boxError.setAttribute("role", "alert");
            body.appendChild(boxError);
            return null;
        });
    }

    function extractTo(context) {
        if (!window.DriveArchiveDialog) return null;
        return window.DriveArchiveDialog.promptDestination().then(function (destination) {
            if (destination === null) return null;
            return extractArchive(context, {
                mode: "to",
                destination: destination,
                createFolder: false,
                conflictPolicy: "keep_both"
            });
        });
    }

    function openCompressDialog(selection, bucket) {
        if (window.DriveArchiveDialog) {
            window.DriveArchiveDialog.openCompressDialog(selection, bucket);
        }
    }

    function driveElementType(path) {
        var selector = '[data-path="' + String(path).replace(/["\\]/g, "\\$&") + '"]';
        try {
            var node = document.querySelector(selector);
            if (node && node.dataset) return node.dataset.type || "";
        } catch (error) { /* selector support */ }
        return "";
    }

    function selectionForPath(path, isFolder) {
        var selected = typeof selectedFiles !== "undefined" && selectedFiles
            ? Array.from(selectedFiles) : [];
        var paths = selected.indexOf(path) !== -1 && selected.length > 1 ? selected : [path];
        var files = [];
        var folders = [];
        paths.forEach(function (candidate) {
            var type = candidate === path
                ? (isFolder ? "folder" : driveElementType(candidate))
                : driveElementType(candidate);
            if (type === "folder") folders.push(candidate);
            else files.push(candidate);
        });
        return { files: files, folders: folders };
    }

    function compressFromMenu(path, bucket, isFolder) {
        openCompressDialog(selectionForPath(path, !!isFolder), bucket);
    }

    function compressSelection() {
        var u = ui();
        var selected = typeof selectedFiles !== "undefined" && selectedFiles
            ? Array.from(selectedFiles) : [];
        if (!selected.length) {
            if (u) u.notify(u.t("drive-archive-reason-no-entries",
                "No extractable entries were selected."), "warning");
            return;
        }
        var files = [];
        var folders = [];
        selected.forEach(function (path) {
            if (driveElementType(path) === "folder") folders.push(path);
            else files.push(path);
        });
        openCompressDialog({ files: files, folders: folders }, u ? u.resolveBucket() : "");
    }

    function injectSelectionButton() {
        var u = ui();
        if (!u || document.getElementById("archive-compress-selected-btn")) return;
        var actions = document.querySelector(".selection-actions");
        if (!actions || !document.createElement) return;
        var button = u.el("button", "action-btn");
        button.id = "archive-compress-selected-btn";
        button.type = "button";
        var label = u.t("drive-archive-compress", "Compress to ZIP");
        button.title = label;
        button.setAttribute("aria-label", label);
        button.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 8V21H3V8"></path><path d="M1 3h22v5H1z"></path><path d="M10 12h4"></path></svg>';
        button.addEventListener("click", compressSelection);
        var close = actions.querySelector(".close-selection");
        if (close && typeof actions.insertBefore === "function") actions.insertBefore(button, close);
        else actions.appendChild(button);
    }

    function bindToolbarInjection() {
        var u = ui();
        if (!u) return;
        u.ensureStyles();
        injectSelectionButton();
        if (document.addEventListener) {
            document.addEventListener("gb-window-changed", function () {
                setTimeout(injectSelectionButton, 0);
            });
        }
        if (typeof MutationObserver === "function" && document.body) {
            var observer = new MutationObserver(function () {
                if (!document.getElementById("archive-compress-selected-btn")) injectSelectionButton();
            });
            observer.observe(document.body, { childList: true, subtree: true });
        }
    }

    window.DriveArchiveActions = {
        extractAll: extractAll,
        extractHere: extractHere,
        extractTo: extractTo,
        extractSelected: extractSelected,
        extractEntry: extractEntry,
        previewEntry: previewEntry,
        downloadEntry: downloadEntry,
        compressFromMenu: compressFromMenu,
        compressSelection: compressSelection,
        openCompressDialog: openCompressDialog
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", bindToolbarInjection);
    } else {
        bindToolbarInjection();
    }
})();
