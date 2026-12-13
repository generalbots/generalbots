"use strict";

/* Files tab — browse, breadcrumb, list, sort and selection (#3141).
   The provider tree resolves a node; this module turns it into one folder page
   and the row grid the operator selects from. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    namespace.filesErrorMessage = function (error) {
        var code = namespace.text(error && error.code, "");
        var map = {
            not_connected: ["integrations-files-error-not-connected", "This workspace has not connected the account."],
            reconnect_required: ["integrations-files-error-reconnect", "The grant expired or was revoked — reconnect the account."],
            not_configured: ["integrations-files-error-not-configured", "This deployment has no OAuth client for this provider."],
            missing_write_scope: ["integrations-files-error-read-only", "The grant is read-only — reconnect and allow import."],
            rate_limited: ["integrations-files-error-rate-limited", "The provider is rate-limiting requests — try again later."],
            provider_denied: ["integrations-files-error-denied", "The grant does not cover this item."],
            not_found: ["integrations-files-error-not-found", "The item does not exist or is not visible."],
            invalid_request: ["integrations-files-error-invalid", "The provider refused this request. Check the selection and destination."],
            invalid_mapping: ["integrations-files-error-mapping", "The column mapping does not match this list."],
            path_refused: ["integrations-files-error-path", "That destination path is not allowed."],
            too_large: ["integrations-files-error-too-large", "The selection is larger than the transfer limit."],
            version_conflict: ["integrations-files-error-conflict", "The remote item changed since it was read."],
            provider_error: ["integrations-files-error-provider", "The provider could not complete the request."],
            drive_unavailable: ["integrations-files-error-drive", "The General Bots Drive repository is unavailable."],
            csrf_missing: ["integrations-files-error-csrf", "Security token missing. Reload this page and try again."]
        };
        var entry = map[code];
        if (entry) {
            return t(entry[0], entry[1]);
        }
        return namespace.text(error && error.message, t("integrations-files-error-generic", "The request failed."));
    };

    namespace.filesBrowseUrl = function (state, node) {
        var files = state.files;
        var search = files.query;
        if (!node) {
            return "";
        }
        if (node.provider === "gdrive") {
            return namespace.filesQuery(namespace.filesUrls.gdriveBrowse, {
                folder_id: search ? "" : (node.folderId || "root"),
                drive_id: node.driveId || "",
                q: search,
                drive_wide: search ? true : "",
                page_token: files.nextPageToken
            });
        }
        if (node.provider === "onedrive") {
            if (node.collection === "shared") {
                return namespace.filesQuery(namespace.filesUrls.onedriveShared, {
                    page_token: files.nextPageToken
                });
            }
            return namespace.filesQuery(namespace.filesUrls.onedriveBrowse, {
                folder_id: search ? "" : (node.folderId || "root"),
                q: search,
                page_token: files.nextPageToken
            });
        }
        if (node.provider === "sharepoint") {
            return namespace.filesQuery(namespace.filesUrls.sharepointBrowse, {
                drive_id: node.driveId || "",
                folder_id: node.folderId || "",
                page_token: files.nextPageToken
            });
        }
        return "";
    };

    namespace.filesBrowse = async function (root, node, options) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files || !node) {
            return;
        }
        var config = options && typeof options === "object" ? options : {};
        files.request += 1;
        var requestId = files.request;
        files.node = node;
        files.nextPageToken = config.append ? files.nextPageToken : "";
        if (!config.append) {
            files.crumbs = Array.isArray(config.crumbs) && config.crumbs.length
                ? config.crumbs.slice()
                : [node];
            files.selected = {};
            files.previewItem = null;
            files.previewStatus = "idle";
        }
        files.status = "loading";
        files.error = "";
        files.errorCode = "";
        namespace.filesRenderBreadcrumb(root);
        namespace.filesRenderFiles(root);
        namespace.filesAudit("browse", {
            provider: node.provider,
            folder: namespace.text(node.folderId || node.driveId, ""),
            search: files.query ? 1 : 0
        });
        var url = namespace.filesBrowseUrl(state, node);
        try {
            var payload = await namespace.filesFetch(url);
            if (requestId !== files.request) {
                return;
            }
            var entries = namespace.filesEntries(node.provider, payload);
            files.items = config.append ? files.items.concat(entries) : entries;
            files.nextPageToken = namespace.text(payload.next_page_token, "");
            files.hasMore = payload.has_more === true || !!files.nextPageToken;
            files.canWrite = payload.can_write === true;
            var moreSearchResults = node.provider === "gdrive" && files.query && files.hasMore;
            files.status = files.items.length || moreSearchResults ? "ready" : "empty";
            namespace.filesRenderFiles(root);
        } catch (error) {
            if (requestId !== files.request) {
                return;
            }
            files.status = "error";
            files.error = namespace.filesErrorMessage(error);
            files.errorCode = namespace.text(error && error.code, "");
            namespace.filesRenderFiles(root);
            if (files.errorCode === "reconnect_required" || files.errorCode === "not_connected") {
                namespace.filesRenderConnectionState(root);
            }
            namespace.filesAudit("browse_error", {
                provider: node.provider,
                code: files.errorCode,
                status: Number(error && error.status) || 0
            });
        }
    };

    namespace.filesRenderBreadcrumb = function (root) {
        var files = namespace.filesState(root);
        var region = root.querySelector("[data-files-breadcrumb]");
        if (!files || !region) {
            return;
        }
        region.innerHTML = "";
        files.crumbs.forEach(function (crumb, index) {
            if (index > 0) {
                var separator = document.createElement("span");
                separator.className = "integrations-files-crumb-separator";
                separator.setAttribute("aria-hidden", "true");
                separator.textContent = "/";
                region.appendChild(separator);
            }
            var button = document.createElement("button");
            button.type = "button";
            button.className = "integrations-files-crumb";
            button.textContent = namespace.text(crumb.label, namespace.filesProviderLabel(crumb.provider));
            button.setAttribute("data-files-crumb", String(index));
            if (index === files.crumbs.length - 1) {
                button.setAttribute("aria-current", "page");
            }
            region.appendChild(button);
        });
        region.hidden = !files.crumbs.length;
    };

    namespace.filesCrumbClick = function (root, index) {
        var files = namespace.filesState(root);
        var position = Number(index);
        if (!files || !Number.isInteger(position) || position < 0 || position >= files.crumbs.length) {
            return;
        }
        var node = files.crumbs[position];
        namespace.filesBrowse(root, node, { crumbs: files.crumbs.slice(0, position + 1) });
    };

    namespace.filesVisibleItems = function (state) {
        var files = state.files;
        var sorted = files.items.slice();
        var direction = files.direction === "desc" ? -1 : 1;
        var sort = files.sort;
        sorted.sort(function (left, right) {
            if (sort === "size") {
                return (left.size - right.size) * direction;
            }
            if (sort === "modified") {
                var leftTime = Date.parse(left.modified || "") || 0;
                var rightTime = Date.parse(right.modified || "") || 0;
                return (leftTime - rightTime) * direction;
            }
            if (sort === "type") {
                var typeCompare = namespace.filesTypeLabel(left).localeCompare(namespace.filesTypeLabel(right));
                if (typeCompare !== 0) {
                    return typeCompare * direction;
                }
            }
            return left.name.localeCompare(right.name) * direction;
        });
        sorted.sort(function (left, right) {
            return left.isFolder === right.isFolder ? 0 : (left.isFolder ? -1 : 1);
        });
        return sorted;
    };

    namespace.filesSetSort = function (root, sort, direction) {
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        var next = sort || files.sort;
        if (next === files.sort && !direction) {
            files.direction = files.direction === "asc" ? "desc" : "asc";
        } else if (sort) {
            files.sort = sort;
            files.direction = direction === "desc" ? "desc" : "asc";
        }
        namespace.filesRenderFiles(root);
    };

    function cell(row, className, text, role) {
        var element = document.createElement("td");
        element.className = className;
        element.setAttribute("role", role || "gridcell");
        element.textContent = text;
        row.appendChild(element);
        return element;
    }

    function buildRow(files, entry, index) {
        var row = document.createElement("tr");
        row.className = "integrations-files-row" + (entry.isFolder ? " is-folder" : "");
        row.setAttribute("role", "row");
        row.setAttribute("data-files-row", String(index));
        row.setAttribute("data-files-id", entry.id);
        row.setAttribute("aria-selected", files.selected[entry.id] ? "true" : "false");
        row.tabIndex = index === 0 ? 0 : -1;

        var checkCell = document.createElement("td");
        checkCell.className = "integrations-files-check";
        checkCell.setAttribute("role", "gridcell");
        var checkbox = document.createElement("input");
        checkbox.type = "checkbox";
        checkbox.setAttribute("data-files-check", entry.id);
        checkbox.checked = !!files.selected[entry.id];
        checkbox.setAttribute("aria-label", entry.name);
        checkCell.appendChild(checkbox);
        row.appendChild(checkCell);

        var nameCell = cell(row, "integrations-files-name", "");
        var open = document.createElement("button");
        open.type = "button";
        open.className = "integrations-files-open";
        open.setAttribute("data-files-open", entry.id);
        open.textContent = entry.name;
        nameCell.appendChild(open);

        cell(row, "integrations-files-type", namespace.filesTypeLabel(entry));
        cell(row, "integrations-files-size", entry.isFolder ? "—" : namespace.filesFormatBytes(entry.size));
        cell(row, "integrations-files-modified", namespace.filesFormatDate(entry.modified) || "—");
        return row;
    }

    namespace.filesRenderFiles = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        var statusRegion = root.querySelector("[data-files-status]");
        var wrap = root.querySelector("[data-files-listwrap]");
        var body = root.querySelector("[data-files-rows]");
        if (!state || !files || !statusRegion || !wrap || !body) {
            return;
        }
        body.innerHTML = "";
        var driveSearch = files.query && files.node && files.node.provider === "gdrive";
        var message = "";
        var isError = false;
        if (files.status === "loading") {
            message = t("integrations-files-loading", "Loading files…");
        } else if (files.status === "error") {
            message = files.error || t("integrations-files-error-generic", "The request failed.");
            isError = true;
        } else if (files.status === "empty") {
            if (driveSearch) {
                message = t("label-no-results", "No results found");
            } else {
                message = files.query
                    ? t("integrations-files-no-search-results", "No file matches this search in the current folder.")
                    : t("integrations-files-empty-folder", "This folder has no files.");
            }
        }
        statusRegion.className = "integrations-result-status" + (isError ? " integrations-files-status-error" : "");
        statusRegion.textContent = message;
        statusRegion.hidden = !message;
        wrap.hidden = files.status !== "ready";

        var items = namespace.filesVisibleItems(state);
        items.forEach(function (entry, index) {
            body.appendChild(buildRow(files, entry, index));
        });
        var selectAll = root.querySelector("[data-files-select-all]");
        if (selectAll) {
            var selectedCount = items.filter(function (entry) {
                return !!files.selected[entry.id];
            }).length;
            selectAll.checked = items.length > 0 && selectedCount === items.length;
            selectAll.indeterminate = selectedCount > 0 && selectedCount < items.length;
            selectAll.disabled = !items.length;
            var selectAllKey = driveSearch ? "action-select-all" : "integrations-files-select-all";
            selectAll.setAttribute("data-i18n-aria-label", selectAllKey);
            selectAll.setAttribute("aria-label", t(selectAllKey, driveSearch ? "Select all" : "Select all files in this folder"));
        }
        var more = root.querySelector("[data-files-more]");
        if (more) {
            more.hidden = !files.hasMore || files.status !== "ready";
        }
        namespace.filesRenderPreview(root);
        if (typeof namespace.filesRenderTransfer === "function") {
            namespace.filesRenderTransfer(root);
        }
    };

    namespace.filesEntryById = function (state, id) {
        var files = state.files;
        var items = files.items;
        for (var i = 0; i < items.length; i += 1) {
            if (items[i].id === id) {
                return items[i];
            }
        }
        return files.selected[id] || null;
    };

    namespace.filesToggleSelect = function (root, entry, value) {
        var files = namespace.filesState(root);
        if (!files || !entry) {
            return;
        }
        if (value === undefined) {
            value = !files.selected[entry.id];
        }
        if (value) {
            files.selected[entry.id] = entry;
        } else {
            delete files.selected[entry.id];
        }
        namespace.filesRenderFiles(root);
    };

    namespace.filesSelectAll = function (root, checked) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        var items = namespace.filesVisibleItems(state);
        files.selected = {};
        if (checked) {
            items.forEach(function (entry) {
                files.selected[entry.id] = entry;
            });
        }
        namespace.filesRenderFiles(root);
    };

    namespace.filesOpenEntry = function (root, entry) {
        var files = namespace.filesState(root);
        if (!files || !entry) {
            return;
        }
        if (entry.isFolder) {
            var node = {
                provider: files.node ? files.node.provider : entry.provider,
                folderId: entry.id,
                driveId: files.node ? files.node.driveId : "",
                siteId: files.node ? files.node.siteId : "",
                label: entry.name
            };
            var crumbs = files.crumbs;
            if (node.provider === "gdrive" && files.query) {
                files.query = "";
                window.clearTimeout(files.searchTimer);
                var search = root.querySelector("[data-files-search]");
                if (search) {
                    search.value = "";
                }
                // A drive-wide match need not be below the previously open folder.
                crumbs = [];
            }
            namespace.filesBrowse(root, node, { crumbs: crumbs.concat([node]) });
            return;
        }
        if (typeof namespace.filesPreview === "function") {
            namespace.filesPreview(root, entry);
        }
    };

    namespace.filesLoadMore = function (root) {
        var files = namespace.filesState(root);
        if (!files || !files.hasMore || !files.node) {
            return;
        }
        namespace.filesBrowse(root, files.node, { append: true, crumbs: files.crumbs });
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
