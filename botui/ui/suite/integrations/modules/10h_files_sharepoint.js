"use strict";

/* Files tab — SharePoint list import (#3445).
   The Files tab browses document libraries, while the transfer route imports a
   SharePoint *list* as a CSV (`routes_sharepoint_transfers.rs`). The operator
   picks the site and the list here; the body then carries the ids the route
   validates, the job is polled like every other transfer and the destination is
   reopened in Drive once the CSV lands.

   The id and destination-key checks below mirror `sharepoint::graph::safe_id`
   and `transfer_rules::safe_destination_key` so an invalid selection is
   explained before the request leaves the browser. The shared fixture
   `suite/tests/webtest-integrations-sharepoint-transfer/contract.json` is
   asserted by both this UI and the botdrive test, so the two cannot drift. */

(function (namespace) {
    var MAX_ID_CHARS = 400;
    var MAX_SEGMENT_CHARS = 200;
    var MAX_KEY_SEGMENTS = 40;
    var CONTROL = /[\u0000-\u001f\u007f-\u009f]/;
    var RESERVED = /[?#&"']/;
    var ID_CHARS = /^[A-Za-z0-9!\-_.=+:,%@~]+$/;

    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    /* `sharepoint::graph::safe_id` — a selector, never a path. */
    namespace.filesSharepointSafeId = function (value) {
        var id = String(value || "").trim();
        if (!id || Array.from(id).length > MAX_ID_CHARS) {
            return "";
        }
        if (id.indexOf("/") !== -1 || id.indexOf("\\") !== -1 || id.indexOf("..") !== -1) {
            return "";
        }
        if (CONTROL.test(id) || /\s/.test(id) || RESERVED.test(id)) {
            return "";
        }
        return ID_CHARS.test(id) ? id : "";
    };

    /* `transfer_rules::safe_destination_key` — one GB key or its typed reason. */
    namespace.filesSharepointSafeKey = function (prefix, relative) {
        var left = String(prefix || "");
        var right = String(relative || "");
        if (left.charAt(0) === "/" || right.charAt(0) === "/") {
            return { error: "absolute_path" };
        }
        if (left.indexOf("\\") !== -1 || right.indexOf("\\") !== -1) {
            return { error: "backslash_path" };
        }
        var parts = left.split("/").concat(right.split("/")).filter(function (part) {
            return part !== "";
        });
        var segments = [];
        for (var index = 0; index < parts.length; index += 1) {
            var segment = parts[index].trim();
            if (!segment) {
                return { error: "empty_path" };
            }
            if (CONTROL.test(segment)) {
                return { error: "control_character" };
            }
            if (segment === "." || segment === "..") {
                return { error: "parent_segment" };
            }
            if (Array.from(segment).length > MAX_SEGMENT_CHARS) {
                return { error: "segment_too_long" };
            }
            segments.push(segment);
        }
        if (!segments.length) {
            return { error: "empty_path" };
        }
        if (segments.length > MAX_KEY_SEGMENTS) {
            return { error: "too_deep" };
        }
        return { key: segments.join("/") };
    };

    /* A list name becomes one CSV file name; separators and controls never
       reach the key, and a nameless list still gets a deterministic name. */
    function fileName(value) {
        var name = String(value || "").trim()
            .replace(/[\u0000-\u001f\u007f-\u009f]+/g, " ")
            .replace(/[/\\]+/g, "-")
            .replace(/\s+/g, "-")
            .replace(/^[.\-\s]+|[.\-\s]+$/g, "");
        if (!name) {
            return "sharepoint-list.csv";
        }
        if (!/\.csv$/i.test(name)) {
            name += ".csv";
        }
        var chars = Array.from(name);
        if (chars.length > MAX_SEGMENT_CHARS) {
            var suffix = ".csv";
            name = chars.slice(0, MAX_SEGMENT_CHARS - suffix.length).join("")
                .replace(/[.\-\s]+$/, "") + suffix;
        }
        return name;
    }

    namespace.filesSharepointFileName = fileName;

    function fill(select, items, selected, placeholder) {
        if (!select) {
            return;
        }
        select.innerHTML = "";
        items.forEach(function (item) {
            var option = document.createElement("option");
            option.value = item.id;
            option.textContent = item.name;
            select.appendChild(option);
        });
        if (!items.length && placeholder) {
            var empty = document.createElement("option");
            empty.value = "";
            empty.textContent = placeholder;
            select.appendChild(empty);
        }
        select.value = selected || (items.length ? items[0].id : "");
    }

    namespace.filesSelectFill = fill;

    /* The re-import conflict policy the route parses. */
    namespace.filesConflict = function (files) {
        var value = files && files.conflict;
        return value === "overwrite" || value === "keep_both" ? value : "skip";
    };

    /* The selected site and list, resolved against what the tree loaded. */
    namespace.filesSharepointTarget = function (root) {
        var files = namespace.filesState(root);
        if (!files || files.provider !== "sharepoint") {
            return null;
        }
        var sites = Array.isArray(files.sites) ? files.sites : [];
        var site = sites.filter(function (entry) {
            return entry.id === files.sharepointSiteId;
        })[0] || null;
        var list = files.sharepointLists.filter(function (entry) {
            return entry.id === files.sharepointListId;
        })[0] || null;
        return {
            siteId: files.sharepointSiteId,
            siteName: site ? site.name : "",
            listId: files.sharepointListId,
            listName: list ? list.name : "",
            status: files.sharepointStatus,
            error: files.sharepointError,
            columnsStatus: files.sharepointColumnsStatus,
            columnsError: files.sharepointColumnsError,
            columns: files.sharepointColumns
        };
    };

    function resetColumns(files) {
        files.sharepointColumns = [];
        files.sharepointColumnsStatus = "idle";
        files.sharepointColumnsError = "";
    }

    /* Sites come from `filesLoadTree`; lists need one request per site. */
    namespace.filesLoadLists = async function (root, siteId) {
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        var sites = Array.isArray(files.sites) ? files.sites : [];
        var site = namespace.text(siteId, "") ||
            files.sharepointSiteId ||
            (files.node && files.node.siteId) ||
            files.activeSiteId;
        if (!site) {
            site = sites.length ? sites[0].id : "";
        }
        files.sharepointSiteId = site;
        if (!site) {
            files.sharepointStatus = "empty";
            files.sharepointLists = [];
            files.sharepointListId = "";
            resetColumns(files);
            namespace.filesRenderTransfer(root);
            return;
        }
        files.sharepointStatus = "loading";
        files.sharepointError = "";
        namespace.filesRenderTransfer(root);
        try {
            var payload = await namespace.filesFetch(namespace.filesQuery(
                namespace.filesUrls.sharepointLists,
                { site_id: site, page_size: 200 }
            ));
            if (files.sharepointSiteId !== site) {
                return;
            }
            files.sharepointLists = (Array.isArray(payload.lists) ? payload.lists : [])
                .filter(function (list) {
                    return list && list.is_library !== true;
                })
                .map(function (list) {
                    return {
                        id: namespace.text(list.id, ""),
                        name: namespace.text(list.display_name || list.name, "")
                    };
                })
                .filter(function (list) {
                    return list.id && list.name;
                });
            files.sharepointStatus = files.sharepointLists.length ? "ready" : "empty";
            var known = files.sharepointLists.some(function (list) {
                return list.id === files.sharepointListId;
            });
            if (!known) {
                files.sharepointListId = files.sharepointLists.length ? files.sharepointLists[0].id : "";
                resetColumns(files);
            }
        } catch (error) {
            if (files.sharepointSiteId !== site) {
                return;
            }
            files.sharepointLists = [];
            files.sharepointListId = "";
            files.sharepointStatus = "error";
            files.sharepointError = namespace.filesErrorMessage(error);
            resetColumns(files);
            if (error && (error.code === "reconnect_required" || error.code === "not_connected")) {
                files.errorCode = error.code;
            }
        }
        namespace.filesRenderTransfer(root);
        if (files.sharepointStatus === "ready" && files.sharepointListId) {
            await namespace.filesLoadSharepointColumns(root);
        }
    };

    /* Provenance before the import: which columns the CSV will carry. */
    namespace.filesLoadSharepointColumns = async function (root) {
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        var site = files.sharepointSiteId;
        var list = files.sharepointListId;
        if (!site || !list) {
            resetColumns(files);
            namespace.filesRenderTransfer(root);
            return;
        }
        files.sharepointColumnsStatus = "loading";
        files.sharepointColumnsError = "";
        files.sharepointColumns = [];
        namespace.filesRenderTransfer(root);
        try {
            var payload = await namespace.filesFetch(namespace.filesQuery(
                namespace.filesUrls.sharepointColumns,
                { site_id: site, list_id: list }
            ));
            if (files.sharepointSiteId !== site || files.sharepointListId !== list) {
                return;
            }
            files.sharepointColumns = (Array.isArray(payload.columns) ? payload.columns : [])
                .filter(function (column) {
                    return column && column.hidden !== true;
                })
                .map(function (column) {
                    var internal = namespace.text(column.internal_name, "");
                    return {
                        internal: internal,
                        display: namespace.text(column.display_name, internal)
                    };
                })
                .filter(function (column) {
                    return !!column.internal;
                });
            files.sharepointColumnsStatus = files.sharepointColumns.length ? "ready" : "empty";
        } catch (error) {
            if (files.sharepointSiteId !== site || files.sharepointListId !== list) {
                return;
            }
            resetColumns(files);
            files.sharepointColumnsStatus = "error";
            files.sharepointColumnsError = namespace.filesErrorMessage(error);
            if (error && (error.code === "reconnect_required" || error.code === "not_connected")) {
                files.errorCode = error.code;
            }
        }
        namespace.filesRenderTransfer(root);
    };

    /* Keep the import selector on the site the operator is browsing. */
    namespace.filesSelectSharepointSite = function (root, siteId) {
        var files = namespace.filesState(root);
        var site = namespace.text(siteId, "");
        if (!files || !site || files.provider !== "sharepoint" ||
            site === files.sharepointSiteId) {
            return;
        }
        namespace.filesLoadLists(root, site);
    };

    namespace.filesSelectSharepointList = function (root, listId) {
        var files = namespace.filesState(root);
        var list = namespace.text(listId, "");
        if (!files || files.provider !== "sharepoint" || list === files.sharepointListId) {
            return;
        }
        files.sharepointListId = list;
        resetColumns(files);
        namespace.filesRenderTransfer(root);
        namespace.filesLoadSharepointColumns(root);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
