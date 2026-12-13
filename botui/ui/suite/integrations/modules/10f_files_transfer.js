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
            var sharepoint = namespace.filesSharepointCapability(root);
            if (sharepoint && !sharepoint.enabled) {
                return { enabled: false, reason: sharepoint.reason };
            }
            return {
                enabled: true,
                reason: "",
                selection: namespace.filesSelection(state)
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
        namespace.filesRenderSharepoint(root);
        var sharepointList = files.provider === "sharepoint"
            ? namespace.filesSharepointTarget(root)
            : null;
        var parts = sharepointList && sharepointList.listName
            ? [sharepointList.listName]
            : [
                t("integrations-files-selected-count", "{count} selected", { count: String(selection.count) }),
                namespace.filesFormatBytes(selection.totalSize)
            ];
        if (destinationLabel) {
            parts.push(t("integrations-files-destination-to", "to {path}", { path: destinationLabel }));
        }
        var hasTarget = sharepointList ? parts.length > 0 : selection.count > 0;
        summary.textContent = hasTarget
            ? parts.join(" · ")
            : (destinationLabel
                ? t("integrations-files-destination-to", "to {path}", { path: destinationLabel })
                : t("integrations-files-no-destination", "Choose a destination folder first."));
        bar.hidden = false;
        bar.classList.toggle("is-idle", !hasTarget);

        var openDrive = root.querySelector("[data-files-open-drive]");
        if (openDrive) {
            openDrive.hidden = !files.openDriveUrl;
            if (files.openDriveUrl) {
                openDrive.href = files.openDriveUrl;
            }
        }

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
            var relevant = selection.count > 0 || capability.reconnect === true ||
                files.provider === "sharepoint";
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

    namespace.filesImportUrl = function (provider) {
        if (provider === "gdrive") {
            return namespace.filesUrls.gdriveImport;
        }
        if (provider === "onedrive") {
            return namespace.filesUrls.onedriveImport;
        }
        return "";
    };

    /* SharePoint imports one list as a CSV; the ids come from the selectors. */
    async function startSharepointImport(root, files) {
        var sharepointJob = namespace.filesSharepointJob(root);
        if (!sharepointJob) {
            namespace.filesRenderTransfer(root);
            return;
        }
        var job = {
            name: sharepointJob.name,
            id: "",
            status: "running",
            done: 0,
            total: 0,
            failed: 0,
            skipped: 0,
            message: "",
            url: namespace.filesUrls.sharepointImport,
            retryRequest: sharepointJob.body,
            provenance: sharepointJob.provenance
        };
        files.jobs = [job];
        files.jobsStatus = "running";
        files.errorCode = "";
        files.openDriveUrl = "";
        namespace.filesAudit("import_start", {
            provider: files.provider,
            items: 1,
            destination: sharepointJob.body.destination_bucket,
            conflict: sharepointJob.body.conflict
        });
        namespace.filesRenderTransfer(root);
        try {
            var payload = await namespace.filesFetch(job.url, { method: "POST", body: sharepointJob.body });
            job.id = namespace.text(payload.job_id, "");
        } catch (error) {
            job.status = "error";
            job.message = namespace.filesSharepointFailure(error);
            if (error && (error.code === "reconnect_required" || error.code === "not_connected")) {
                files.errorCode = error.code;
            }
            namespace.filesAudit("import_error", {
                provider: files.provider,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
        }
        namespace.filesRenderJobs(root);
        files.jobsStatus = "running";
        namespace.filesRenderTransfer(root);
        await namespace.filesPollJobs(root, 0);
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
        if (files.provider === "sharepoint") {
            await startSharepointImport(root, files);
            return;
        }
        var target = namespace.filesDestinationTarget(root);
        var provider = files.provider;
        var url = namespace.filesImportUrl(provider);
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
            var body = {
                remote_id: entry.id,
                destination_bucket: target.bucket,
                destination_prefix: target.prefix
            };
            if (provider === "gdrive" && entry.googleNative && files.format) {
                body.format = files.format;
            }
            var job = {
                name: entry.name,
                id: "",
                status: "running",
                done: 0,
                total: 1,
                failed: 0,
                message: "",
                url: url,
                retryRequest: body
            };
            files.jobs.push(job);
            namespace.filesRenderJobs(root);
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
            if (files.jobs.some(function (job) {
                return job.status === "completed" || job.status === "partial";
            })) {
                files.openDriveUrl = "/drive";
            }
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
                job.skipped = Number(payload.skipped_items) || 0;
                if (Array.isArray(payload.report)) {
                    job.report = payload.report;
                }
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
