"use strict";

/* Jobs tab — list, counters and live polling (#3145).
   The list route only takes `limit` (routes_transfers.rs:244-257), so direction,
   status and text filters are applied to the page already loaded; the view says
   so instead of implying a server-side search. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function listRegion(root) {
        return root.querySelector("[data-jobs-list]");
    }

    function statusRegion(root) {
        return root.querySelector("[data-jobs-status]");
    }

    function setStatus(root, message, isError) {
        var region = statusRegion(root);
        if (!region) {
            return;
        }
        region.textContent = message;
        region.className = "integrations-result-status" + (isError ? " is-error" : "");
    }

    namespace.jobsLoadList = async function (root) {
        var state = namespace.getState(root);
        var jobs = namespace.jobsState(root);
        if (!state || !jobs) {
            return;
        }
        jobs.listRequest += 1;
        var requestId = jobs.listRequest;
        if (jobs.status !== "ready") {
            jobs.status = "loading";
            setStatus(root, t("integrations-jobs-loading", "Loading jobs…"), false);
        }
        try {
            var listUrl = jobs.deadLetterOnly
                ? namespace.jobsUrls.deadLetter
                : namespace.jobsUrls.transfers;
            var payload = await namespace.jobsFetch(
                namespace.filesQuery(listUrl, { limit: namespace.jobsPageLimit })
            );
            if (requestId !== jobs.listRequest) {
                return;
            }
            jobs.items = namespace.jobsNormalizeList(payload);
            jobs.status = "ready";
            jobs.error = "";
            jobs.errorCode = "";
            jobs.loadedAt = new Date().toISOString();
        } catch (error) {
            if (requestId !== jobs.listRequest) {
                return;
            }
            jobs.status = "error";
            jobs.errorCode = namespace.text(error && error.code, "");
            jobs.error = namespace.filesErrorMessage(error) ||
                t("integrations-jobs-error", "The transfer jobs could not be listed.");
            namespace.jobsAudit("list_error", {
                code: jobs.errorCode,
                status: Number(error && error.status) || 0
            });
        }
        var region = listRegion(root);
        if (region) {
            region.setAttribute("aria-busy", "false");
        }
        namespace.jobsRenderList(root);
        if (jobs.status === "ready" && namespace.jobsHasRunning(jobs)) {
            namespace.jobsStartPoll(root);
        }
    };

    namespace.jobsHasRunning = function (jobs) {
        return jobs.items.some(function (job) {
            return namespace.jobsRunning(job);
        });
    };

    /* ---- rendering ---- */

    function chip(text, modifier) {
        var element = document.createElement("span");
        element.className = "integrations-jobs-chip is-" + modifier;
        element.textContent = text;
        return element;
    }

    function pathLine(job) {
        var line = document.createElement("span");
        line.className = "integrations-jobs-row-path";
        var source = document.createElement("span");
        source.className = "integrations-jobs-row-source";
        source.textContent = job.source || "—";
        line.appendChild(source);
        var arrow = document.createElement("span");
        arrow.className = "integrations-jobs-row-arrow";
        arrow.setAttribute("aria-hidden", "true");
        arrow.textContent = "→";
        line.appendChild(arrow);
        var destination = document.createElement("span");
        destination.className = "integrations-jobs-row-destination";
        destination.textContent = job.destination || "—";
        line.appendChild(destination);
        return line;
    }

    function progressBar(job) {
        var progress = namespace.jobsProgress(job);
        var bar = document.createElement("span");
        bar.className = "integrations-jobs-bar";
        bar.setAttribute("role", "progressbar");
        bar.setAttribute("aria-valuemin", "0");
        if (progress.percent === null) {
            bar.setAttribute("aria-valuetext", t("integrations-jobs-progress-waiting", "Measuring the selection…"));
            bar.classList.add("is-indeterminate");
        } else {
            bar.setAttribute("aria-valuemax", String(progress.total));
            bar.setAttribute("aria-valuenow", String(progress.done));
            bar.setAttribute("aria-valuetext", t(
                "integrations-jobs-progress",
                "{done} of {total}",
                { done: String(progress.done), total: String(progress.total) }
            ));
            var fill = document.createElement("span");
            fill.className = "integrations-jobs-bar-fill";
            fill.style.width = progress.percent + "%";
            bar.appendChild(fill);
        }
        return bar;
    }

    function row(root, job) {
        var jobs = namespace.jobsState(root);
        var button = document.createElement("button");
        button.type = "button";
        button.className = "integrations-jobs-row is-" + job.status + " is-" + job.direction;
        button.setAttribute("data-jobs-open", job.id);
        button.setAttribute("aria-expanded", String(jobs && jobs.selectedId === job.id));

        var main = document.createElement("span");
        main.className = "integrations-jobs-row-main";
        var top = document.createElement("span");
        top.className = "integrations-jobs-row-top";
        top.appendChild(chip(namespace.jobsDirectionLabel(job.direction), job.direction));
        var provider = document.createElement("span");
        provider.className = "integrations-jobs-row-provider";
        provider.textContent = namespace.filesProviderLabel(job.provider);
        top.appendChild(provider);
        top.appendChild(pathLine(job));
        main.appendChild(top);

        var counters = document.createElement("span");
        counters.className = "integrations-jobs-row-counters";
        counters.textContent = t(
            "integrations-jobs-counters",
            "{imported} imported · {skipped} skipped · {failed} failed",
            {
                imported: String(job.imported),
                skipped: String(job.skipped),
                failed: String(job.failed)
            }
        );
        main.appendChild(counters);
        if (namespace.jobsRunning(job)) {
            main.appendChild(progressBar(job));
        }
        button.appendChild(main);

        var side = document.createElement("span");
        side.className = "integrations-jobs-row-side";
        side.appendChild(chip(namespace.jobsStatusLabel(job.status), job.status));
        var time = document.createElement("span");
        time.className = "integrations-jobs-row-time";
        time.textContent = namespace.filesFormatDate(job.updatedAt || job.createdAt);
        side.appendChild(time);
        button.appendChild(side);
        return button;
    }

    namespace.jobsRenderList = function (root) {
        var jobs = namespace.jobsState(root);
        var region = listRegion(root);
        if (!jobs || !region) {
            return;
        }
        region.innerHTML = "";
        if (jobs.status === "loading" || jobs.status === "idle") {
            region.setAttribute("aria-busy", "true");
            return;
        }
        region.setAttribute("aria-busy", "false");
        if (jobs.status === "error") {
            /* One announcement only: the status region already carries the typed
               message with role="status"; a second role="alert" paragraph would
               repeat it twice for a screen reader. */
            setStatus(root, jobs.error, true);
            return;
        }
        var visible = namespace.jobsVisible(namespace.getState(root));
        if (!visible.length) {
            var empty = document.createElement("p");
            empty.className = "integrations-jobs-empty";
            empty.textContent = jobs.items.length
                ? t("integrations-jobs-empty-filter", "No job matches this filter.")
                : t("integrations-jobs-empty", "No transfer job yet. Import files in the Files tab or start one here.");
            region.appendChild(empty);
            setStatus(root, t("integrations-jobs-count", "{count} jobs", {
                count: String(jobs.items.length)
            }), false);
            return;
        }
        visible.forEach(function (job) {
            region.appendChild(row(root, job));
        });
        setStatus(root, t("integrations-jobs-count", "{count} jobs", {
            count: String(visible.length)
        }), false);
    };

    namespace.jobsRenderNotice = function (root) {
        var jobs = namespace.jobsState(root);
        var region = root.querySelector("[data-jobs-notice]");
        if (!jobs || !region) {
            return;
        }
        region.textContent = jobs.notice || "";
        region.hidden = !jobs.notice;
        region.className = "integrations-jobs-notice" + (jobs.noticeError ? " is-error" : "");
        region.setAttribute("aria-live", "polite");
    };

    /* ---- polling: one timer, only while a listed job is still running ---- */

    namespace.jobsStopPoll = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs || !jobs.pollTimer) {
            return;
        }
        window.clearTimeout(jobs.pollTimer);
        jobs.pollTimer = 0;
        jobs.pollRunning = false;
    };

    namespace.jobsStartPoll = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs || jobs.pollTimer) {
            return;
        }
        jobs.pollAttempts = 0;
        jobs.pollTimer = window.setTimeout(function () {
            jobs.pollTimer = 0;
            namespace.jobsPollTick(root);
        }, namespace.jobsPollInterval);
    };

    namespace.jobsPollTick = async function (root) {
        var state = namespace.getState(root);
        var jobs = namespace.jobsState(root);
        if (!state || !jobs || state.activeTab !== "jobs") {
            namespace.jobsStopPoll(root);
            return;
        }
        jobs.pollAttempts += 1;
        if (jobs.pollAttempts > namespace.jobsPollAttempts) {
            namespace.jobsStopPoll(root);
            return;
        }
        await namespace.jobsLoadList(root);
        if (jobs.selectedId) {
            await namespace.jobsLoadDetail(root, jobs.selectedId, { quiet: true });
        }
        if (namespace.jobsHasRunning(jobs)) {
            jobs.pollTimer = window.setTimeout(function () {
                jobs.pollTimer = 0;
                namespace.jobsPollTick(root);
            }, namespace.jobsPollInterval);
        } else {
            jobs.pollRunning = false;
        }
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
