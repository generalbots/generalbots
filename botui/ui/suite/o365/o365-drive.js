"use strict";
/* Drive tab table, breadcrumb and folder navigation for the o365 app. */
(function (global) {
    function net() { return global.O365Net || null; }

    function t(key, fallback, params) {
        if (net()) return net().t(key, fallback, params);
        if (typeof global.gbT === "function") return global.gbT(key, fallback, params || {});
        return fallback == null ? key : String(fallback);
    }

    function esc(value) {
        if (net()) return net().escapeHtml(value);
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function icon(name, size) {
        return global.GBIcons && typeof global.GBIcons.html === "function"
            ? global.GBIcons.html(name, size) : "";
    }

    function formatWhen(value) {
        if (!value) return "";
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        if (typeof global.gbFormatDateTime === "function") {
            try { return global.gbFormatDateTime(date); } catch (_) { /* fall through */ }
        }
        try { return date.toLocaleString(); } catch (_) { return String(value); }
    }

    function renderBreadcrumb(state, actions) {
        var el = document.getElementById("onedrive-breadcrumb");
        if (!el) return;
        var stack = Array.isArray(state.folderStack) ? state.folderStack : [];
        el.innerHTML = stack.map(function (folder, index) {
            var name = (typeof folder === "object" && folder) ? (folder.name || folder.id || "Folder") : String(folder);
            if (index === stack.length - 1) {
                return '<span class="o365-breadcrumb-current">' + esc(String(name)) + '</span>';
            }
            return '<button type="button" class="o365-breadcrumb-item" data-o365-bc-index="' + index + '">'
                + esc(String(name)) + '</button><span class="o365-breadcrumb-sep">/</span>';
        }).join("");
        if (typeof el.querySelectorAll !== "function") return;
        el.querySelectorAll("[data-o365-bc-index]").forEach(function (button) {
            button.addEventListener("click", function () {
                var index = parseInt(this.getAttribute("data-o365-bc-index"), 10);
                if (!isNaN(index) && actions && typeof actions.navigateTo === "function") {
                    actions.navigateTo(index);
                }
            });
        });
    }

    function bindActions(root, state, actions) {
        if (!root || typeof root.querySelectorAll !== "function") return;
        root.querySelectorAll("[data-o365-nav-id]").forEach(function (button) {
            button.addEventListener("click", function () {
                if (actions && typeof actions.navigateFolder === "function") {
                    actions.navigateFolder(
                        this.getAttribute("data-o365-nav-id") || "",
                        this.getAttribute("data-o365-nav-name") || "",
                        this.getAttribute("data-o365-parent-id") || state.currentFolder
                    );
                }
            });
        });
        root.querySelectorAll("[data-o365-dl-id]").forEach(function (button) {
            button.addEventListener("click", function () {
                if (actions && typeof actions.downloadFile === "function") {
                    actions.downloadFile(
                        this.getAttribute("data-o365-dl-id") || "",
                        this.getAttribute("data-o365-dl-name") || ""
                    );
                }
            });
        });
    }

    function render(state, actions) {
        var tbody = document.getElementById("onedrive-tbody");
        if (!tbody) return;
        renderBreadcrumb(state, actions);
        var files = state && Array.isArray(state.onedriveFiles) ? state.onedriveFiles : [];
        if (state && state.errors && state.errors.onedrive) {
            var failure = state.errors.onedrive;
            var label = failure.status === 403
                ? t("o365-status-denied", "Permission denied")
                : (failure.status === 401
                    ? t("o365-error-auth", "Your session has expired. Sign in again.")
                    : t("o365-status-error", "Could not load"));
            tbody.innerHTML = '<tr><td colspan="5" class="o365-empty"><strong>' + esc(label)
                + '</strong><br><span>' + esc(t("o365-error-desc", "The request failed. Check the connection and try again."))
                + '</span><br><button type="button" class="o365-btn" data-o365-refresh="onedrive">'
                + esc(t("o365-retry", "Try again")) + '</button></td></tr>';
            return;
        }
        if (!files.length) {
            var stack = Array.isArray(state.folderStack) ? state.folderStack : [];
            var currentName = stack.length ? stack[stack.length - 1].name : state.currentFolder;
            tbody.innerHTML = '<tr><td colspan="5" class="o365-empty">'
                + '<strong>' + esc(t("o365-empty-folder-title", "Folder is empty")) + '</strong><br>'
                + '<span>' + esc(String(currentName || "")) + '</span><br>'
                + '<button type="button" class="o365-btn" data-o365-action="seed-fixtures">'
                + esc(t("o365-load-sample-data", "Load sample data")) + '</button>'
                + '</td></tr>';
            return;
        }
        tbody.innerHTML = files.map(function (file) {
            var isFolder = file && (file.is_folder === true || file.type === "folder");
            var safeId = String(file.id == null ? "" : file.id);
            var safeName = String(file.name == null ? "" : file.name);
            var safeType = isFolder ? "folder" : "file";
            var nameCell = isFolder
                ? '<button type="button" class="o365-link-btn" data-o365-nav-id="' + esc(safeId)
                    + '" data-o365-nav-name="' + esc(safeName) + '" data-o365-parent-id="'
                    + esc(String(state.currentFolder || "root")) + '">' + esc(safeName) + '</button>'
                : '<span>' + esc(safeName) + '</span>';
            var actionCell = isFolder
                ? '<button class="o365-btn" type="button" data-o365-nav-id="' + esc(safeId)
                    + '" data-o365-nav-name="' + esc(safeName) + '" data-o365-parent-id="'
                    + esc(String(state.currentFolder || "root")) + '">'
                    + esc(t("o365-open-folder", "Open")) + '</button>'
                : '<button class="o365-btn" type="button" data-o365-dl-id="' + esc(safeId)
                    + '" data-o365-dl-name="' + esc(safeName) + '">'
                    + esc(t("o365-download", "Download")) + '</button>';
            return '<tr>'
                + '<td>' + (isFolder ? icon("folder", 14) : icon("file", 14)) + ' ' + nameCell + '</td>'
                + '<td><span class="o365-badge ' + safeType + '">' + esc(t("o365-type-" + safeType, safeType)) + '</span></td>'
                + '<td>' + esc(formatWhen(file.last_modified || file.modified)) + '</td>'
                + '<td>' + esc(String(file.size_bytes != null ? file.size_bytes : (file.size || "--"))) + '</td>'
                + '<td>' + actionCell + '</td>'
                + '</tr>';
        }).join("");
        bindActions(tbody, state, actions);
        if (state.focusAfterLoadId) {
            var focusId = String(state.focusAfterLoadId);
            state.focusAfterLoadId = null;
            var focusNode = typeof tbody.querySelector === "function"
                ? tbody.querySelector('[data-o365-nav-id="' + focusId.replace(/"/g, '\\"') + '"]') : null;
            if (focusNode && typeof focusNode.focus === "function") focusNode.focus();
        }
    }

    global.O365Drive = { render: render };
})(window);
