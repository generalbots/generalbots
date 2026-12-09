"use strict";

/* Jobs tab — activation and the actions the job detail offers (#3145).

   Only routes that exist are called:
   * `POST /api/external-drives/{gdrive,onedrive}/import` for a repeated import
     (`routes_transfers.rs:68`, `routes_onedrive.rs:202`);
   * `POST /api/external-drives/{gdrive,onedrive}/export` for a conflict
     replacement (`routes_transfers.rs:162`, `routes_onedrive.rs:279`).

   There is no rerun, pause, cancel or schedule endpoint, so no button claims
   one. A conflict is resolved by a new export pinned to the version the job
   saw, never by a merge. */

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
            confirmed = window.confirm(t(
                "integrations-jobs-conflict-confirm",
                "Replace the provider copy with the GB copy? The provider version must still be the one shown."
            ));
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
