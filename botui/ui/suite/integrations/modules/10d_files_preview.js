"use strict";

/* Files tab — metadata and a sandboxed preview (#3141 items 3 and 6).
   Nothing is downloaded until the operator presses the preview button; the
   bytes come from the authenticated download route, never from an <img src>
   that would skip the permission check. */

(function (namespace) {
    var TEXT_LIMIT = 200 * 1024;
    var INLINE_LIMIT = 10 * 1024 * 1024;

    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function releasePreview(state) {
        var files = state.files;
        if (files && files.previewUrl) {
            try {
                URL.revokeObjectURL(files.previewUrl);
            } catch (ignore) { /* already released */ }
            files.previewUrl = "";
        }
    }

    namespace.filesClosePreview = function (root) {
        var state = namespace.getState(root);
        if (!state) {
            return;
        }
        releasePreview(state);
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        files.previewItem = null;
        files.previewStatus = "idle";
        files.previewError = "";
        namespace.filesRenderPreview(root);
    };

    namespace.filesPreview = function (root, entry) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files || !entry) {
            return;
        }
        releasePreview(state);
        files.previewItem = entry;
        files.previewStatus = "idle";
        files.previewError = "";
        files.previewKind = namespace.filesPreviewKind(entry);
        namespace.filesRenderPreview(root);
        namespace.filesAudit("preview", { provider: entry.provider, item: entry.id });
    };

    namespace.filesPreviewKind = function (entry) {
        if (!entry) {
            return "none";
        }
        if (entry.isFolder) {
            return "folder";
        }
        if (entry.googleNative) {
            return "native";
        }
        var mime = entry.mime || "";
        if (mime.indexOf("image/") === 0) {
            return "image";
        }
        if (mime.indexOf("pdf") !== -1) {
            return "pdf";
        }
        if (mime.indexOf("text/") === 0 || /json|xml|csv|javascript/.test(mime)) {
            return "text";
        }
        return "none";
    };

    function metadataRow(list, label, value) {
        if (!value) {
            return;
        }
        var term = document.createElement("dt");
        term.textContent = label;
        var detail = document.createElement("dd");
        detail.textContent = value;
        list.appendChild(term);
        list.appendChild(detail);
    }

    function renderMetadata(container, entry) {
        var list = document.createElement("dl");
        list.className = "integrations-files-preview-meta";
        metadataRow(list, t("integrations-files-name", "Name"), entry.name);
        metadataRow(list, t("integrations-files-type", "Type"), namespace.filesTypeLabel(entry));
        metadataRow(list, t("integrations-files-size", "Size"),
            entry.isFolder ? "" : namespace.filesFormatBytes(entry.size));
        metadataRow(list, t("integrations-files-modified", "Modified"), namespace.filesFormatDate(entry.modified));
        metadataRow(list, t("integrations-files-provider", "Provider"),
            namespace.filesProviderLabel(entry.provider));
        container.appendChild(list);
    }

    function renderNativeFormats(container, entry) {
        var note = document.createElement("p");
        note.className = "integrations-files-preview-note";
        note.textContent = t(
            "integrations-files-native-note",
            "A Google document has no bytes to preview. Choose an export format when importing."
        );
        container.appendChild(note);
        if (!entry.exportFormats.length) {
            return;
        }
        var list = document.createElement("ul");
        list.className = "integrations-files-preview-formats";
        entry.exportFormats.forEach(function (format) {
            var item = document.createElement("li");
            item.textContent = format.format + (format.extension ? " (" + format.extension + ")" : "");
            list.appendChild(item);
        });
        container.appendChild(list);
    }

    function renderBody(container, entry) {
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        if (files.previewStatus === "loading") {
            var loading = document.createElement("p");
            loading.className = "integrations-files-preview-note";
            loading.textContent = t("integrations-files-preview-loading", "Loading preview…");
            container.appendChild(loading);
            return;
        }
        if (files.previewStatus === "error") {
            var failure = document.createElement("p");
            failure.className = "integrations-files-preview-error";
            failure.textContent = files.previewError;
            container.appendChild(failure);
            return;
        }
        if (files.previewStatus === "ready") {
            if (files.previewKind === "image" && files.previewUrl) {
                var image = document.createElement("img");
                image.className = "integrations-files-preview-image";
                image.src = files.previewUrl;
                image.alt = entry.name;
                container.appendChild(image);
                return;
            }
            if (files.previewKind === "pdf" && files.previewUrl) {
                var frame = document.createElement("iframe");
                frame.className = "integrations-files-preview-frame";
                frame.setAttribute("sandbox", "");
                frame.setAttribute("referrerpolicy", "no-referrer");
                frame.title = t("integrations-files-preview-title", "File preview");
                frame.src = files.previewUrl;
                container.appendChild(frame);
                return;
            }
            if (files.previewKind === "text" && files.previewText) {
                var pre = document.createElement("pre");
                pre.className = "integrations-files-preview-text";
                pre.textContent = files.previewText;
                container.appendChild(pre);
                return;
            }
        }
        if (files.previewKind === "native") {
            renderNativeFormats(container, entry);
            return;
        }
        if (files.previewKind === "folder") {
            var folderNote = document.createElement("p");
            folderNote.className = "integrations-files-preview-note";
            folderNote.textContent = t(
                "integrations-files-folder-note",
                "A folder imports everything inside it. Open it to choose individual files."
            );
            container.appendChild(folderNote);
            return;
        }
        var unsupported = document.createElement("p");
        unsupported.className = "integrations-files-preview-note";
        unsupported.textContent = entry.provider === "sharepoint"
            ? t(
                "integrations-files-sharepoint-preview-note",
                "SharePoint library files open in SharePoint; import from a library is not available yet."
            )
            : t("integrations-files-preview-unsupported", "This file type has no inline preview.");
        container.appendChild(unsupported);
    }

    namespace.filesRenderPreview = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        var region = root.querySelector("[data-files-preview]");
        if (!state || !files || !region) {
            return;
        }
        var entry = files.previewItem;
        region.innerHTML = "";
        region.hidden = !entry;
        if (!entry) {
            return;
        }
        var header = document.createElement("div");
        header.className = "integrations-files-preview-header";
        var heading = document.createElement("h3");
        heading.textContent = entry.name;
        header.appendChild(heading);
        var close = document.createElement("button");
        close.type = "button";
        close.className = "integrations-files-preview-close";
        close.setAttribute("data-files-preview-close", "1");
        close.textContent = t("action-close", "Close");
        header.appendChild(close);
        region.appendChild(header);

        renderMetadata(region, entry);

        var actions = document.createElement("div");
        actions.className = "integrations-files-preview-actions";
        if (files.previewKind !== "none" && files.previewKind !== "folder" && files.previewKind !== "native") {
            var load = document.createElement("button");
            load.type = "button";
            load.className = "integrations-button integrations-button-subtle";
            load.setAttribute("data-files-preview-load", "1");
            load.disabled = files.previewStatus === "loading";
            load.textContent = t("integrations-files-preview-load", "Load preview");
            actions.appendChild(load);
        }
        if (entry.webUrl) {
            var open = document.createElement("a");
            open.className = "integrations-button integrations-button-subtle";
            open.href = entry.webUrl;
            open.target = "_blank";
            open.rel = "noopener noreferrer";
            open.textContent = t("integrations-files-open-provider", "Open in provider");
            actions.appendChild(open);
        }
        if (actions.childElementCount) {
            region.appendChild(actions);
        }

        var body = document.createElement("div");
        body.className = "integrations-files-preview-body";
        renderBody(body, entry);
        region.appendChild(body);
    };

    namespace.filesLoadPreview = async function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files || !files.previewItem) {
            return;
        }
        var entry = files.previewItem;
        if (!entry.download) {
            files.previewStatus = "error";
            files.previewError = t(
                "integrations-files-preview-unavailable",
                "This preview is not available from this connection."
            );
            namespace.filesRenderPreview(root);
            return;
        }
        if (entry.size > INLINE_LIMIT) {
            files.previewStatus = "error";
            files.previewError = t(
                "integrations-files-preview-too-large",
                "This file is too large for an inline preview; import it to read the full document."
            );
            namespace.filesRenderPreview(root);
            return;
        }
        releasePreview(state);
        files.previewStatus = "loading";
        files.previewError = "";
        namespace.filesRenderPreview(root);
        try {
            var response = await namespace.filesRaw(entry.download);
            var blob = await response.blob();
            if (files.previewKind === "text") {
                var text = await blob.slice(0, TEXT_LIMIT).text();
                files.previewText = text;
            } else {
                files.previewUrl = URL.createObjectURL(blob);
            }
            files.previewStatus = "ready";
        } catch (error) {
            files.previewStatus = "error";
            files.previewError = namespace.filesErrorMessage(error);
        }
        namespace.filesRenderPreview(root);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
