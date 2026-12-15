"use strict";

/* Jobs tab — activation and the actions the job detail offers (#3145).

   The provider job creators remain
   `POST /api/external-drives/{gdrive,onedrive}/import|export`, and #3145 added
   the controls: `POST .../transfers/:id/{pause,resume,cancel,retry,audit}` and
   `GET .../transfers/dead-letter` (`routes_transfer_jobs.rs`). */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function setNotice(root, message, isError) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.notice = message || "";
        jobs.noticeError = isError === true;
        namespace.jobsRenderNotice(root);
    }

    function setBusy(root, busy) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.actionBusy = busy;
        namespace.jobsRenderDetail(root);
    }

    namespace.jobsActivate = async function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        namespace.installJobsEvents(root);
        if (jobs.status === "idle" || jobs.status === "error") {
            await namespace.fetchContext(root);
            await namespace.jobsLoadList(root);
        } else if (namespace.jobsHasRunning(jobs)) {
            namespace.jobsStartPoll(root);
        }
        var deepLinkId = namespace.jobsDeepLinkId();
        if (deepLinkId) {
            namespace.jobsOpenDetail(root, deepLinkId);
        }
    };

    namespace.jobsDeepLinkId = function () {
        try {
            var params = new URLSearchParams(window.location.search || "");
            var id = namespace.text(params.get("job"), "");
            return /^[0-9a-f-]{36}$/i.test(id) ? id : "";
        } catch (error) {
            return "";
        }
    };

    namespace.jobsRefresh = async function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        setNotice(root, "", false);
        await namespace.jobsLoadList(root);
        if (jobs.selectedId) {
            await namespace.jobsLoadDetail(root, jobs.selectedId, {});
        }
    };

    /* A repeated import is idempotent: the ledger key is
       (branch, provider, remote id, bucket), so already-imported items are
       reported as skipped instead of written twice (`transfer_store.rs:46-58`). */
    namespace.jobsRerun = async function (root) {
        var jobs = namespace.jobsState(root);
        var job = jobs && jobs.detail ? jobs.detail : null;
        var body = namespace.jobsRerunBody(job);
        if (!jobs || !job || !body || jobs.actionBusy) {
            return;
        }
        setBusy(root, true);
        setNotice(root, t("integrations-jobs-rerun-running", "Starting…"), false);
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsProviderImportUrl(job.provider),
                { method: "POST", body: body }
            );
            var id = namespace.text(payload.job_id, "");
            namespace.jobsAudit("rerun", {
                provider: job.provider,
                job: job.id,
                new_job: id,
                destination: body.destination_bucket
            });
            setNotice(root, t("integrations-jobs-notice-created", "Job started: {id}", { id: id || "—" }), false);
            await namespace.jobsLoadList(root);
            setBusy(root, false);
            if (id) {
                namespace.jobsOpenDetail(root, id);
            }
        } catch (error) {
            namespace.jobsAudit("rerun_error", {
                provider: job.provider,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
            setBusy(root, false);
            setNotice(root, namespace.jobsErrorMessage(error), true);
        }
    };

    /* The replacement is a fresh export whose `expected_version` is the version
       the provider had when the conflict was recorded, so a further change
       raises a new conflict instead of overwriting it
       (`gdrive_export.rs:191-214`, `transfer_rules.rs`). */
    namespace.jobsReplaceConflict = async function (root) {
        var jobs = namespace.jobsState(root);
        var job = jobs && jobs.detail ? jobs.detail : null;
        var body = namespace.jobsConflictReplacement(job);
        if (!jobs || !job || !body || jobs.actionBusy) {
            return;
        }
        var confirmed = false;
        try {
            var question = t(
                "integrations-jobs-conflict-confirm",
                "Replace the provider copy with the GB copy? The provider version must still be the one shown."
            );
            confirmed = (window.GBModal && typeof window.GBModal.confirm === "function")
                ? await window.GBModal.confirm(question, { destructive: true })
                : false;
        } catch (error) {
            confirmed = false;
        }
        if (!confirmed) {
            return;
        }
        setBusy(root, true);
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsProviderExportUrl(job.provider),
                { method: "POST", body: body }
            );
            var id = namespace.text(payload.job_id, "");
            namespace.jobsAudit("conflict_replace", {
                provider: job.provider,
                job: job.id,
                new_job: id
            });
            setNotice(root, t("integrations-jobs-conflict-replaced", "A new export job was started to replace the provider copy."), false);
            await namespace.jobsLoadList(root);
            setBusy(root, false);
            if (id) {
                namespace.jobsOpenDetail(root, id);
            }
        } catch (error) {
            namespace.jobsAudit("conflict_replace_error", {
                provider: job.provider,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
            setBusy(root, false);
            setNotice(root, namespace.jobsErrorMessage(error), true);
        }
    };

    /* Nothing is written: the provider copy stays and the conflict is folded
       away for this view only. */
    namespace.jobsKeepConflict = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs || !jobs.detail) {
            return;
        }
        jobs.detail.acknowledged = true;
        namespace.jobsRenderDetail(root);
        setNotice(root, t(
            "integrations-jobs-conflict-kept",
            "The provider copy was kept. Nothing was written."
        ), false);
        namespace.jobsAudit("conflict_keep", { job: jobs.detail.id, provider: jobs.detail.provider });
    };

    /* Pause/resume/cancel/retry are real #3145 routes
       (`routes_transfer_jobs.rs`). The button is rendered only for a status
       the route accepts. */
    namespace.jobsControl = async function (root, action) {
        var jobs = namespace.jobsState(root);
        var job = jobs && jobs.detail ? jobs.detail : null;
        if (!jobs || !job || jobs.actionBusy) {
            return;
        }
        var originId = job.id;
        var originSelection = jobs.selectionGeneration;
        var stillSelected = function () {
            return jobs.selectedId === originId && jobs.selectionGeneration === originSelection &&
                jobs.detail && jobs.detail.id === originId;
        };
        setBusy(root, true);
        setNotice(root, t("integrations-jobs-control-running", "Updating the job…"), false);
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsControlUrl(job.id, action),
                { method: "POST" }
            );
            var updated = namespace.jobsEntry(payload);
            var listEntry = jobs.items.find(function (item) { return item.id === originId; });
            if (listEntry) {
                listEntry.status = updated.status;
                listEntry.progress = updated.progress;
                listEntry.updatedAt = updated.updatedAt;
            }
            if (stillSelected()) jobs.detail = updated;
            namespace.jobsAudit("control_" + action, {
                job: originId,
                provider: job.provider,
                status: updated.status
            });
            setNotice(root, t("integrations-jobs-control-ok", "Job {job} is now {status}.", {
                job: originId,
                status: namespace.jobsStatusLabel(updated.status)
            }), false);
            setBusy(root, false);
            await namespace.jobsLoadList(root);
            if (stillSelected()) namespace.jobsLoadDetail(root, originId, { quiet: true });
        } catch (error) {
            namespace.jobsAudit("control_error", {
                job: job.id,
                action: action,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
            setBusy(root, false);
            setNotice(root, namespace.jobsErrorMessage(error), true);
        }
    };

    namespace.jobsSchedule = async function (root) {
        var jobs = namespace.jobsState(root);
        var job = jobs && jobs.detail ? jobs.detail : null;
        if (!jobs || !job || jobs.actionBusy) {
            return;
        }
        var value = "";
        try {
            var question = t("integrations-jobs-schedule-prompt", "cron: minute hour day month weekday, every:minutes or once:RFC3339");
            value = (window.GBModal && typeof window.GBModal.prompt === "function")
                ? await window.GBModal.prompt(question, job.schedule || "every:1440")
                : null;
            value = value || "";
        } catch (ignore) {
            value = "";
        }
        value = value.trim();
        if (!value) {
            return;
        }
        setBusy(root, true);
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsControlUrl(job.id, "schedule"),
                { method: "POST", body: { schedule: value } }
            );
            var updated = namespace.jobsEntry(payload);
            jobs.detail = updated;
            namespace.jobsAudit("scheduled", { job: job.id, schedule: value, next_run_at: updated.nextRunAt });
            setNotice(root, t("integrations-jobs-scheduled-ok", "The job is scheduled."), false);
            setBusy(root, false);
            await namespace.jobsLoadList(root);
            namespace.jobsLoadDetail(root, job.id, { quiet: true });
        } catch (error) {
            namespace.jobsAudit("schedule_error", {
                job: job.id,
                code: namespace.text(error && error.code, ""),
                status: Number(error && error.status) || 0
            });
            setBusy(root, false);
            setNotice(root, namespace.jobsErrorMessage(error), true);
        }
    };

    namespace.jobsToggleDeadLetter = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.deadLetterOnly = !jobs.deadLetterOnly;
        jobs.selectedId = "";
        jobs.detail = null;
        namespace.jobsRenderDetail(root);
        namespace.jobsLoadList(root);
    };

    namespace.jobsLoadAudit = async function (root) {
        var jobs = namespace.jobsState(root);
        var job = jobs && jobs.detail ? jobs.detail : null;
        if (!jobs || !job) {
            return;
        }
        var id = job.id;
        var requestId = ++jobs.auditRequest;
        var selectionGeneration = jobs.selectionGeneration;
        var isCurrent = function () {
            return requestId === jobs.auditRequest && jobs.selectedId === id &&
                jobs.detail && jobs.detail.id === id && jobs.selectionGeneration === selectionGeneration;
        };
        jobs.auditStatus = "loading";
        jobs.auditError = "";
        namespace.jobsRenderDetail(root);
        try {
            var payload = await namespace.jobsFetch(
                namespace.jobsControlUrl(id, "audit")
            );
            if (!isCurrent()) return;
            jobs.audit = Array.isArray(payload.events) ? payload.events : [];
            jobs.auditStatus = "ready";
        } catch (error) {
            if (!isCurrent()) return;
            jobs.audit = [];
            jobs.auditStatus = "error";
            jobs.auditError = namespace.jobsErrorMessage(error);
        }
        if (isCurrent()) namespace.jobsRenderDetail(root);
    };

    namespace.jobsOpenFiles = function (root) {
        namespace.setTab(root, "files", true);
    };

    namespace.jobsReconnect = function (root) {
        namespace.setTab(root, "connected", true);
        namespace.announce(root, t(
            "integrations-jobs-reconnect-hint",
            "Reconnect the account in Connected, then run the job again."
        ));
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
