"use strict";

/* Jobs tab — loading a job and rendering its header, counters and typed failure
   (#3145). The report table, the conflict choice and the footer live in
   `11c2_jobs_report.js` so each file stays well under the size gate. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    var EXTRA_CODES = {
        too_large: ["integrations-jobs-error-too-large", "The selection is larger than the job limit."],
        path_refused: ["integrations-jobs-error-path", "The path is not allowed."],
        invalid_request: ["integrations-jobs-error-invalid", "The request was refused."],
        invalid_mapping: ["integrations-jobs-error-mapping", "The column mapping was refused."]
    };

    namespace.jobsErrorMessage = function (error) {
        var code = namespace.text(error && error.code, "");
        var extra = EXTRA_CODES[code];
        if (extra) {
            return t(extra[0], extra[1]);
        }
        return namespace.filesErrorMessage(error);
    };

    namespace.jobsDetailRegion = function (root) {
        return root.querySelector("[data-jobs-detail]");
    };

    namespace.jobsChip = function (text, modifier) {
        var element = document.createElement("span");
        element.className = "integrations-jobs-chip is-" + modifier;
        element.textContent = text;
        return element;
    };

    namespace.jobsDefinition = function (label, value) {
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-def";
        var term = document.createElement("dt");
        term.textContent = label;
        var description = document.createElement("dd");
        if (value && value.nodeType) {
            description.appendChild(value);
        } else {
            description.textContent = value || "—";
        }
        wrap.appendChild(term);
        wrap.appendChild(description);
        return wrap;
    };

    namespace.jobsOpenDetail = function (root, id) {
        var jobs = namespace.jobsState(root);
        if (!jobs || !id) {
            return;
        }
        jobs.selectedId = id;
        jobs.selectionGeneration += 1;
        jobs.auditRequest += 1;
        jobs.detail = null;
        jobs.detailError = "";
        jobs.audit = [];
        jobs.auditStatus = "idle";
        jobs.auditError = "";
        namespace.jobsRenderList(root);
        namespace.jobsLoadDetail(root, id, {});
    };

    namespace.jobsCloseDetail = function (root) {
        var jobs = namespace.jobsState(root);
        var region = namespace.jobsDetailRegion(root);
        if (!jobs) {
            return;
        }
        jobs.selectedId = "";
        jobs.selectionGeneration += 1;
        jobs.auditRequest += 1;
        jobs.detail = null;
        jobs.detailStatus = "idle";
        if (region) {
            region.hidden = true;
            region.innerHTML = "";
        }
        namespace.jobsRenderList(root);
    };

    namespace.jobsLoadDetail = async function (root, id, options) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        var quiet = !!(options && options.quiet);
        jobs.detailRequest += 1;
        var requestId = jobs.detailRequest;
        var previous = jobs.detail && jobs.detail.id === id ? jobs.detail : null;
        if (!quiet) {
            jobs.detailStatus = "loading";
            jobs.detailError = "";
            namespace.jobsRenderDetail(root);
        }
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsUrls.transfer + encodeURIComponent(id)
            );
            if (requestId !== jobs.detailRequest) {
                return;
            }
            var entry = namespace.jobsEntry(payload);
            if (previous && previous.acknowledged) {
                entry.acknowledged = true;
            }
            jobs.detail = entry;
            jobs.detailStatus = "ready";
        } catch (error) {
            if (requestId !== jobs.detailRequest) {
                return;
            }
            jobs.detailStatus = "error";
            jobs.detailError = namespace.jobsErrorMessage(error);
        }
        namespace.jobsRenderDetail(root);
        namespace.jobsRenderList(root);
        if (!quiet && jobs.detailStatus === "ready") {
            namespace.jobsLoadAudit(root);
        }
    };

    /* ---- header, meta, counters ---- */

    function renderCounters(job) {
        var grid = document.createElement("div");
        grid.className = "integrations-jobs-stats";
        [
            ["integrations-jobs-stat-imported", "Imported", job.imported],
            ["integrations-jobs-stat-skipped", "Skipped", job.skipped],
            ["integrations-jobs-stat-failed", "Failed", job.failed],
            ["integrations-jobs-stat-bytes", "Bytes", namespace.filesFormatBytes(job.bytes)]
        ].forEach(function (item) {
            var tile = document.createElement("div");
            tile.className = "integrations-jobs-stat";
            var value = document.createElement("span");
            value.className = "integrations-jobs-stat-value";
            value.textContent = String(item[3]);
            var label = document.createElement("span");
            label.className = "integrations-jobs-stat-label";
            label.textContent = t(item[0], item[1]);
            tile.appendChild(value);
            tile.appendChild(label);
            grid.appendChild(tile);
        });
        return grid;
    }

    function renderProgress(job) {
        var progress = namespace.jobsProgress(job);
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-progress";
        var bar = document.createElement("div");
        bar.className = "integrations-jobs-bar is-static";
        bar.setAttribute("role", "progressbar");
        bar.setAttribute("aria-valuemin", "0");
        if (progress.percent === null) {
            bar.classList.add("is-indeterminate");
            bar.setAttribute("aria-valuetext", t("integrations-jobs-progress-waiting", "Measuring the selection…"));
        } else {
            bar.setAttribute("aria-valuemax", String(progress.total));
            bar.setAttribute("aria-valuenow", String(progress.done));
            bar.setAttribute("aria-valuetext", t(
                "integrations-jobs-progress",
                "{done} of {total}",
                { done: String(progress.done), total: String(progress.total) }
            ));
            var fill = document.createElement("div");
            fill.className = "integrations-jobs-bar-fill";
            fill.style.width = progress.percent + "%";
            bar.appendChild(fill);
        }
        wrap.appendChild(bar);
        var caption = document.createElement("p");
        caption.className = "integrations-jobs-progress-text";
        caption.textContent = progress.total
            ? t("integrations-jobs-progress", "{done} of {total}", {
                done: String(progress.done),
                total: String(progress.total)
            })
            : t("integrations-jobs-progress-waiting", "Measuring the selection…");
        wrap.appendChild(caption);
        return wrap;
    }

    function renderError(job) {
        if (!job.error || !job.error.code) {
            return null;
        }
        var box = document.createElement("div");
        box.className = "integrations-jobs-alert";
        box.setAttribute("role", "alert");
        var heading = document.createElement("p");
        heading.className = "integrations-jobs-alert-title";
        heading.textContent = t("integrations-jobs-error-title", "The job failed");
        box.appendChild(heading);
        var message = document.createElement("p");
        message.className = "integrations-jobs-alert-message";
        message.textContent = namespace.jobsErrorMessage(job.error);
        box.appendChild(message);
        var code = document.createElement("code");
        code.className = "integrations-jobs-code";
        code.textContent = job.error.code;
        box.appendChild(code);
        if (job.error.reconnect) {
            var hint = document.createElement("p");
            hint.className = "integrations-jobs-alert-message";
            hint.textContent = t(
                "integrations-jobs-error-hint",
                "Reconnect the account in Connected, then run the job again."
            );
            box.appendChild(hint);
            var button = document.createElement("button");
            button.type = "button";
            button.className = "integrations-button integrations-button-subtle";
            button.setAttribute("data-action", "jobs-reconnect");
            button.textContent = t("integrations-files-reconnect", "Reconnect");
            box.appendChild(button);
        }
        return box;
    }

    function renderHeader(job) {
        var header = document.createElement("div");
        header.className = "integrations-jobs-detail-header";
        var heading = document.createElement("div");
        var eyebrow = document.createElement("p");
        eyebrow.className = "integrations-eyebrow";
        eyebrow.textContent = namespace.jobsDirectionLabel(job.direction) + " · " +
            namespace.filesProviderLabel(job.provider);
        heading.appendChild(eyebrow);
        var title = document.createElement("h3");
        title.textContent = job.source || job.id;
        heading.appendChild(title);
        header.appendChild(heading);
        var actions = document.createElement("div");
        actions.className = "integrations-jobs-detail-actions";
        actions.appendChild(namespace.jobsChip(namespace.jobsStatusLabel(job.status), job.status));
        var close = document.createElement("button");
        close.type = "button";
        close.className = "integrations-jobs-close";
        close.setAttribute("data-action", "jobs-close-detail");
        close.setAttribute("aria-label", t("action-close", "Close"));
        close.textContent = t("action-close", "Close");
        actions.appendChild(close);
        header.appendChild(actions);
        return header;
    }

    function renderMeta(job) {
        var definitions = document.createElement("dl");
        definitions.className = "integrations-jobs-defs";
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-source", "Source"), job.source));
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-destination", "Destination"), job.destination));
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-created", "Created"), namespace.filesFormatDate(job.createdAt)));
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-updated", "Updated"), namespace.filesFormatDate(job.updatedAt)));
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-duration", "Duration"), namespace.jobsDuration(job)));
        definitions.appendChild(namespace.jobsDefinition(t("integrations-jobs-job-id", "Job"), job.id));
        return definitions;
    }

    namespace.jobsRenderDetail = function (root) {
        var jobs = namespace.jobsState(root);
        var region = namespace.jobsDetailRegion(root);
        if (!jobs || !region) {
            return;
        }
        if (!jobs.selectedId) {
            region.hidden = true;
            region.innerHTML = "";
            return;
        }
        region.hidden = false;
        region.innerHTML = "";
        if (jobs.detailStatus === "loading" && !jobs.detail) {
            var loading = document.createElement("p");
            loading.className = "integrations-jobs-report-empty";
            loading.textContent = t("integrations-jobs-detail-loading", "Loading the job…");
            region.appendChild(loading);
            return;
        }
        if (jobs.detailStatus === "error" && !jobs.detail) {
            var failure = document.createElement("p");
            failure.className = "integrations-jobs-empty is-error";
            failure.setAttribute("role", "alert");
            failure.textContent = jobs.detailError;
            region.appendChild(failure);
            return;
        }
        var job = jobs.detail;
        if (!job) {
            return;
        }
        var panel = document.createElement("div");
        panel.className = "integrations-jobs-detail-panel";
        panel.setAttribute("role", "region");
        panel.setAttribute("aria-label", t("integrations-jobs-detail", "Job detail"));
        panel.tabIndex = -1;
        panel.appendChild(renderHeader(job));
        panel.appendChild(renderMeta(job));
        panel.appendChild(renderCounters(job));
        panel.appendChild(renderProgress(job));
        var error = renderError(job);
        if (error) {
            panel.appendChild(error);
        }
        var conflict = namespace.jobsRenderConflict(job);
        if (conflict) {
            panel.appendChild(conflict);
        }
        panel.appendChild(namespace.jobsRenderReport(job));
        var audit = namespace.jobsRenderAudit(root, job);
        if (audit) {
            panel.appendChild(audit);
        }
        panel.appendChild(namespace.jobsRenderFooter(job));
        region.appendChild(panel);
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
