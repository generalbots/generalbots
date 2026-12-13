"use strict";

/* Files tab — SharePoint list import (#3361).
   The Files tab browses document libraries, while the transfer route imports a
   SharePoint *list* as a CSV (`routes_sharepoint_transfers.rs`). The operator
   picks the site and the list here; the body then carries the ids the route
   validates, the job is polled like every other transfer and the destination is
   reopened in Drive once the CSV lands. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function slug(value) {
        return String(value || "").trim().toLowerCase()
            .replace(/[^a-z0-9._-]+/g, "-")
            .replace(/^-+|-+$/g, "")
            .slice(0, 60);
    }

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

    /* The selected site and list, resolved against what the tree loaded. */
    namespace.filesSharepointTarget = function (root) {
        var files = namespace.filesState(root);
        if (!files || files.provider !== "sharepoint") {
            return null;
        }
        var list = files.sharepointLists.filter(function (entry) {
            return entry.id === files.sharepointListId;
        })[0] || null;
        return {
            siteId: files.sharepointSiteId,
            listId: files.sharepointListId,
            listName: list ? list.name : "",
            status: files.sharepointStatus,
            error: files.sharepointError
        };
    };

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
            }
        } catch (error) {
            files.sharepointLists = [];
            files.sharepointListId = "";
            files.sharepointStatus = "error";
            files.sharepointError = namespace.filesErrorMessage(error);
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

    /* Why the SharePoint import is not ready yet, or the ids to send. */
    namespace.filesSharepointCapability = function (root) {
        var files = namespace.filesState(root);
        if (!files || files.provider !== "sharepoint") {
            return null;
        }
        var target = namespace.filesSharepointTarget(root);
        if (files.sharepointStatus === "loading") {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-loading", "Loading the SharePoint lists…")
            };
        }
        if (files.sharepointStatus === "error") {
            return {
                enabled: false,
                reason: files.sharepointError ||
                    t("integrations-files-error-provider", "The provider could not complete the request.")
            };
        }
        if (!target.siteId) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-site-required", "Choose a SharePoint site first.")
            };
        }
        if (!target.listId) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-list-required", "Choose a SharePoint list to import.")
            };
        }
        if (!namespace.filesDestinationTarget(root)) {
            return {
                enabled: false,
                reason: t("integrations-files-no-destination", "Choose a destination folder first.")
            };
        }
        return { enabled: true, reason: "", target: target };
    };

    /* The exact body `routes_sharepoint_transfers.rs` validates. */
    namespace.filesSharepointJob = function (root) {
        var target = namespace.filesSharepointTarget(root);
        var destination = namespace.filesDestinationTarget(root);
        if (!target || !target.siteId || !target.listId || !destination) {
            return null;
        }
        var name = slug(target.listName) || "sharepoint-list";
        if (!/\.csv$/i.test(name)) {
            name += ".csv";
        }
        var prefix = namespace.text(destination.prefix, "").replace(/\/+$/, "");
        return {
            name: target.listName || name,
            body: {
                site_id: target.siteId,
                list_id: target.listId,
                destination_bucket: destination.bucket,
                destination_key: prefix ? prefix + "/" + name : name,
                conflict: "skip"
            }
        };
    };

    /* Typed failure plus the per-field codes a mapping refusal carries. */
    namespace.filesSharepointFailure = function (error) {
        var message = namespace.filesErrorMessage(error);
        var details = error && error.body && Array.isArray(error.body.errors)
            ? error.body.errors
            : [];
        var fields = details.map(function (entry) {
            return namespace.text(entry && entry.field, "");
        }).filter(function (field) {
            return !!field;
        });
        if (!fields.length) {
            return message;
        }
        return message + " · " + fields.slice(0, 5).join(", ");
    };

    namespace.filesRenderSharepoint = function (root) {
        var files = namespace.filesState(root);
        var fieldset = root.querySelector("[data-files-sharepoint-fields]");
        if (!files || !fieldset) {
            return;
        }
        var isSharepoint = files.provider === "sharepoint";
        fieldset.hidden = !isSharepoint;
        if (!isSharepoint) {
            return;
        }
        var sites = Array.isArray(files.sites) ? files.sites : [];
        if (!files.sharepointSiteId && sites.length) {
            files.sharepointSiteId = (files.node && files.node.siteId) ||
                files.activeSiteId || sites[0].id;
        }
        var siteSelect = root.querySelector("[data-files-site-select]");
        var listSelect = root.querySelector("[data-files-list-select]");
        var note = root.querySelector("[data-files-sharepoint-note]");
        fill(siteSelect, sites, files.sharepointSiteId,
            t("integrations-files-sites", "Sites"));
        if (siteSelect) {
            siteSelect.disabled = !sites.length;
        }
        fill(listSelect, files.sharepointLists, files.sharepointListId,
            t("integrations-files-sharepoint-empty", "This site has no list the grant can read."));
        if (listSelect) {
            listSelect.disabled = files.sharepointStatus === "loading" || !files.sharepointLists.length;
        }
        if (note) {
            var message = files.sharepointError;
            if (!message && files.sharepointStatus === "loading") {
                message = t("integrations-files-sharepoint-loading", "Loading the SharePoint lists…");
            }
            if (!message && files.sharepointStatus === "empty") {
                message = t("integrations-files-sharepoint-empty", "This site has no list the grant can read.");
            }
            if (!message) {
                message = t(
                    "integrations-files-sharepoint-note",
                    "A SharePoint list becomes a CSV in the destination folder; library documents stay in SharePoint."
                );
            }
            note.className = "integrations-files-sharepoint-note" +
                (files.sharepointError ? " is-error" : "");
            note.textContent = message;
        }
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
