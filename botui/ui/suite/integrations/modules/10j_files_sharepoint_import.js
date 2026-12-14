"use strict";

/* Files tab — SharePoint import request, failure and provenance (#3445).
   The selection is resolved here into the exact body
   `routes_sharepoint_transfers.rs` validates: site/list ids, destination key,
   re-import policy and the visible columns. `10h_files_sharepoint.js` owns the
   selectors and the rule copies; this module owns what the operator sees once a
   list is chosen (capability, typed failure, provenance and rendering). */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    /* The destination key the route will receive, or null plus a typed reason. */
    namespace.filesSharepointKey = function (root) {
        var target = namespace.filesSharepointTarget(root);
        var destination = namespace.filesDestinationTarget(root);
        if (!target || !target.siteId || !target.listId || !destination) {
            return null;
        }
        var result = namespace.filesSharepointSafeKey(
            namespace.text(destination.prefix, ""),
            namespace.filesSharepointFileName(target.listName)
        );
        if (result.error) {
            return { error: result.error };
        }
        return { key: result.key };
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
        if (!namespace.filesSharepointSafeId(target.siteId)) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-site-invalid",
                    "The selected site id is not valid — choose the site again.")
            };
        }
        if (!target.listId) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-list-required", "Choose a SharePoint list to import.")
            };
        }
        if (!namespace.filesSharepointSafeId(target.listId)) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-list-invalid",
                    "The selected list id is not valid — choose the list again.")
            };
        }
        if (!namespace.filesDestinationTarget(root)) {
            return {
                enabled: false,
                reason: t("integrations-files-no-destination", "Choose a destination folder first.")
            };
        }
        var key = namespace.filesSharepointKey(root);
        if (!key || key.error) {
            return {
                enabled: false,
                reason: t("integrations-files-sharepoint-path",
                    "This destination folder and list name do not form an allowed path.")
            };
        }
        return { enabled: true, reason: "", target: target, key: key.key };
    };

    /* The exact body `routes_sharepoint_transfers.rs` validates. */
    namespace.filesSharepointJob = function (root) {
        var files = namespace.filesState(root);
        var target = namespace.filesSharepointTarget(root);
        var destination = namespace.filesDestinationTarget(root);
        var key = namespace.filesSharepointKey(root);
        if (!files || !target || !target.siteId || !target.listId || !destination || !key || key.error) {
            return null;
        }
        if (!namespace.filesSharepointSafeId(target.siteId) ||
            !namespace.filesSharepointSafeId(target.listId)) {
            return null;
        }
        var name = target.listName || namespace.filesSharepointFileName(target.listName);
        var body = {
            site_id: target.siteId,
            list_id: target.listId,
            destination_bucket: destination.bucket,
            destination_key: key.key,
            conflict: namespace.filesConflict(files)
        };
        if (files.sharepointColumnsStatus === "ready" &&
            files.sharepointColumns.length > 0 &&
            files.sharepointColumns.length <= 200) {
            body.mapping = files.sharepointColumns.map(function (column) {
                return { source: column.internal, target: column.internal };
            });
        }
        return {
            name: name,
            body: body,
            provenance: {
                site: target.siteName,
                list: target.listName,
                columns: files.sharepointColumns.length,
                bucket: destination.bucket,
                key: key.key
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

    /* Provenance line: site · list · columns → destination. */
    namespace.filesSharepointProvenance = function (root) {
        var target = namespace.filesSharepointTarget(root);
        var destination = namespace.filesDestinationLabel(root);
        if (!target || !target.siteId || !target.listId || !destination) {
            return "";
        }
        var values = {
            site: target.siteName || "—",
            list: target.listName || target.listId,
            destination: destination
        };
        if (target.columnsStatus === "ready" && target.columns.length) {
            values.columns = String(target.columns.length);
            return t(
                "integrations-files-sharepoint-provenance",
                "{site} · {list} · {columns} columns → {destination}",
                values
            );
        }
        return t(
            "integrations-files-sharepoint-provenance-unmapped",
            "{site} · {list} → {destination}",
            values
        );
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
        var conflictSelect = root.querySelector("[data-files-conflict]");
        var note = root.querySelector("[data-files-sharepoint-note]");
        var provenance = root.querySelector("[data-files-sharepoint-provenance]");
        namespace.filesSelectFill(siteSelect, sites, files.sharepointSiteId,
            t("integrations-files-sites", "Sites"));
        if (siteSelect) {
            siteSelect.disabled = !sites.length;
        }
        namespace.filesSelectFill(listSelect, files.sharepointLists, files.sharepointListId,
            t("integrations-files-sharepoint-empty", "This site has no list the grant can read."));
        if (listSelect) {
            listSelect.disabled = files.sharepointStatus === "loading" || !files.sharepointLists.length;
        }
        if (conflictSelect) {
            conflictSelect.value = namespace.filesConflict(files);
        }
        if (provenance) {
            provenance.textContent = namespace.filesSharepointProvenance(root);
        }
        if (note) {
            var message = files.sharepointError;
            if (!message && files.sharepointStatus === "loading") {
                message = t("integrations-files-sharepoint-loading", "Loading the SharePoint lists…");
            }
            if (!message && files.sharepointStatus === "empty") {
                message = t("integrations-files-sharepoint-empty", "This site has no list the grant can read.");
            }
            if (!message && files.sharepointColumnsStatus === "error") {
                message = files.sharepointColumnsError;
            }
            if (!message) {
                message = t(
                    "integrations-files-sharepoint-note",
                    "A SharePoint list becomes a CSV in the destination folder; library documents stay in SharePoint."
                );
            }
            note.className = "integrations-files-sharepoint-note" +
                (files.sharepointError || files.sharepointColumnsStatus === "error" ? " is-error" : "");
            note.textContent = message;
        }
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
