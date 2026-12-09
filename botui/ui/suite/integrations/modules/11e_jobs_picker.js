"use strict";

/* Jobs tab — the two pickers the new-job form needs (#3145).
   `provider` walks the provider folder tree (Google Drive or OneDrive) and its
   current folder is the export destination; `files` walks the GB bucket and its
   chosen file is the export source key. Both only read: the write happens in the
   job route, never here. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function pickerState(root, which) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return null;
        }
        if (!jobs.pickers) {
            jobs.pickers = {};
        }
        if (!jobs.pickers[which]) {
            jobs.pickers[which] = {
                id: "",
                crumbs: [{ id: "", label: t("integrations-jobs-folder-root", "Root") }],
                items: [],
                status: "idle",
                error: "",
                request: 0
            };
        }
        return jobs.pickers[which];
    }

    function region(root, which, suffix) {
        return root.querySelector('[data-jobs-' + which + (suffix || "") + "]");
    }

    namespace.jobsPickerReset = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.pickers = {};
        namespace.jobsRenderPicker(root, "provider");
        namespace.jobsRenderPicker(root, "files");
    };

    namespace.jobsPickerCurrentId = function (root, which) {
        var picker = pickerState(root, which);
        if (!picker) {
            return "";
        }
        var last = picker.crumbs[picker.crumbs.length - 1];
        return last ? last.id : "";
    };

    namespace.jobsPickerCurrentLabel = function (root, which) {
        var picker = pickerState(root, which);
        if (!picker) {
            return "";
        }
        return picker.crumbs.map(function (crumb) {
            return crumb.label;
        }).join(" / ");
    };

    function providerUrl(form, id) {
        if (form.provider === "gdrive") {
            return namespace.filesQuery(namespace.jobsUrls.gdriveBrowse, {
                folder_id: id || "root",
                drive_id: ""
            });
        }
        if (form.provider === "onedrive") {
            return namespace.filesQuery(namespace.jobsUrls.onedriveBrowse, {
                folder_id: id || "root"
            });
        }
        return "";
    }

    namespace.jobsPickerLoad = async function (root, which, id, label) {
        var jobs = namespace.jobsState(root);
        var picker = pickerState(root, which);
        var form = jobs && jobs.form ? jobs.form : null;
        if (!jobs || !picker || !form) {
            return;
        }
        var targetId = id || "";
        var url = which === "provider"
            ? providerUrl(form, targetId)
            : namespace.filesQuery("/api/files/list", {
                bucket: form.bucket,
                path: targetId,
                scope: "bot"
            });
        if (!url) {
            picker.status = "error";
            picker.error = t("integrations-jobs-folder-error", "The folders could not be listed.");
            namespace.jobsRenderPicker(root, which);
            return;
        }
        picker.request += 1;
        var requestId = picker.request;
        picker.status = "loading";
        picker.error = "";
        namespace.jobsRenderPicker(root, which);
        try {
            var payload = await namespace.jobsFetch(url);
            if (requestId !== picker.request) {
                return;
            }
            var items = which === "provider"
                ? (Array.isArray(payload.items) ? payload.items : [])
                : (Array.isArray(payload) ? payload : []);
            picker.items = items.map(function (raw) {
                var item = raw && typeof raw === "object" ? raw : {};
                var isFolder = which === "provider"
                    ? item.is_folder === true
                    : item.is_dir === true;
                return {
                    id: namespace.text(which === "provider" ? item.id : item.path, ""),
                    name: namespace.text(item.name, ""),
                    isFolder: isFolder,
                    size: Number(item.size_bytes || item.size) || 0,
                    modified: namespace.text(item.modified_at || item.modified, "")
                };
            }).filter(function (item) {
                return item.id && item.name && (which === "provider" ? item.isFolder : true);
            }).sort(function (left, right) {
                if (left.isFolder !== right.isFolder) {
                    return left.isFolder ? -1 : 1;
                }
                return left.name.localeCompare(right.name);
            });
            picker.id = targetId;
            if (label) {
                picker.crumbs = picker.crumbs.concat([{ id: targetId, label: label }]);
            }
            picker.status = "ready";
        } catch (error) {
            if (requestId !== picker.request) {
                return;
            }
            picker.status = "error";
            picker.error = namespace.jobsErrorMessage(error);
            picker.items = [];
        }
        namespace.jobsRenderPicker(root, which);
    };

    namespace.jobsPickerEnter = function (root, which, id, label) {
        var picker = pickerState(root, which);
        if (!picker) {
            return;
        }
        if (which === "files") {
            var form = namespace.jobsState(root).form;
            if (form) {
                form.key = id;
                form.keyLabel = label || id;
                namespace.jobsRenderForm(root);
            }
            return;
        }
        picker.crumbs = picker.crumbs.concat([{ id: id || "", label: label || id }]);
        namespace.jobsPickerLoad(root, which, id, null);
    };

    namespace.jobsPickerCrumb = function (root, which, index) {
        var picker = pickerState(root, which);
        var position = Number(index);
        if (!picker || !Number.isInteger(position) || position < 0 || position >= picker.crumbs.length) {
            return;
        }
        var crumb = picker.crumbs[position];
        picker.crumbs = picker.crumbs.slice(0, position + 1);
        namespace.jobsPickerLoad(root, which, crumb.id, null);
    };

    namespace.jobsRenderPicker = function (root, which) {
        var picker = pickerState(root, which);
        var crumbsRegion = region(root, which, "-crumbs");
        var listRegion = region(root, which, "-list");
        var currentRegion = region(root, which, "-current");
        if (!picker || !listRegion) {
            return;
        }
        if (crumbsRegion) {
            crumbsRegion.innerHTML = "";
            picker.crumbs.forEach(function (crumb, index) {
                if (index > 0) {
                    var separator = document.createElement("span");
                    separator.className = "integrations-jobs-picker-separator";
                    separator.setAttribute("aria-hidden", "true");
                    separator.textContent = "/";
                    crumbsRegion.appendChild(separator);
                }
                var button = document.createElement("button");
                button.type = "button";
                button.className = "integrations-jobs-picker-crumb";
                button.setAttribute("data-jobs-picker", which);
                button.setAttribute("data-jobs-picker-crumb", String(index));
                button.textContent = crumb.label;
                crumbsRegion.appendChild(button);
            });
        }
        if (currentRegion) {
            currentRegion.textContent = which === "provider"
                ? (namespace.jobsPickerCurrentLabel(root, which) || t("integrations-jobs-folder-root", "Root"))
                : (namespace.jobsState(root).form.keyLabel || t("integrations-jobs-no-file", "No file selected"));
        }
        listRegion.innerHTML = "";
        listRegion.setAttribute("aria-busy", String(picker.status === "loading"));
        if (picker.status === "loading") {
            var loading = document.createElement("p");
            loading.className = "integrations-jobs-picker-note";
            loading.textContent = t("integrations-jobs-folder-loading", "Loading folders…");
            listRegion.appendChild(loading);
            return;
        }
        if (picker.status === "error") {
            var failure = document.createElement("p");
            failure.className = "integrations-jobs-picker-note is-error";
            failure.setAttribute("role", "alert");
            failure.textContent = picker.error;
            listRegion.appendChild(failure);
            return;
        }
        if (!picker.items.length) {
            var empty = document.createElement("p");
            empty.className = "integrations-jobs-picker-note";
            empty.textContent = which === "provider"
                ? t("integrations-jobs-folder-empty", "No subfolder here.")
                : t("integrations-jobs-file-empty", "No file in this folder.");
            listRegion.appendChild(empty);
            return;
        }
        picker.items.forEach(function (item) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "integrations-jobs-picker-item" +
                (item.isFolder ? " is-folder" : " is-file");
            button.setAttribute("data-jobs-picker", which);
            button.setAttribute(
                "data-jobs-picker-" + (item.isFolder ? "enter" : "file"),
                item.id
            );
            button.setAttribute("data-jobs-picker-label", item.name);
            var name = document.createElement("span");
            name.className = "integrations-jobs-picker-name";
            name.textContent = item.name + (item.isFolder ? "/" : "");
            button.appendChild(name);
            if (!item.isFolder) {
                var meta = document.createElement("span");
                meta.className = "integrations-jobs-picker-meta";
                meta.textContent = namespace.filesFormatBytes(item.size);
                button.appendChild(meta);
            }
            listRegion.appendChild(button);
        });
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
