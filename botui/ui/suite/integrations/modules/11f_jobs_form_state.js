"use strict";

/* Jobs tab — the new-job form model (#3145).
   This half owns the state and the lookups the form needs (provider list,
   buckets, SharePoint sites → lists → columns). Rendering and submit live in
   `11f_jobs_form.js`.

   Two job types are offered because two job creators exist and nothing else
   does: `export` (GB file → provider, `routes_transfers.rs:162` /
   `routes_onedrive.rs:279` / `routes_sharepoint_transfers.rs:151`) and
   `import` (SharePoint list → GB CSV, `routes_sharepoint_transfers.rs:72`).
   File imports stay in the Files tab, which already owns the destination picker
   and the one-remote-id-per-job fan-out. */

(function (namespace) {
    namespace.jobsFormDefault = function () {
        return {
            open: false,
            mode: "export",
            provider: "",
            status: "idle",
            error: "",
            errorFields: [],
            notice: "",
            buckets: [],
            bucket: "",
            root: "",
            key: "",
            keyLabel: "",
            name: "",
            policy: "skip",
            dryRun: false,
            schedule: "",
            sites: [],
            siteId: "",
            lists: [],
            listId: "",
            columns: [],
            columnsStatus: "idle",
            columnsError: "",
            mapping: {},
            mappingSignature: ""
        };
    };

    namespace.jobsForm = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return null;
        }
        if (!jobs.form) {
            jobs.form = namespace.jobsFormDefault();
        }
        return jobs.form;
    };

    namespace.jobsFormMode = function (root, mode) {
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        form.mode = mode === "import" ? "import" : "export";
        form.provider = "";
        form.error = "";
        form.errorFields = [];
        form.notice = "";
        form.siteId = "";
        form.lists = [];
        form.listId = "";
        form.columns = [];
        form.mapping = {};
        form.mappingSignature = "";
        form.autoKey = true;
        form.key = "";
        form.keyLabel = "";
        namespace.jobsRenderForm(root);
        namespace.jobsFormLoadProviders(root);
    };

    namespace.jobsFormReset = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.form = namespace.jobsFormDefault();
        if (typeof namespace.jobsPickerReset === "function") {
            namespace.jobsPickerReset(root);
        }
        namespace.jobsRenderForm(root);
    };

    /* ---- provider list (only a connected account can run a job) ---- */

    namespace.jobsProviderOptions = function (root) {
        var files = namespace.filesState(root);
        var form = namespace.jobsForm(root);
        if (!files || !form) {
            return [];
        }
        return namespace.filesProviders.filter(function (provider) {
            var record = files.connectionMap[provider.slug];
            if (!record || !record.connected) {
                return false;
            }
            if (form.mode === "import") {
                return provider.slug === "sharepoint";
            }
            return form.mode === "export";
        });
    };

    namespace.jobsFormLoadProviders = async function (root) {
        var files = namespace.filesState(root);
        if (!files) {
            return;
        }
        if (files.connectionsStatus !== "ready") {
            await namespace.filesLoadConnections(root);
        }
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        var options = namespace.jobsProviderOptions(root);
        if (!options.some(function (option) {
            return option.slug === form.provider;
        })) {
            form.provider = options.length ? options[0].slug : "";
        }
        namespace.jobsRenderForm(root);
        if (form.provider) {
            await namespace.jobsFormProviderChange(root, form.provider, true);
        }
    };

    namespace.jobsFormProviderChange = async function (root, slug, silent) {
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        var changed = form.provider !== slug;
        form.provider = slug || "";
        form.error = "";
        form.errorFields = [];
        if (changed) {
            form.siteId = "";
            form.lists = [];
            form.listId = "";
            form.columns = [];
            form.mapping = {};
        }
        await namespace.jobsFormLoadBuckets(root);
        if (form.mode === "export" && form.bucket) {
            await namespace.jobsPickerLoad(root, "files", "");
        }
        if (form.provider === "sharepoint") {
            await namespace.jobsFormLoadSites(root);
            if (form.listId) {
                await namespace.jobsFormLoadColumns(root);
            }
        } else if (form.provider && form.mode === "export") {
            var picker = namespace.jobsState(root).pickers;
            if (!silent || !picker || !picker.provider || !picker.provider.items.length) {
                await namespace.jobsPickerLoad(root, "provider", "");
            }
        }
        namespace.jobsRenderForm(root);
    };

    namespace.jobsFormLoadBuckets = async function (root) {
        var form = namespace.jobsForm(root);
        var botName = namespace.text(namespace.context.botName, "");
        if (!form || form.buckets.length) {
            return;
        }
        var bucket = "";
        var rootPath = "";
        if (botName) {
            try {
                var context = await namespace.jobsFetch(
                    namespace.filesQuery(namespace.jobsUrls.bucket, { bot: botName })
                );
                bucket = namespace.text(context.bucket, "");
                rootPath = namespace.text(context.key_prefix, "").replace(/\/+$/, "");
            } catch (error) {
                bucket = "";
            }
        }
        try {
            var payload = await namespace.jobsFetch(namespace.jobsUrls.buckets);
            var list = Array.isArray(payload) ? payload : [];
            form.buckets = list.map(function (entry) {
                return namespace.text(entry && entry.name, "");
            }).filter(function (name) { return !!name; });
        } catch (error) {
            form.buckets = [];
        }
        if (!form.buckets.length && bucket) {
            form.buckets = [bucket];
        }
        if (!form.bucket) {
            form.bucket = bucket || form.buckets[0] || "";
        }
        form.root = rootPath;
    };

    /* ---- SharePoint site → list → columns ---- */

    namespace.jobsFormLoadSites = async function (root) {
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        try {
            var payload = await namespace.jobsFetch(
                namespace.filesQuery(namespace.jobsUrls.sharepointSites, { page_size: 50 })
            );
            var sites = Array.isArray(payload.sites) ? payload.sites : [];
            form.sites = sites.map(function (site) {
                return {
                    id: namespace.text(site.id, ""),
                    name: namespace.text(site.display_name || site.name, site.id)
                };
            }).filter(function (site) { return !!site.id; });
            if (!form.siteId && form.sites.length) {
                form.siteId = form.sites[0].id;
            }
        } catch (error) {
            form.sites = [];
            form.error = namespace.jobsErrorMessage(error);
        }
        if (form.siteId) {
            await namespace.jobsFormLoadLists(root);
        }
    };

    namespace.jobsFormLoadLists = async function (root) {
        var form = namespace.jobsForm(root);
        if (!form || !form.siteId) {
            return;
        }
        try {
            var payload = await namespace.jobsFetch(namespace.filesQuery(
                namespace.jobsUrls.sharepointLists,
                { site_id: form.siteId, page_size: 100 }
            ));
            var lists = Array.isArray(payload.lists) ? payload.lists : [];
            form.lists = lists.map(function (list) {
                return {
                    id: namespace.text(list.id, ""),
                    name: namespace.text(list.display_name || list.name, list.id),
                    isLibrary: list.is_library === true
                };
            }).filter(function (list) {
                return !!list.id && !list.isLibrary;
            });
        } catch (error) {
            form.lists = [];
            form.error = namespace.jobsErrorMessage(error);
        }
        form.listId = "";
        form.columns = [];
        form.mapping = {};
        namespace.jobsRenderForm(root);
    };

    namespace.jobsFormLoadColumns = async function (root) {
        var form = namespace.jobsForm(root);
        if (!form || !form.siteId || !form.listId) {
            return;
        }
        form.columnsStatus = "loading";
        form.columnsError = "";
        namespace.jobsRenderForm(root);
        try {
            var payload = await namespace.jobsFetch(namespace.filesQuery(
                namespace.jobsUrls.sharepointColumns,
                { site_id: form.siteId, list_id: form.listId }
            ));
            var columns = Array.isArray(payload.columns) ? payload.columns : [];
            form.columns = columns.filter(function (column) {
                return column && column.hidden !== true;
            }).map(function (column) {
                var internal = namespace.text(column.internal_name, "");
                return {
                    internal: internal,
                    display: namespace.text(column.display_name, internal),
                    kind: namespace.text(column.kind, ""),
                    required: column.required === true,
                    readOnly: column.read_only === true
                };
            }).filter(function (column) {
                return !!column.internal;
            });
            form.mapping = {};
            form.columns.forEach(function (column) {
                form.mapping[column.internal] = { selected: true, header: column.internal };
            });
            form.columnsStatus = "ready";
        } catch (error) {
            form.columns = [];
            form.columnsStatus = "error";
            form.columnsError = namespace.jobsErrorMessage(error);
        }
        namespace.jobsRenderForm(root);
    };

    function slug(value) {
        return String(value || "").trim().toLowerCase()
            .replace(/[^a-z0-9._-]+/g, "-")
            .replace(/^-+|-+$/g, "")
            .slice(0, 60);
    }

    namespace.jobsFormSelectList = function (root, listId) {
        var form = namespace.jobsForm(root);
        if (!form) {
            return;
        }
        form.listId = listId || "";
        form.columns = [];
        form.mapping = {};
        if (!form.key || form.autoKey) {
            var list = form.lists.filter(function (entry) { return entry.id === form.listId; })[0];
            form.key = form.listId
                ? "sharepoint/" + (slug(list ? list.name : form.listId) || form.listId) + ".csv"
                : form.key;
            form.autoKey = true;
        }
        namespace.jobsFormLoadColumns(root);
    };

    namespace.jobsFormSelectSite = function (root, siteId) {
        var form = namespace.jobsForm(root);
        if (!form || form.siteId === siteId) {
            return;
        }
        form.siteId = siteId || "";
        form.lists = [];
        form.listId = "";
        form.columns = [];
        form.mapping = {};
        namespace.jobsFormLoadLists(root);
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
