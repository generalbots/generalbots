"use strict";

/* Files tab — destination summary, import action and per-item progress
   (#3141 items 4, 5 and 6).

   The provider import route accepts one remote id per job, so a multi-selection
   becomes one job per item and the bar aggregates the results. Nothing here
   guesses a provider rule: the typed failure code decides the message. */

(function (namespace) {
    var POLL_INTERVAL = 1500;
    var POLL_ATTEMPTS = 120;

    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function wait(ms) {
        return new Promise(function (resolve) {
            window.setTimeout(resolve, ms);
        });
    }

    namespace.filesTransferCapability = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return { enabled: false, reason: "unavailable" };
        }
        if (!files.provider) {
            return { enabled: false, reason: t("integrations-files-no-provider", "No external drive is connected for this workspace.") };
        }
        var record = namespace.filesConnectionRecord(state, files.provider);
        if (!record || !record.connected) {
            return {
                enabled: false,
                reconnect: true,
                reason: t("integrations-files-error-not-connected", "This workspace has not connected the account.")
            };
        }
        if (files.errorCode === "reconnect_required") {
            return {
                enabled: false,
                reconnect: true,
                reason: t("integrations-files-error-reconnect", "The grant expired or was revoked — reconnect the account.")
            };
        }
        if (files.provider === "sharepoint") {
            return {
                enabled: false,
                reason: t(
                    "integrations-files-sharepoint-import",
                    "Importing SharePoint library files is not available yet."
                )
            };
        }
        if (!files.canWrite || record.canWrite === false) {
            return {
                enabled: false,
                reconnect: true,
                reason: t("integrations-files-error-read-only", "The grant is read-only — reconnect and allow import.")
            };
        }
        if (!namespace.filesDestinationTarget(root)) {
            return { enabled: false, reason: t("integrations-files-no-destination", "Choose a destination folder first.") };
        }
        var selection = namespace.filesSelection(state);
        if (!selection.count) {
            return { enabled: false, reason: t("integrations-files-no-selection", "Select at least one file to import.") };
        }
        return { enabled: true, reason: "", selection: selection };
    };

    function formatOptions(root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return [];
        }
        var seen = {};
        namespace.filesSelection(state).entries.forEach(function (entry) {
            entry.exportFormats.forEach(function (format) {
                if (!seen[format.format]) {
                    seen[format.format] = format;
                }
            });
        });
        return Object.keys(seen).map(function (key) {
            return seen[key];
        });
    }

    namespace.filesRenderTransfer = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        var bar = root.querySelector("[data-files-transfer]");
        var summary = root.querySelector("[data-files-transfer-summary]");
        var errorRegion = root.querySelector("[data-files-error]");
        var importButton = root.querySelector('[data-action="import-files"]');
        var reconnect = root.querySelector("[data-files-reconnect]");
        var formatField = root.querySelector("[data-files-format-field]");
        var formatSelect = root.querySelector("[data-files-format]");
        if (!bar || !summary) {
            return;
        }
        var selection = namespace.filesSelection(state);
        var destinationLabel = namespace.filesDestinationLabel(root);
        var parts = [
            t("integrations-files-selected-count", "{count} selected", { count: String(selection.count) }),
            namespace.filesFormatBytes(selection.totalSize)
        ];
        if (destinationLabel) {
            parts.push(t("integrations-files-destination-to", "to {path}", { path: destinationLabel }));
        }
        summary.textContent = selection.count
            ? parts.join(" · ")
            : (destinationLabel
                ? t("integrations-files-destination-to", "to {path}", { path: destinationLabel })
                : t("integrations-files-no-destination", "Choose a destination folder first."));
        bar.hidden = false;
        bar.classList.toggle("is-idle", selection.count === 0);

        var capability = namespace.filesTransferCapability(root);
        if (importButton) {
            importButton.disabled = !capability.enabled || files.jobsStatus === "running";
            importButton.setAttribute("aria-busy", String(files.jobsStatus === "running"));
            importButton.textContent = files.jobsStatus === "running"
                ? t("integrations-files-importing", "Importing…")
                : t("integrations-files-import", "Import to GB");
        }
        if (reconnect) {
            reconnect.hidden = !capability.reconnect;
        }
        if (errorRegion) {
            var message = capability.reason || "";
            if (files.errorCode && files.provider) {
                message = message || files.error;
            }
            var relevant = selection.count > 0 || capability.reconnect === true;
            errorRegion.hidden = !message || !relevant;
            errorRegion.textContent = relevant ? message : "";
        }
        var options = formatOptions(root);
        if (formatField && formatSelect) {
            formatField.hidden = !options.length;
            if (options.length) {
                var current = files.format;
                formatSelect.innerHTML = "";
                options.forEach(function (format) {
                    var option = document.createElement("option");
                    option.value = format.format;
                    option.textContent = format.format + (format.extension ? " (" + format.extension + ")" : "");
                    formatSelect.appendChild(option);
                });
                if (!current || !options.some(function (format) { return format.format === current; })) {
                    files.format = options[0].format;
                }
                formatSelect.value = files.format;
            }
        }
        namespace.filesRenderJobs(root);
    };

    function jobStatusLabel(job) {
        if (job.status === "completed") {
            return t("integrations-files-job-completed", "Imported");
        }
        if (job.status === "partial") {
            return t("integrations-files-job-partial", "Imported with failures");
        }
        if (job.status === "failed") {
            return t("integrations-files-job-failed", "Failed");
        }
        if (job.status === "error") {
            return t("integrations-files-job-failed", "Failed");
        }
        return t("integrations-files-job-running", "Importing…");
    }

    namespace.filesRenderJobs = function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        var region = root.querySelector("[data-files-jobs]");
        if (!state || !files || !region) {
            return;
        }
        region.innerHTML = "";
        region.hidden = !files.jobs.length;
        if (!files.jobs.length) {
            return;
        }
        var heading = document.createElement("p");
        heading.className = "integrations-files-jobs-heading";
        heading.setAttribute("role", "status");
        heading.setAttribute("aria-live", "polite");
        heading.textContent = t("integrations-files-jobs-title", "Import results");
        region.appendChild(heading);

        var list = document.createElement("ul");
        list.className = "integrations-files-jobs-list";
        files.jobs.forEach(function (job) {
            var item = document.createElement("li");
            item.className = "integrations-files-job is-" + (job.status || "running");
            var name = document.createElement("span");
            name.className = "integrations-files-job-name";
            name.textContent = job.name;
            item.appendChild(name);

            var stateLabel = document.createElement("span");
            stateLabel.className = "integrations-files-job-status";
            stateLabel.textContent = job.message || jobStatusLabel(job);
            item.appendChild(stateLabel);

            if (job.total > 0) {
                var progress = document.createElement("span");
                progress.className = "integrations-files-job-progress";
                progress.textContent = t(
                    "integrations-files-job-progress",
                    "{done} of {total} · {failed} failed",
                    {
                        done: String(job.done || 0),
                        total: String(job.total || 0),
                        failed: String(job.failed || 0)
                    }
                );
                item.appendChild(progress);
            }
            list.appendChild(item);
        });
        region.appendChild(list);
    };

    function importUrl(provider) {
        if (provider === "gdrive") {
            return namespace.filesUrls.gdriveImport;
        }
        if (provider === "onedrive") {
            return namespace.filesUrls.onedriveImport;
        }
        return "";
    }

    namespace.filesStartImport = async function (root) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        var capability = namespace.filesTransferCapability(root);
        if (!capability.enabled) {
            namespace.filesRenderTransfer(root);
            return;
        }
        var target = namespace.filesDestinationTarget(root);
        var provider = files.provider;
        var url = importUrl(provider);
        var entries = capability.selection.entries;
        files.jobs = [];
        files.jobsStatus = "running";
        files.errorCode = "";
        namespace.filesAudit("import_start", {
            provider: provider,
            items: entries.length,
            destination: target ? target.bucket : ""
        });
        namespace.filesRenderTransfer(root);

        for (var index = 0; index < entries.length; index += 1) {
            var entry = entries[index];
            var job = { name: entry.name, id: "", status: "running", done: 0, total: 1, failed: 0, message: "" };
            files.jobs.push(job);
            namespace.filesRenderJobs(root);
            var body = {
                remote_id: entry.id,
                destination_bucket: target.bucket,
                destination_prefix: target.prefix
            };
            if (provider === "gdrive" && entry.googleNative && files.format) {
                body.format = files.format;
            }
            try {
                var payload = await namespace.filesFetch(url, { method: "POST", body: body });
                job.id = namespace.text(payload.job_id, "");
                job.status = "running";
            } catch (error) {
                job.status = "error";
                job.message = namespace.filesErrorMessage(error);
                if (error && (error.code === "reconnect_required" || error.code === "not_connected")) {
                    files.errorCode = error.code;
                }
                namespace.filesAudit("import_error", {
                    provider: provider,
                    code: namespace.text(error && error.code, ""),
                    status: Number(error && error.status) || 0
                });
            }
            namespace.filesRenderJobs(root);
        }
        files.jobsStatus = "running";
        namespace.filesRenderTransfer(root);
        await namespace.filesPollJobs(root, 0);
    };

    namespace.filesPollJobs = async function (root, attempt) {
        var state = namespace.getState(root);
        var files = namespace.filesState(root);
        if (!state || !files) {
            return;
        }
        var pending = files.jobs.filter(function (job) {
            return job.id && (job.status === "running" || job.status === "queued");
        });
        if (!pending.length) {
            files.jobsStatus = "done";
            namespace.filesRenderTransfer(root);
            namespace.filesAudit("import_done", {
                jobs: files.jobs.length,
                failed: files.jobs.filter(function (job) { return job.status === "error" || job.status === "failed"; }).length
            });
            return;
        }
        if (attempt >= POLL_ATTEMPTS) {
            files.jobsStatus = "done";
            pending.forEach(function (job) {
                job.status = "error";
                job.message = t("integrations-files-job-timeout", "Still running — check the transfer list later.");
            });
            namespace.filesRenderTransfer(root);
            return;
        }
        await wait(POLL_INTERVAL);
        for (var index = 0; index < pending.length; index += 1) {
            var job = pending[index];
            try {
                var payload = await namespace.filesFetch(namespace.filesUrls.transfer + encodeURIComponent(job.id));
                job.status = namespace.text(payload.status, job.status);
                job.done = Number(payload.processed_items) || 0;
                job.total = Number(payload.total_items) || 0;
                job.failed = Number(payload.failed_items) || 0;
                if (payload.error && payload.error.code) {
                    job.message = namespace.filesErrorMessage({
                        code: payload.error.code,
                        message: payload.error.message
                    });
                    if (payload.error.reconnect) {
                        files.errorCode = payload.error.code;
                    }
                }
                if (job.status === "completed" || job.status === "partial") {
                    job.message = "";
                }
            } catch (error) {
                job.status = "error";
                job.message = namespace.filesErrorMessage(error);
            }
        }
        namespace.filesRenderJobs(root);
        await namespace.filesPollJobs(root, attempt + 1);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
