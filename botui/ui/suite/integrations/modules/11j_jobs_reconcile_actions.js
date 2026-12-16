"use strict";

/* Jobs tab — reconciliation actions (#4118): filter, open one item, return,
   and ask for a fresh destination verification. Inspection never retries,
   never writes and never starts a recovery. */

(function (namespace) {
    function text(value, fallback) {
        return namespace.text(value, fallback);
    }

    /* ---- actions (inspection only: never a retry or a write) ---- */

    namespace.jobsReconcileFilter = function (root, value) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        jobs.reconcileFilter = text(value, "all");
        jobs.reconcileOpen = "";
        namespace.jobsRenderDetail(root);
    };

    namespace.jobsReconcileOpen = function (root, index) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        var position = Number(index);
        if (!Number.isFinite(position) || position < 0) {
            return;
        }
        jobs.reconcileOpen = String(position);
        namespace.jobsRenderDetail(root);
        var detail = root.querySelector("[data-jobs-reconcile-detail]");
        if (detail && typeof detail.focus === "function") {
            detail.focus();
        }
    };

    namespace.jobsReconcileBack = function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs) {
            return;
        }
        var open = jobs.reconcileOpen;
        jobs.reconcileOpen = "";
        namespace.jobsRenderDetail(root);
        var opener = root.querySelector('[data-jobs-reconcile-key="' + open + '"]');
        if (opener && typeof opener.focus === "function") {
            opener.focus();
        }
    };

    namespace.jobsReconcileVerify = async function (root) {
        var jobs = namespace.jobsState(root);
        if (!jobs || jobs.reconcileVerifying) {
            return;
        }
        var recon = namespace.jobsReconciliation(root);
        if (!recon) {
            return;
        }
        jobs.reconcileVerifying = true;
        jobs.reconcileVerification = { status: "loading", scope: recon.scope, at: {} };
        namespace.jobsRenderDetail(root);
        var result = null;
        var verifier = namespace.jobsDestinationVerifier;
        if (typeof verifier === "function") {
            try {
                result = await verifier({
                    scope: recon.scope,
                    job: jobs.detail,
                    rows: recon.rows.filter(function (row) { return row.isLatest; })
                });
            } catch (error) {
                result = { status: "unavailable", error: text(error && error.message, "") };
            }
        }
        jobs.reconcileVerifying = false;
        if (result && result.status === "ready" && result.at && typeof result.at === "object") {
            jobs.reconcileVerification = { status: "ready", scope: recon.scope, at: result.at };
        } else {
            jobs.reconcileVerification = { status: "unavailable", scope: recon.scope, at: {} };
        }
        jobs.reconcile = null;
        jobs.reconcileSignature = "";
        namespace.jobsAudit("reconcile_verify", {
            job: jobs.detail && jobs.detail.id,
            status: jobs.reconcileVerification.status,
            verified: Object.keys(jobs.reconcileVerification.at).length
        });
        namespace.jobsRenderDetail(root);
    };


})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
