"use strict";

/* Files tab — import job list and retry (#3445).
   A failed transfer keeps the validated body it was created with, so Retry
   re-sends exactly that request as a new job instead of rebuilding it from a
   selection the operator may already have cleared. The row also carries the
   provenance of a SharePoint import (site · list · columns → destination) so a
   CSV can be traced back to the list it came from. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    }

    function jobStatusLabel(job) {
        if (job.status === "completed") {
            return t("integrations-files-job-completed", "Imported");
        }
        if (job.status === "partial") {
            return t("integrations-files-job-partial", "Imported with failures");
        }
        if (job.status === "failed" || job.status === "error") {
            return t("integrations-files-job-failed", "Failed");
        }
        return t("integrations-files-job-running", "Importing…");
    }

    function provenanceText(job) {
        var provenance = job.provenance;
        if (!provenance) {
            return "";
        }
        var destination = provenance.bucket || "";
        if (provenance.key) {
            destination += "/" + provenance.key;
        }
        var columns = Number(provenance.columns) > 0
            ? t("integrations-files-job-columns", "{count} columns", {
                count: String(provenance.columns)
            })
            : "";
        return [provenance.site, provenance.list, columns, destination]
            .filter(function (part) { return !!part; })
            .join(" · ");
    }

    function failedEntries(job) {
        return (Array.isArray(job.report) ? job.report : []).filter(function (entry) {
            return entry && (entry.status === "failed" || entry.status === "conflict");
        });
    }

    function canRetry(job, files) {
        if (!job.retryRequest || files.jobsStatus === "running") {
            return false;
        }
        return job.status === "error" || job.status === "failed" ||
            job.status === "partial" || Number(job.failed) > 0;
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
        files.jobs.forEach(function (job, index) {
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

            var provenance = provenanceText(job);
            if (provenance) {
                var source = document.createElement("span");
                source.className = "integrations-files-job-provenance";
                source.textContent = provenance;
                item.appendChild(source);
            }

            if (canRetry(job, files)) {
                var retry = document.createElement("button");
                retry.type = "button";
                retry.className = "integrations-button integrations-button-subtle integrations-files-job-retry";
                retry.setAttribute("data-files-job-retry", String(index));
                retry.setAttribute("aria-label", t(
                    "integrations-files-job-retry-aria",
                    "Retry {name} with the same request",
                    { name: job.name }
                ));
                retry.textContent = t("integrations-files-retry", "Retry");
                item.appendChild(retry);
            }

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
            if (Number(job.skipped) > 0) {
                var skipped = document.createElement("span");
                skipped.className = "integrations-files-job-skipped";
                skipped.textContent = t("integrations-files-job-skipped", "{count} skipped", {
                    count: String(job.skipped)
                });
                item.appendChild(skipped);
            }
            var failed = failedEntries(job);
            if (failed.length) {
                var failures = document.createElement("ul");
                failures.className = "integrations-files-job-failures";
                failed.forEach(function (entry) {
                    var row = document.createElement("li");
                    row.textContent = namespace.filesErrorMessage({
                        code: namespace.text(entry.detail, "provider_error")
                    });
                    failures.appendChild(row);
                });
                item.appendChild(failures);
            }
            list.appendChild(item);
        });
        region.appendChild(list);
    };

    namespace.filesRetryJob = async function (root, index) {
        var state = namespace.getState(root);
        var files = state ? namespace.filesState(root) : null;
        var position = Number(index);
        var job = files && Number.isInteger(position) && position >= 0 ? files.jobs[position] : null;
        if (!files || !job || !job.retryRequest || files.jobsStatus === "running") {
            return;
        }
        job.status = "running";
        job.id = "";
        job.done = 0;
        job.total = 0;
        job.failed = 0;
        job.skipped = 0;
        job.message = "";
        job.report = [];
        files.jobsStatus = "running";
        files.errorCode = "";
        files.openDriveUrl = "";
        namespace.filesRenderTransfer(root);
        try {
            var payload = await namespace.filesFetch(job.url || namespace.filesImportUrl(files.provider), {
                method: "POST",
                body: job.retryRequest
            });
            job.id = namespace.text(payload.job_id, "");
        } catch (error) {
            job.status = "error";
            job.message = namespace.filesErrorMessage(error);
            if (error && (error.code === "reconnect_required" || error.code === "not_connected")) {
                files.errorCode = error.code;
            }
        }
        namespace.filesRenderJobs(root);
        await namespace.filesPollJobs(root, 0);
    };
})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
