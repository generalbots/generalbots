"use strict";
/* #4267 — Drive deep link into Project: fetch the selected Drive .mpp and
 * open the same preview-before-commit flow used by desktop and mobile. */
(function (window, document) {
    function t(key, fallback, params) {
        return typeof window.projectT === "function" ? window.projectT(key, fallback, params) : fallback;
    }

    function queryParams() {
        var strings = {};
        try {
            var query = new URLSearchParams(window.location.search || "");
            query.forEach(function (value, key) { strings[key] = value; });
        } catch (error) { /* ignore malformed query */ }
        var app = window.__gbAppParams__ || {};
        Object.keys(app).forEach(function (key) {
            if (strings[key] == null && app[key] != null) strings[key] = String(app[key]);
        });
        return strings;
    }

    function driveSource() {
        var params = queryParams();
        var path = params.drive_path || params.path || params.file || "";
        var bucket = params.drive_bucket || params.bucket || "";
        if (!path) return null;
        return { path: String(path), bucket: String(bucket) };
    }

    function showFailure(message) {
        if (typeof window.showProjectImportNotice === "function") {
            window.showProjectImportNotice(message, [], "error");
        } else if (typeof window.projectAlert === "function") {
            window.projectAlert(message);
        }
    }

    async function loadDriveBytes(source) {
        var resp = await fetch("/api/files/download-inline", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ bucket: source.bucket, path: source.path, scope: "bot" })
        });
        if (!resp.ok) throw new Error("HTTP " + resp.status);
        return resp.blob();
    }

    async function openDriveFile(source) {
        if (!source || !source.path) return false;
        var capability = window.GBProjectMpp;
        if (!capability || typeof capability.canOpen !== "function" || !capability.canOpen(source.path)) {
            showFailure(t("project-import-mpp-unsupported",
                "Native Microsoft Project (.mpp) files cannot be read here. In Microsoft Project, choose File > Save As > XML, then choose Open again. No project was created."));
            return false;
        }
        try {
            var blob = await loadDriveBytes(source);
            var fileName = String(source.path).split("/").pop() || "plan.mpp";
            var file = typeof File === "function"
                ? new File([blob], fileName, { type: capability.capability.mime })
                : blob;
            if (file && !file.name) file.name = fileName;
            var input = document.getElementById("project-import-input");
            if (!input) return false;
            input.setAttribute("data-allow-mpp", "1");
            input.value = "";
            if (window.ProjectImportRevision && typeof window.ProjectImportRevision.offerMode === "function") {
                window.ProjectImportRevision.offerMode(file, input, function () {
                    if (typeof window.performImportFile === "function") {
                        window.performImportFile(file, input);
                    }
                });
                return true;
            }
            if (typeof window.performImportFile === "function") {
                await window.performImportFile(file, input);
                return true;
            }
        } catch (error) {
            showFailure(t("project-import-failed", "Import failed: {error}", {
                error: error && error.message ? error.message : String(error)
            }));
        }
        return false;
    }

    function boot() {
        var source = driveSource();
        if (source) openDriveFile(source);
    }

    window.ProjectDriveImport = {
        boot: boot,
        openDriveFile: openDriveFile,
        driveSource: driveSource
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})(window, document);
