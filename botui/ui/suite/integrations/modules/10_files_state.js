"use strict";

/* Files tab — shared provider file browser (#3141).
   State, endpoint builders and normalisers. Every provider answer is reduced to
   one entry shape here so the tree, list, preview and transfer modules never
   branch on Google Drive vs OneDrive vs SharePoint again. */

(function (namespace) {
    namespace.filesProviders = [
        { slug: "gdrive", label: "Google Drive", key: "integrations-files-provider-gdrive" },
        { slug: "onedrive", label: "OneDrive", key: "integrations-files-provider-onedrive" },
        { slug: "sharepoint", label: "SharePoint", key: "integrations-files-provider-sharepoint" }
    ];

    namespace.filesProviderLabel = function (slug) {
        var found = namespace.filesProviders.filter(function (provider) {
            return provider.slug === slug;
        })[0];
        if (!found) {
            return slug || "";
        }
        return typeof window.gbT === "function" ? window.gbT(found.key, found.label) : found.label;
    };

    namespace.filesInit = function (state) {
        if (state.files) {
            return state.files;
        }
        state.files = {
            installed: false,
            status: "idle",
            error: "",
            errorCode: "",
            provider: "",
            connections: [],
            connectionMap: {},
            connectionsStatus: "idle",
            treeStatus: "idle",
            treeError: "",
            drives: [],
            sites: [],
            libraries: [],
            activeSiteId: "",
            node: null,
            crumbs: [],
            items: [],
            nextPageToken: "",
            hasMore: false,
            canWrite: false,
            query: "",
            sort: "name",
            direction: "asc",
            selected: {},
            previewStatus: "idle",
            previewItem: null,
            previewUrl: "",
            previewKind: "",
            previewError: "",
            destination: {
                status: "idle",
                bucket: "",
                buckets: [],
                path: "",
                items: [],
                crumbs: [],
                quota: null,
                error: ""
            },
            format: "",
            conflict: "skip",
            jobs: [],
            jobsStatus: "idle",
            sharepointSiteId: "",
            sharepointListId: "",
            sharepointLists: [],
            sharepointStatus: "idle",
            sharepointError: "",
            sharepointColumns: [],
            sharepointColumnsStatus: "idle",
            sharepointColumnsError: "",
            openDriveUrl: "",
            request: 0,
            treeRequest: 0,
            destRequest: 0,
            deepLinkApplied: false
        };
        return state.files;
    };

    namespace.filesState = function (root) {
        var state = namespace.getState(root);
        return state ? namespace.filesInit(state) : null;
    };

    /* ---- endpoints (verified against botdrive/src/external/routes*) ---- */

    namespace.filesUrls = {
        connections: "/api/external-drives/connections",
        gdriveDrives: "/api/external-drives/gdrive/drives",
        gdriveBrowse: "/api/external-drives/gdrive/browse",
        onedriveBrowse: "/api/external-drives/onedrive/browse",
        onedriveShared: "/api/external-drives/onedrive/shared",
        sharepointSites: "/api/external-drives/sharepoint/sites",
        sharepointLibraries: "/api/external-drives/sharepoint/libraries",
        sharepointLists: "/api/external-drives/sharepoint/lists",
        sharepointColumns: "/api/external-drives/sharepoint/columns",
        sharepointBrowse: "/api/external-drives/sharepoint/browse",
        sharepointImport: "/api/external-drives/sharepoint/import",
        download: "/api/external-drives/download/",
        gdriveImport: "/api/external-drives/gdrive/import",
        onedriveImport: "/api/external-drives/onedrive/import",
        transfer: "/api/external-drives/transfers/",
        transfers: "/api/external-drives/transfers",
        bucket: "/api/files/bucket",
        buckets: "/api/files/buckets",
        fileList: "/api/files/list",
        quota: "/api/files/quota"
    };

    namespace.filesQuery = function (base, params) {
        var query = Object.keys(params || {}).filter(function (key) {
            var value = params[key];
            return value !== undefined && value !== null && String(value) !== "";
        }).map(function (key) {
            return encodeURIComponent(key) + "=" + encodeURIComponent(String(params[key]));
        }).join("&");
        return query ? base + "?" + query : base;
    };

    namespace.filesDownloadUrl = function (provider, id) {
        if (!id || provider === "sharepoint") {
            return "";
        }
        return namespace.filesUrls.download + encodeURIComponent(provider) +
            "/" + encodeURIComponent(id);
    };

    /* ---- transport: keeps the typed body the server sends ---- */

    namespace.filesFetch = async function (url, options) {
        var config = options && typeof options === "object" ? options : {};
        var method = String(config.method || "GET").toUpperCase();
        var headers = namespace.authHeaders(config.headers);
        if (config.body !== undefined) {
            headers["Content-Type"] = "application/json";
        }
        if (method !== "GET") {
            var csrf = namespace.csrfToken();
            if (!csrf) {
                var missing = new Error("csrf");
                missing.code = "csrf_missing";
                throw missing;
            }
            headers["X-CSRF-Token"] = csrf;
        }
        var response = await fetch(url, {
            method: method,
            credentials: "same-origin",
            headers: headers,
            body: config.body === undefined ? undefined : JSON.stringify(config.body)
        });
        var raw = await response.text();
        var body = {};
        if (raw) {
            try {
                body = JSON.parse(raw);
            } catch (parseError) {
                body = { error: raw.slice(0, 200) };
            }
        }
        if (!response.ok) {
            var detail = namespace.text(body.error, "") ||
                namespace.text(body.message, "") ||
                ("HTTP " + response.status);
            var failure = new Error(detail);
            failure.status = response.status;
            failure.code = namespace.text(body.code, "");
            failure.body = body;
            throw failure;
        }
        return body && typeof body === "object" ? body : {};
    };

    namespace.filesRaw = async function (url) {
        var response = await fetch(url, {
            method: "GET",
            credentials: "same-origin",
            headers: namespace.authHeaders()
        });
        if (!response.ok) {
            var failure = new Error("HTTP " + response.status);
            failure.status = response.status;
            throw failure;
        }
        return response;
    };

    /* ---- normalisation ---- */

    namespace.filesEntry = function (provider, raw) {
        var item = raw && typeof raw === "object" ? raw : {};
        var mime = namespace.text(item.mime_type || item.mimeType, "");
        var id = namespace.text(item.id || item.remote_id, "");
        var name = namespace.text(item.name, id);
        var size = Number(item.size_bytes);
        var formats = Array.isArray(item.export_formats) ? item.export_formats.filter(function (format) {
            return format && typeof format === "object" && format.format;
        }).map(function (format) {
            return {
                format: String(format.format),
                mimeType: namespace.text(format.mime_type, ""),
                extension: namespace.text(format.extension, "")
            };
        }) : [];
        return {
            provider: provider,
            id: id,
            name: name,
            isFolder: item.is_folder === true || item.is_dir === true,
            mime: mime,
            size: Number.isFinite(size) && size > 0 ? size : 0,
            modified: namespace.text(item.modified_at || item.modified, ""),
            webUrl: namespace.safeUrl(item.web_view_link || item.web_url || ""),
            googleNative: item.google_native === true,
            isOffice: item.is_office === true,
            exportFormats: formats,
            download: namespace.filesDownloadUrl(provider, id)
        };
    };

    namespace.filesEntries = function (provider, payload) {
        var items = payload && Array.isArray(payload.items) ? payload.items : [];
        return items.map(function (item) {
            return namespace.filesEntry(provider, item);
        }).filter(function (entry) {
            return entry.id && entry.name;
        }).sort(function (left, right) {
            if (left.isFolder !== right.isFolder) {
                return left.isFolder ? -1 : 1;
            }
            return left.name.localeCompare(right.name);
        });
    };

    namespace.filesNormalizeConnections = function (payload) {
        var providers = payload && Array.isArray(payload.providers) ? payload.providers : [];
        return providers.map(function (raw) {
            var record = raw && typeof raw === "object" ? raw : {};
            return {
                slug: namespace.text(record.provider, ""),
                displayName: namespace.text(record.display_name, ""),
                configured: record.configured === true,
                connected: record.connected === true && record.status !== "disconnected",
                status: namespace.text(record.status, "not_connected"),
                account: namespace.text(record.account, ""),
                lastError: namespace.text(record.last_error, ""),
                lastSync: namespace.text(record.last_sync, ""),
                fileCount: Number(record.file_count) || 0,
                canRead: record.can_read === true,
                canWrite: record.can_write === true
            };
        }).filter(function (record) {
            return record.slug;
        });
    };

    /* ---- presentation helpers ---- */

    namespace.filesFormatBytes = function (bytes) {
        var value = Number(bytes);
        if (!Number.isFinite(value) || value <= 0) {
            return "0 B";
        }
        var units = ["B", "KB", "MB", "GB", "TB"];
        var index = 0;
        var scaled = value;
        while (scaled >= 1024 && index < units.length - 1) {
            scaled = scaled / 1024;
            index += 1;
        }
        var text = scaled >= 10
            ? String(Math.round(scaled))
            : String(Math.round(scaled * 10) / 10);
        return text + " " + units[index];
    };

    namespace.filesFormatDate = function (value) {
        if (!value) {
            return "";
        }
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) {
            return "";
        }
        try {
            return date.toLocaleString(undefined, {
                year: "numeric", month: "short", day: "2-digit",
                hour: "2-digit", minute: "2-digit"
            });
        } catch (error) {
            return date.toISOString().slice(0, 16).replace("T", " ");
        }
    };

    namespace.filesTypeLabel = function (entry) {
        if (!entry) {
            return "";
        }
        if (entry.isFolder) {
            return typeof window.gbT === "function" ? window.gbT("integrations-files-folder", "Folder") : "Folder";
        }
        if (entry.googleNative) {
            return typeof window.gbT === "function"
                ? window.gbT("integrations-files-google-native", "Google document")
                : "Google document";
        }
        var mime = entry.mime || "";
        if (mime.indexOf("pdf") !== -1) {
            return "PDF";
        }
        if (mime.indexOf("image/") === 0) {
            return mime.substring(6).toUpperCase();
        }
        if (mime.indexOf("text/") === 0) {
            return typeof window.gbT === "function" ? window.gbT("integrations-files-text", "Text") : "Text";
        }
        var slash = mime.lastIndexOf("/");
        return slash === -1 ? (mime || "—") : mime.substring(slash + 1).toUpperCase();
    };

    namespace.filesSelection = function (state) {
        var files = state.files;
        var entries = Object.keys(files.selected).map(function (id) {
            return files.selected[id];
        }).filter(function (entry) {
            return entry && typeof entry === "object";
        });
        var total = entries.reduce(function (sum, entry) {
            return sum + (Number(entry.size) || 0);
        }, 0);
        return { entries: entries, count: entries.length, totalSize: total };
    };

    /* ---- audit (#3141 item 8): counts and ids only, never names or content.
       No audit endpoint exists yet — the server logs the same request; this
       structured line keeps the browser side traceable until one does. ---- */

    namespace.filesAudit = function (action, fields) {
        var payload = { action: "integrations.files." + action };
        Object.keys(fields || {}).forEach(function (key) {
            var value = fields[key];
            if (value === undefined || value === null || value === "") {
                return;
            }
            payload[key] = value;
        });
        try {
            console.info("[integrations][audit]", JSON.stringify(payload));
        } catch (ignore) { /* console unavailable */ }
    };

    namespace.filesT = function (key, fallback, params) {
        var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
        /* Some pages load the translation dictionary after the view paints, and
           an early tOr call can return the fallback with its `{count}` token
           still in place. Substitute once more so a counter never renders as a
           literal placeholder. */
        if (params && typeof params === "object" && typeof text === "string") {
            Object.keys(params).forEach(function (name) {
                text = text.replace(
                    new RegExp("\\{\\s*\\$?" + name + "\\s*\\}", "g"),
                    String(params[name])
                );
            });
        }
        return text;
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
