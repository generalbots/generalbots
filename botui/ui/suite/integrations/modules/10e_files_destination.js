"use strict";

/* Files tab — GB destination picker (#3141 item 4).
   The destination is a bucket plus a key prefix inside it: exactly what the
   import endpoint accepts (`destination_bucket`, `destination_prefix`). The
   picker starts at the bot's own Drive directory and only lists folders, so the
   operator cannot aim an import at a file. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function destinationState(root) {
        var files = namespace.filesState(root);
        return files ? files.destination : null;
    }

    namespace.filesDestinationTarget = function (root) {
        var destination = destinationState(root);
        if (!destination || !destination.bucket) {
            return null;
        }
        return {
            bucket: destination.bucket,
            prefix: destination.path || "",
            rootPath: destination.rootPath || ""
        };
    };

    namespace.filesDestinationLabel = function (root) {
        var target = namespace.filesDestinationTarget(root);
        if (!target) {
            return "";
        }
        return target.prefix ? target.bucket + "/" + target.prefix : target.bucket;
    };

    namespace.filesLoadDestination = async function (root) {
        var state = namespace.getState(root);
        var destination = destinationState(root);
        if (!state || !destination) {
            return;
        }
        destination.status = "loading";
        destination.error = "";
        namespace.filesRenderDestination(root);
        var botName = namespace.text(namespace.context.botName, "");
        var bucket = "";
        var rootPath = "";
        if (botName) {
            try {
                var context = await namespace.filesFetch(namespace.filesQuery(namespace.filesUrls.bucket, { bot: botName }));
                bucket = namespace.text(context.bucket, "");
                rootPath = namespace.text(context.key_prefix, "").replace(/\/+$/, "");
            } catch (error) {
                bucket = "";
            }
        }
        try {
            var payload = await namespace.filesFetch(namespace.filesUrls.buckets);
            var buckets = Array.isArray(payload) ? payload : [];
            destination.buckets = buckets.map(function (entry) {
                return namespace.text(entry && entry.name, "");
            }).filter(function (name) { return !!name; });
        } catch (error) {
            destination.buckets = [];
        }
        if (!bucket && destination.buckets.length) {
            bucket = destination.buckets[0];
        }
        if (!bucket) {
            destination.status = "error";
            destination.error = t(
                "integrations-files-destination-unavailable",
                "No General Bots Drive destination is available for this account."
            );
            namespace.filesRenderDestination(root);
            return;
        }
        destination.bucket = bucket;
        destination.rootPath = rootPath;
        destination.path = rootPath;
        destination.crumbs = rootPath
            ? [{ label: bucket, path: "" }, { label: botName || rootPath, path: rootPath }]
            : [{ label: bucket, path: "" }];
        await namespace.filesLoadDestinationFolders(root, destination.path, destination.crumbs);
        namespace.filesLoadQuota(root);
    };

    namespace.filesLoadDestinationFolders = async function (root, path, crumbs) {
        var state = namespace.getState(root);
        var destination = destinationState(root);
        if (!state || !destination) {
            return;
        }
        destination.status = "loading";
        namespace.filesRenderDestination(root);
        try {
            var payload = await namespace.filesFetch(namespace.filesQuery(namespace.filesUrls.fileList, {
                bucket: destination.bucket,
                path: path || "",
                scope: "bot"
            }));
            var items = Array.isArray(payload) ? payload : [];
            destination.items = items.filter(function (item) {
                return item && item.is_dir === true;
            }).map(function (item) {
                return {
                    name: namespace.text(item.name, ""),
                    path: namespace.text(item.path, ""),
                    isKb: item.is_kb === true
                };
            }).filter(function (item) {
                return item.name && item.path;
            }).sort(function (left, right) {
                return left.name.localeCompare(right.name);
            });
            destination.path = path || "";
            destination.crumbs = Array.isArray(crumbs) && crumbs.length ? crumbs.slice() : destination.crumbs;
            destination.status = "ready";
        } catch (error) {
            destination.status = "error";
            destination.error = namespace.filesErrorMessage(error);
        }
        namespace.filesRenderDestination(root);
    };

    namespace.filesLoadQuota = async function (root) {
        var state = namespace.getState(root);
        var destination = destinationState(root);
        if (!state || !destination) {
            return;
        }
        try {
            var payload = await namespace.filesFetch(namespace.filesUrls.quota);
            var used = Number(payload.used_bytes);
            var total = Number(payload.total_bytes);
            var available = Number(payload.available_bytes);
            destination.quota = {
                used: Number.isFinite(used) ? used : 0,
                total: Number.isFinite(total) ? total : 0,
                available: Number.isFinite(available) ? available : 0
            };
        } catch (error) {
            destination.quota = null;
        }
        namespace.filesRenderDestination(root);
    };

    namespace.filesRenderDestination = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        var destination = files.destination;
        var pathRegion = root.querySelector("[data-files-destination-path]");
        var crumbsRegion = root.querySelector("[data-files-destination-crumbs]");
        var listRegion = root.querySelector("[data-files-destination-folders]");
        var bucketSelect = root.querySelector("[data-files-bucket]");
        var quotaRegion = root.querySelector("[data-files-quota]");
        if (bucketSelect) {
            bucketSelect.innerHTML = "";
            var options = destination.buckets.length ? destination.buckets : (destination.bucket ? [destination.bucket] : []);
            options.forEach(function (name) {
                var option = document.createElement("option");
                option.value = name;
                option.textContent = name;
                bucketSelect.appendChild(option);
            });
            bucketSelect.value = destination.bucket;
            bucketSelect.disabled = options.length < 2;
        }
        if (pathRegion) {
            if (destination.status === "error") {
                pathRegion.className = "integrations-files-destination-path is-error";
                pathRegion.textContent = destination.error;
            } else {
                pathRegion.className = "integrations-files-destination-path";
                pathRegion.textContent = namespace.filesDestinationLabel(root) ||
                    t("integrations-files-destination-choosing", "Choosing a destination…");
            }
        }
        if (crumbsRegion) {
            crumbsRegion.innerHTML = "";
            destination.crumbs.forEach(function (crumb, index) {
                if (index > 0) {
                    var separator = document.createElement("span");
                    separator.className = "integrations-files-crumb-separator";
                    separator.setAttribute("aria-hidden", "true");
                    separator.textContent = "/";
                    crumbsRegion.appendChild(separator);
                }
                var button = document.createElement("button");
                button.type = "button";
                button.className = "integrations-files-crumb";
                button.textContent = crumb.label;
                button.setAttribute("data-files-destination-crumb", String(index));
                crumbsRegion.appendChild(button);
            });
            crumbsRegion.hidden = !destination.crumbs.length;
        }
        if (listRegion) {
            listRegion.innerHTML = "";
            if (destination.status === "loading") {
                var loading = document.createElement("p");
                loading.className = "integrations-files-preview-note";
                loading.textContent = t("integrations-files-destination-loading", "Loading folders…");
                listRegion.appendChild(loading);
            } else if (destination.status === "error") {
                var failure = document.createElement("p");
                failure.className = "integrations-files-preview-error";
                failure.textContent = destination.error;
                listRegion.appendChild(failure);
            } else if (!destination.items.length) {
                var empty = document.createElement("p");
                empty.className = "integrations-files-preview-note";
                empty.textContent = t(
                    "integrations-files-destination-empty",
                    "This folder has no subfolder — the import lands here."
                );
                listRegion.appendChild(empty);
            } else {
                destination.items.forEach(function (item) {
                    var button = document.createElement("button");
                    button.type = "button";
                    button.className = "integrations-files-destination-folder";
                    button.setAttribute("data-files-destination-folder", item.path);
                    button.textContent = item.name + (item.isKb ? " · " + t("integrations-files-kb", "Knowledge base") : "");
                    listRegion.appendChild(button);
                });
            }
        }
        if (quotaRegion) {
            var quota = destination.quota;
            if (!quota || !quota.total) {
                quotaRegion.textContent = "";
                quotaRegion.hidden = true;
            } else {
                var percent = Math.min(100, Math.round((quota.used / quota.total) * 100));
                quotaRegion.hidden = false;
                quotaRegion.textContent = t(
                    "integrations-files-quota",
                    "{used} of {total} used ({percent}%)",
                    {
                        used: namespace.filesFormatBytes(quota.used),
                        total: namespace.filesFormatBytes(quota.total),
                        percent: String(percent)
                    }
                );
            }
        }
        if (typeof namespace.filesRenderTransfer === "function") {
            namespace.filesRenderTransfer(root);
        }
    };

    namespace.filesDestinationSelect = function (root, path) {
        var destination = destinationState(root);
        if (!destination) {
            return;
        }
        var target = namespace.text(path, "");
        var crumbs = destination.crumbs.slice();
        if (target && target !== destination.path) {
            var parts = target.split("/").filter(function (part) { return !!part; });
            var baseParts = destination.rootPath
                ? destination.rootPath.split("/").filter(function (part) { return !!part; })
                : [];
            var relative = parts.slice(baseParts.length);
            crumbs = destination.crumbs.slice(0, baseParts.length ? 2 : 1);
            relative.forEach(function (part, index) {
                crumbs.push({
                    label: part,
                    path: parts.slice(0, baseParts.length + index + 1).join("/")
                });
            });
        }
        namespace.filesLoadDestinationFolders(root, target, crumbs);
    };

    namespace.filesDestinationCrumb = function (root, index) {
        var destination = destinationState(root);
        var position = Number(index);
        if (!destination || !Number.isInteger(position) || position < 0 || position >= destination.crumbs.length) {
            return;
        }
        var crumb = destination.crumbs[position];
        namespace.filesLoadDestinationFolders(root, crumb.path, destination.crumbs.slice(0, position + 1));
    };

    namespace.filesDestinationBucket = function (root, bucket) {
        var destination = destinationState(root);
        if (!destination || !bucket) {
            return;
        }
        destination.bucket = bucket;
        destination.rootPath = "";
        destination.path = "";
        destination.crumbs = [{ label: bucket, path: "" }];
        namespace.filesLoadDestinationFolders(root, "", destination.crumbs);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
