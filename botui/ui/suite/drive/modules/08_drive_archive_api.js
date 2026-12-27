"use strict";

/* #4663 — Drive archive API client (/api/files/archive*). */
(function () {
    function base() {
        return typeof API_BASE === "string" ? API_BASE : "/api/files";
    }

    function archiveScope(scope) {
        if (scope) return scope;
        return typeof currentScope === "string" ? currentScope : "user";
    }

    function archiveBucket(bucket) {
        if (bucket) return bucket;
        if (typeof getEffectiveBucket === "function") return getEffectiveBucket();
        return typeof currentBucket === "string" ? currentBucket : "";
    }

    function headers(extra) {
        var defaults = extra || {};
        if (typeof driveAuthHeaders === "function") return driveAuthHeaders(defaults);
        if (window.GBSessionCompat && typeof window.GBSessionCompat.headers === "function") {
            return window.GBSessionCompat.headers(defaults);
        }
        return Object.assign({}, defaults);
    }

    function query(params) {
        var parts = [];
        Object.keys(params || {}).forEach(function (key) {
            var value = params[key];
            if (value === undefined || value === null || value === "") return;
            parts.push(encodeURIComponent(key) + "=" + encodeURIComponent(String(value)));
        });
        return parts.length ? "?" + parts.join("&") : "";
    }

    function archiveError(body, status, fallback) {
        var message = body && (body.error || body.message);
        var error = new Error(message || fallback || ("HTTP " + status));
        error.status = status;
        if (body && body.code) error.code = body.code;
        return error;
    }

    async function jsonRequest(url, options, fallback) {
        var response = await fetch(url, options);
        if (!response.ok) {
            var body = await response.json().catch(function () { return null; });
            throw archiveError(body, response.status, fallback);
        }
        return response.json();
    }

    async function listArchive(path, options) {
        var opts = options || {};
        var params = {
            bucket: archiveBucket(opts.bucket),
            path: path,
            scope: archiveScope(opts.scope),
            page: opts.page,
            page_size: opts.pageSize,
            folder: opts.folder
        };
        return jsonRequest(base() + "/archive" + query(params), {
            method: "GET",
            headers: headers()
        }, "Could not list archive");
    }

    async function fetchEntryArchive(path, entry, options) {
        var opts = options || {};
        var params = {
            bucket: archiveBucket(opts.bucket),
            path: path,
            entry: entry,
            scope: archiveScope(opts.scope),
            download: opts.download ? "1" : ""
        };
        var response = await fetch(base() + "/archive/entry" + query(params), {
            method: "GET",
            headers: headers()
        });
        if (!response.ok) {
            var body = await response.json().catch(function () { return null; });
            throw archiveError(body, response.status, "Could not read archive entry");
        }
        var blob = await response.blob();
        var disposition = response.headers && response.headers.get
            ? (response.headers.get("Content-Disposition") || "") : "";
        var match = /filename="?([^";]+)"?/i.exec(disposition);
        return {
            blob: blob,
            fileName: match ? match[1] : String(entry || "download").split("/").pop(),
            contentType: response.headers && response.headers.get
                ? (response.headers.get("Content-Type") || "") : ""
        };
    }

    function postArchive(endpoint, payload, fallback) {
        return jsonRequest(base() + endpoint, {
            method: "POST",
            headers: headers({ "Content-Type": "application/json" }),
            body: JSON.stringify(payload)
        }, fallback);
    }

    function extract(payload) {
        var body = Object.assign({
            bucket: archiveBucket(payload && payload.bucket),
            scope: archiveScope(payload && payload.scope)
        }, payload || {});
        return postArchive("/archive/extract", body, "Could not extract archive");
    }

    function extractEntry(payload) {
        var body = Object.assign({
            bucket: archiveBucket(payload && payload.bucket),
            scope: archiveScope(payload && payload.scope)
        }, payload || {});
        return postArchive("/archive/extract-entry", body, "Could not extract archive entry");
    }

    function compress(payload) {
        var body = Object.assign({
            bucket: archiveBucket(payload && payload.bucket),
            scope: archiveScope(payload && payload.scope)
        }, payload || {});
        return postArchive("/archive/compress", body, "Could not create ZIP archive");
    }

    window.DriveArchiveApi = {
        list: listArchive,
        entry: fetchEntryArchive,
        extract: extract,
        extractEntry: extractEntry,
        compress: compress
    };
})();
