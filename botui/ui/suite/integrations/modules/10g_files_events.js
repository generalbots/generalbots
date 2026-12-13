"use strict";

/* Files tab — activation, deep link and event wiring (#3141 items 5, 7, 9).
   One panel owns its listeners so the provider tree, the row grid and the
   transfer bar never need a global handler per element. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function panel(root) {
        return root.querySelector('[data-panel="files"]');
    }

    function announce(root, message) {
        namespace.announce(root, message);
    }

    /* ---- deep link: ?provider=gdrive&folder=<id>&drive=<id>&q= ---- */

    function deepLinkParams() {
        try {
            return new URLSearchParams(window.location.search || "");
        } catch (error) {
            return new URLSearchParams("");
        }
    }

    function applyDeepLink(root) {
        var files = namespace.filesState(root);
        if (!files || files.deepLinkApplied) {
            return false;
        }
        files.deepLinkApplied = true;
        var params = deepLinkParams();
        var provider = namespace.text(params.get("provider"), "");
        var folder = namespace.text(params.get("folder"), "");
        var drive = namespace.text(params.get("drive"), "");
        var query = namespace.text(params.get("q"), "");
        var applied = false;
        if (provider && namespace.filesProviders.some(function (entry) { return entry.slug === provider; })) {
            var record = files.connectionMap[provider];
            if (record && record.connected) {
                files.provider = provider;
                var select = root.querySelector("[data-files-provider]");
                if (select) {
                    select.value = provider;
                }
                applied = true;
            }
        }
        if (query) {
            files.query = query;
            var search = root.querySelector("[data-files-search]");
            if (search) {
                search.value = query;
            }
        }
        if (folder && applied) {
            files.deepLinkNode = {
                provider: provider,
                folderId: folder,
                driveId: drive,
                label: folder
            };
        }
        if (applied || query) {
            namespace.filesAudit("deeplink", { provider: provider, folder: folder ? 1 : 0, search: query ? 1 : 0 });
        }
        return applied;
    }

    namespace.filesActivate = async function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        install(root);
        if (files.status !== "idle") {
            return;
        }
        files.status = "loading";
        namespace.filesRenderConnectionState(root);
        await namespace.fetchContext(root);
        await namespace.filesLoadConnections(root);
        applyDeepLink(root);
        namespace.filesRenderConnectionState(root);
        files.status = "idle";
        if (!files.provider) {
            namespace.filesRenderTreeMessage(
                root,
                t("integrations-files-no-provider", "No external drive is connected for this workspace."),
                false
            );
            namespace.filesRenderFiles(root);
            return;
        }
        await namespace.filesLoadTree(root);
        if (files.provider === "sharepoint") {
            await namespace.filesLoadLists(root);
        }
        await namespace.filesLoadDestination(root);
        if (files.deepLinkNode) {
            var node = files.deepLinkNode;
            files.deepLinkNode = null;
            namespace.filesBrowse(root, node, { crumbs: null });
            return;
        }
        if (files.provider === "sharepoint") {
            namespace.filesRenderBreadcrumb(root);
            namespace.filesRenderFiles(root);
            return;
        }
        namespace.filesBrowse(root, {
            provider: files.provider,
            folderId: "root",
            label: namespace.filesProviderLabel(files.provider)
        }, { crumbs: null });
    };

    /* ---- row focus ---- */

    function rows(root) {
        return Array.prototype.slice.call(root.querySelectorAll("[data-files-row]"));
    }

    function focusRow(root, index) {
        var list = rows(root);
        if (!list.length) {
            return;
        }
        var position = Math.max(0, Math.min(list.length - 1, index));
        list.forEach(function (row, rowIndex) {
            row.tabIndex = rowIndex === position ? 0 : -1;
        });
        list[position].focus();
    }

    function rowIndex(root, row) {
        return rows(root).indexOf(row);
    }

    namespace.filesKeydown = function (root, event) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        var row = event.target.closest("[data-files-row]");
        if (!row) {
            return;
        }
        var index = rowIndex(root, row);
        var id = row.getAttribute("data-files-id");
        var entry = id ? namespace.filesEntryById(state, id) : null;
        if (event.key === "ArrowDown") {
            event.preventDefault();
            focusRow(root, index + 1);
        } else if (event.key === "ArrowUp") {
            event.preventDefault();
            focusRow(root, index - 1);
        } else if (event.key === "Home") {
            event.preventDefault();
            focusRow(root, 0);
        } else if (event.key === "End") {
            event.preventDefault();
            focusRow(root, rows(root).length - 1);
        } else if (event.key === " " || event.key === "Spacebar") {
            if (!entry) {
                return;
            }
            event.preventDefault();
            namespace.filesToggleSelect(root, entry);
            focusRow(root, index);
        } else if (event.key === "Enter") {
            if (!entry) {
                return;
            }
            event.preventDefault();
            namespace.filesOpenEntry(root, entry);
        } else if (event.key.toLowerCase() === "a" && (event.ctrlKey || event.metaKey)) {
            event.preventDefault();
            namespace.filesSelectAll(root, true);
        }
    };

    /* ---- wiring ---- */

    function handleClick(root, event) {
        var button = event.target.closest("button");
        var checkbox = event.target.closest("[data-files-check]");
        var target = event.target;

        if (target.closest("[data-files-preview-close]")) {
            namespace.filesClosePreview(root);
            return;
        }
        if (target.closest("[data-files-preview-load]")) {
            namespace.filesLoadPreview(root);
            return;
        }
        if (target.closest("[data-files-more]")) {
            namespace.filesLoadMore(root);
            return;
        }
        var treeNode = button && button.closest("[data-files-tree]") ? button : null;
        if (treeNode && treeNode.hasAttribute("data-files-kind")) {
            namespace.filesTreeClick(root, treeNode);
            return;
        }
        var crumb = target.closest("[data-files-crumb]");
        if (crumb) {
            namespace.filesCrumbClick(root, crumb.getAttribute("data-files-crumb"));
            return;
        }
        var destinationCrumb = target.closest("[data-files-destination-crumb]");
        if (destinationCrumb) {
            namespace.filesDestinationCrumb(root, destinationCrumb.getAttribute("data-files-destination-crumb"));
            return;
        }
        var destinationFolder = target.closest("[data-files-destination-folder]");
        if (destinationFolder) {
            namespace.filesDestinationSelect(root, destinationFolder.getAttribute("data-files-destination-folder"));
            return;
        }
        var open = target.closest("[data-files-open]");
        if (open) {
            var state = namespace.getState(root);
            var entry = state ? namespace.filesEntryById(state, open.getAttribute("data-files-open")) : null;
            if (entry) {
                namespace.filesOpenEntry(root, entry);
            }
            return;
        }
        var row = target.closest("[data-files-row]");
        if (row && !checkbox) {
            focusRow(root, rowIndex(root, row));
        }
        var retryButton = target.closest("[data-files-job-retry]");
        if (retryButton) {
            namespace.filesRetryJob(root, retryButton.getAttribute("data-files-job-retry"));
            return;
        }
        var actionButton = target.closest("[data-action]");
        if (!actionButton) {
            return;
        }
        var action = actionButton.getAttribute("data-action");
        if (action === "refresh-files") {
            namespace.filesLoadConnections(root).then(function () {
                namespace.filesLoadTree(root).then(function () {
                    var files = namespace.filesState(root);
                    if (files && files.node) {
                        namespace.filesBrowse(root, files.node, { crumbs: files.crumbs });
                    }
                    namespace.filesLoadDestination(root);
                });
            });
            announce(root, t("integrations-files-refreshing", "Refreshing files…"));
        } else if (action === "import-files") {
            namespace.filesStartImport(root);
        } else if (action === "files-reconnect") {
            namespace.setTab(root, "connected", true);
            announce(root, t("integrations-files-reconnect-hint", "Reconnect the account in Connected, then come back."));
        }
    }

    function handleChange(root, event) {
        var target = event.target;
        if (target.matches("[data-files-provider]")) {
            namespace.filesProviderChange(root, target.value);
            return;
        }
        if (target.matches("[data-files-site-select]")) {
            namespace.filesLoadLists(root, target.value);
            return;
        }
        if (target.matches("[data-files-list-select]")) {
            namespace.filesSelectSharepointList(root, target.value);
            return;
        }
        if (target.matches("[data-files-conflict]")) {
            var policyFiles = namespace.filesState(root);
            if (policyFiles) {
                policyFiles.conflict = target.value;
                namespace.filesRenderTransfer(root);
            }
            return;
        }
        if (target.matches("[data-files-sort]")) {
            namespace.filesSetSort(root, target.value, "asc");
            return;
        }
        if (target.matches("[data-files-check]")) {
            var state = namespace.getState(root);
            var entry = state ? namespace.filesEntryById(state, target.getAttribute("data-files-check")) : null;
            if (entry) {
                namespace.filesToggleSelect(root, entry, target.checked);
            }
            return;
        }
        if (target.matches("[data-files-select-all]")) {
            namespace.filesSelectAll(root, target.checked);
            return;
        }
        if (target.matches("[data-files-bucket]")) {
            namespace.filesDestinationBucket(root, target.value);
            return;
        }
        if (target.matches("[data-files-format]")) {
            var files = namespace.filesState(root);
            if (files) {
                files.format = target.value;
                namespace.filesRenderTransfer(root);
            }
        }
    }

    function handleInput(root, event) {
        var target = event.target;
        if (!target.matches("[data-files-search]")) {
            return;
        }
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        if (files.searchTimer) {
            window.clearTimeout(files.searchTimer);
        }
        files.searchTimer = window.setTimeout(function () {
            files.query = target.value.trim();
            namespace.filesAudit("search", { provider: files.provider, term: files.query ? 1 : 0 });
            if (files.node) {
                namespace.filesBrowse(root, files.node, { crumbs: files.crumbs });
            }
        }, 400);
    }

    function install(root) {
        var target = panel(root);
        if (!target || target.dataset.filesEvents === "true") {
            return;
        }
        target.dataset.filesEvents = "true";
        target.addEventListener("click", function (event) { handleClick(root, event); });
        target.addEventListener("change", function (event) { handleChange(root, event); });
        target.addEventListener("input", function (event) { handleInput(root, event); });
        target.addEventListener("keydown", function (event) { namespace.filesKeydown(root, event); });
        var files = namespace.filesState(root);
        if (files) {
            files.installed = true;
        }
    }

    namespace.installFilesEvents = install;
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
