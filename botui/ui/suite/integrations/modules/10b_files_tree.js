"use strict";

/* Files tab — connections, provider switch and the left tree (#3141).
   The tree is the only place that knows a provider has drives / sites: the
   list module only ever receives a resolved node. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    namespace.filesConnectionRecord = function (state, slug) {
        var files = state && state.files ? state.files : null;
        return files && files.connectionMap ? (files.connectionMap[slug] || null) : null;
    };

    namespace.filesLoadConnections = async function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        files.connectionsStatus = "loading";
        files.connections = [];
        files.connectionMap = {};
        try {
            var payload = await namespace.filesFetch(namespace.filesUrls.connections);
            files.connections = namespace.filesNormalizeConnections(payload);
            files.connections.forEach(function (record) {
                files.connectionMap[record.slug] = record;
            });
            files.connectionsStatus = "ready";
        } catch (error) {
            files.connectionsStatus = "error";
            files.error = namespace.text(error && error.message, "");
            files.errorCode = namespace.text(error && error.code, "");
        }
        namespace.filesFillProviderSelect(root);
    };

    namespace.filesFillProviderSelect = function (root) {
        var files = namespace.filesState(root);
        var select = root.querySelector("[data-files-provider]");
        if (!files || !select) {
            return;
        }
        var previous = files.provider;
        select.innerHTML = "";
        namespace.filesProviders.forEach(function (provider) {
            var record = files.connectionMap[provider.slug];
            var option = document.createElement("option");
            option.value = provider.slug;
            var label = namespace.filesProviderLabel(provider.slug);
            if (record && record.connected) {
                option.textContent = label;
            } else if (record && record.configured) {
                option.textContent = label + " — " + t("integrations-files-not-connected", "not connected");
            } else {
                option.textContent = label + " — " + t("integrations-files-not-configured", "not configured");
            }
            option.disabled = !record || !record.connected;
            select.appendChild(option);
        });
        var available = namespace.filesProviders.filter(function (provider) {
            var record = files.connectionMap[provider.slug];
            return record && record.connected;
        });
        var chosen = previous && files.connectionMap[previous] && files.connectionMap[previous].connected
            ? previous
            : (available[0] ? available[0].slug : "");
        files.provider = chosen;
        select.value = chosen;
        namespace.filesRenderConnectionState(root);
    };

    namespace.filesRenderConnectionState = function (root) {
        var files = namespace.filesState(root);
        var region = root.querySelector("[data-files-connection]");
        if (!files || !region) {
            return;
        }
        var provider = files.provider;
        var record = provider ? files.connectionMap[provider] : null;
        region.className = "integrations-files-connection";
        region.textContent = "";
        if (files.connectionsStatus === "loading") {
            region.textContent = t("integrations-files-checking-connections", "Checking connected accounts…");
            return;
        }
        if (files.connectionsStatus === "error") {
            region.className = "integrations-files-connection is-error";
            region.textContent = t("integrations-files-connections-error", "The connected accounts could not be listed.");
            return;
        }
        if (!provider || !record) {
            region.textContent = t("integrations-files-no-provider", "No external drive is connected for this workspace.");
            return;
        }
        var parts = [namespace.filesProviderLabel(provider)];
        if (record.account) {
            parts.push(record.account);
        }
        if (record.connected) {
            parts.push(t("integrations-files-connection-ok", "Connected"));
        } else {
            region.className = "integrations-files-connection is-error";
            parts.push(t("integrations-files-not-connected", "not connected"));
            region.textContent = parts.join(" · ");
            return;
        }
        if (record.canWrite) {
            parts.push(t("integrations-files-write-granted", "import allowed"));
        } else {
            parts.push(t("integrations-files-read-only", "read-only grant — reconnect to allow import"));
        }
        if (record.lastError) {
            parts.push(record.lastError);
            region.className = "integrations-files-connection is-error";
        }
        region.textContent = parts.join(" · ");
    };

    function treeButton(label, attrs, extraClass) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "integrations-files-tree-node" + (extraClass ? " " + extraClass : "");
        button.textContent = label;
        Object.keys(attrs || {}).forEach(function (key) {
            button.setAttribute("data-files-" + key, attrs[key]);
        });
        return button;
    }

    function section(title) {
        var wrapper = document.createElement("div");
        wrapper.className = "integrations-files-tree-section";
        var heading = document.createElement("p");
        heading.className = "integrations-files-tree-heading";
        heading.textContent = title;
        wrapper.appendChild(heading);
        return wrapper;
    }

    namespace.filesRenderTree = function (root, sections) {
        var region = root.querySelector("[data-files-tree]");
        if (!region) {
            return;
        }
        region.innerHTML = "";
        sections.forEach(function (entry) {
            region.appendChild(entry);
        });
    };

    namespace.filesRenderTreeMessage = function (root, message, isError) {
        var region = root.querySelector("[data-files-tree]");
        if (!region) {
            return;
        }
        var paragraph = document.createElement("p");
        paragraph.className = "integrations-files-tree-message" + (isError ? " is-error" : "");
        paragraph.textContent = message;
        region.innerHTML = "";
        region.appendChild(paragraph);
    };

    namespace.filesLoadTree = async function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        files.treeRequest += 1;
        var requestId = files.treeRequest;
        var provider = files.provider;
        files.treeStatus = "loading";
        files.drives = [];
        files.sites = [];
        files.libraries = [];
        files.activeSiteId = "";
        namespace.filesRenderTreeMessage(root, t("integrations-files-loading-tree", "Loading drives and folders…"), false);
        if (!provider) {
            files.treeStatus = "empty";
            namespace.filesRenderTreeMessage(root, t("integrations-files-no-provider", "No external drive is connected for this workspace."), false);
            return;
        }
        try {
            if (provider === "gdrive") {
                var drivesPayload = await namespace.filesFetch(namespace.filesUrls.gdriveDrives);
                if (requestId !== files.treeRequest) {
                    return;
                }
                files.drives = (Array.isArray(drivesPayload.drives) ? drivesPayload.drives : []).map(function (drive) {
                    return { id: namespace.text(drive.id, ""), name: namespace.text(drive.name, ""), kind: namespace.text(drive.kind, "") };
                }).filter(function (drive) { return drive.id && drive.name; });
            } else if (provider === "sharepoint") {
                var sitesPayload = await namespace.filesFetch(namespace.filesUrls.sharepointSites);
                if (requestId !== files.treeRequest) {
                    return;
                }
                files.sites = (Array.isArray(sitesPayload.sites) ? sitesPayload.sites : []).map(function (site) {
                    return {
                        id: namespace.text(site.id, ""),
                        name: namespace.text(site.display_name || site.name, ""),
                        webUrl: namespace.safeUrl(site.web_url || "")
                    };
                }).filter(function (site) { return site.id && site.name; });
            }
            if (requestId !== files.treeRequest) {
                return;
            }
            files.treeStatus = "ready";
            namespace.filesRenderTreeSections(root);
        } catch (error) {
            if (requestId !== files.treeRequest) {
                return;
            }
            files.treeStatus = "error";
            files.treeError = namespace.text(error && error.message, "");
            if (error && error.code === "reconnect_required") {
                files.errorCode = error.code;
            }
            namespace.filesRenderTreeMessage(root, namespace.filesErrorMessage(error), true);
            namespace.filesRenderConnectionState(root);
        }
    };

    namespace.filesRenderTreeSections = function (root) {
        var files = namespace.filesState(root);
        var sections = [];
        var provider = files.provider;

        var drivesSection = section(t("integrations-files-tree-places", "Places"));
        if (provider === "gdrive") {
            drivesSection.appendChild(treeButton(t("integrations-files-my-drive", "My Drive"), {
                kind: "folder", label: t("integrations-files-my-drive", "My Drive")
            }, "is-root"));
            files.drives.forEach(function (drive) {
                drivesSection.appendChild(treeButton(drive.name, {
                    kind: "drive", drive: drive.id, label: drive.name
                }));
            });
        } else if (provider === "onedrive") {
            drivesSection.appendChild(treeButton(t("integrations-files-my-drive", "My Drive"), {
                kind: "folder", label: t("integrations-files-my-drive", "My Drive")
            }, "is-root"));
            drivesSection.appendChild(treeButton(t("integrations-files-shared-account", "Shared with me"), {
                kind: "shared", label: t("integrations-files-shared-account", "Shared with me")
            }));
        } else if (provider === "sharepoint") {
            if (!files.sites.length) {
                drivesSection.appendChild(treeButton(t("integrations-files-search-sites", "Search sites"), {
                    kind: "sites", label: t("integrations-files-sites", "Sites")
                }));
            }
            files.sites.forEach(function (site) {
                drivesSection.appendChild(treeButton(site.name, {
                    kind: "site", site: site.id, label: site.name
                }));
            });
        }
        sections.push(drivesSection);

        if (provider === "sharepoint" && files.libraries.length) {
            var librarySection = section(t("integrations-files-libraries", "Libraries"));
            files.libraries.forEach(function (library) {
                librarySection.appendChild(treeButton(library.name, {
                    kind: "library", site: library.siteId, drive: library.id, label: library.name
                }));
            });
            sections.push(librarySection);
        }

        namespace.filesRenderTree(root, sections);
        var active = files.node;
        root.querySelectorAll("[data-files-kind]").forEach(function (button) {
            var matches = active && (
                (button.dataset.filesKind === "drive" && active.driveId === button.getAttribute("data-files-drive")) ||
                (button.dataset.filesKind === "site" && active.siteId === button.getAttribute("data-files-site")) ||
                (button.dataset.filesKind === "library" && active.driveId === button.getAttribute("data-files-drive"))
            );
            if (matches) {
                button.setAttribute("aria-current", "true");
            }
        });
    };

    namespace.filesTreeClick = function (root, button) {
        var files = namespace.filesState(root);
        if (!files || !button) {
            return;
        }
        var kind = button.getAttribute("data-files-kind");
        var label = button.getAttribute("data-files-label") || button.textContent;
        if (kind === "folder" && files.provider === "gdrive") {
            namespace.filesBrowse(root, { provider: "gdrive", folderId: "root", label: label }, { crumbs: null });
            return;
        }
        if (kind === "drive") {
            namespace.filesBrowse(root, {
                provider: "gdrive",
                folderId: "root",
                driveId: button.getAttribute("data-files-drive"),
                label: label
            }, { crumbs: null });
            return;
        }
        if (kind === "shared") {
            namespace.filesBrowse(root, { provider: "onedrive", collection: "shared", label: label }, { crumbs: null });
            return;
        }
        if (kind === "site") {
            namespace.filesOpenSite(root, button.getAttribute("data-files-site"));
            return;
        }
        if (kind === "library") {
            namespace.filesSelectSharepointSite(root, button.getAttribute("data-files-site"));
            namespace.filesBrowse(root, {
                provider: "sharepoint",
                siteId: button.getAttribute("data-files-site"),
                driveId: button.getAttribute("data-files-drive"),
                folderId: "",
                label: label
            }, { crumbs: null });
        }
    };

    namespace.filesOpenSite = async function (root, siteId) {
        var files = namespace.filesState(root);
        if (!files || !siteId) {
            return;
        }
        namespace.filesSelectSharepointSite(root, siteId);
        files.activeSiteId = siteId;
        files.libraries = [];
        files.treeStatus = "loading";
        try {
            var payload = await namespace.filesFetch(namespace.filesQuery(namespace.filesUrls.sharepointLibraries, {
                site_id: siteId
            }));
            var libraries = Array.isArray(payload.libraries) ? payload.libraries : [];
            files.libraries = libraries.map(function (library) {
                return {
                    id: namespace.text(library.id, ""),
                    siteId: siteId,
                    name: namespace.text(library.name, ""),
                    driveType: namespace.text(library.drive_type, "")
                };
            }).filter(function (library) { return library.id && library.name; });
            files.treeStatus = "ready";
            namespace.filesRenderTreeSections(root);
            if (!files.libraries.length) {
                namespace.filesRenderTreeMessage(
                    root,
                    t("integrations-files-no-libraries", "This site has no document library the grant can read."),
                    false
                );
            }
        } catch (error) {
            files.treeStatus = "error";
            namespace.filesRenderTreeMessage(root, namespace.filesErrorMessage(error), true);
        }
    };

    namespace.filesProviderChange = function (root, slug) {
        var files = namespace.filesState(root);
        if (!files || !slug) {
            return;
        }
        files.provider = slug;
        files.node = null;
        files.crumbs = [];
        files.items = [];
        files.selected = {};
        files.query = "";
        files.nextPageToken = "";
        files.previewItem = null;
        files.previewStatus = "idle";
        files.format = "";
        files.sharepointSiteId = "";
        files.sharepointListId = "";
        files.sharepointLists = [];
        files.sharepointStatus = "idle";
        files.sharepointError = "";
        files.sharepointColumns = [];
        files.sharepointColumnsStatus = "idle";
        files.sharepointColumnsError = "";
        files.openDriveUrl = "";
        var search = root.querySelector("[data-files-search]");
        if (search) {
            search.value = "";
        }
        namespace.filesRenderConnectionState(root);
        namespace.filesRenderFiles(root);
        namespace.filesLoadDestination(root);
        if (namespace.filesConnectionRecord(namespace.getState(root), slug)) {
            namespace.filesLoadTree(root).then(function () {
                if (files.node) {
                    return;
                }
                if (slug === "sharepoint") {
                    namespace.filesLoadLists(root);
                    namespace.filesRenderBreadcrumb(root);
                    namespace.filesRenderFiles(root);
                    return;
                }
                namespace.filesBrowse(root, { provider: slug, folderId: "root", label: namespace.filesProviderLabel(slug) }, { crumbs: null });
            });
        }
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
