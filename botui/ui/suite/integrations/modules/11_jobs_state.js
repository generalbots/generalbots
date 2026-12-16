"use strict";

/* Jobs tab — one-way bridge jobs (#3145).
   State, endpoint builders and normalisers for the transfer surface.
   The job row lives in `botdrive/external/transfer_store.rs`; list and poll are
   in `botdrive/external/routes_transfers.rs`, and #3145 added schedule,
   pause/resume/cancel, dead-letter and audit in
   `botdrive/external/routes_transfer_jobs.rs`. A control is only rendered when
   its route exists. */

(function (namespace) {
    namespace.jobsUrls = {
        transfers: "/api/external-drives/transfers",
        transfer: "/api/external-drives/transfers/",
        deadLetter: "/api/external-drives/transfers/dead-letter",
        gdriveImport: "/api/external-drives/gdrive/import",
        gdriveExport: "/api/external-drives/gdrive/export",
        onedriveImport: "/api/external-drives/onedrive/import",
        onedriveExport: "/api/external-drives/onedrive/export",
        sharepointImport: "/api/external-drives/sharepoint/import",
        sharepointExport: "/api/external-drives/sharepoint/export",
        sharepointSites: "/api/external-drives/sharepoint/sites",
        sharepointLists: "/api/external-drives/sharepoint/lists",
        sharepointColumns: "/api/external-drives/sharepoint/columns",
        gdriveBrowse: "/api/external-drives/gdrive/browse",
        onedriveBrowse: "/api/external-drives/onedrive/browse",
        bucket: "/api/files/bucket",
        buckets: "/api/files/buckets"
    };

    /* The list route clamps its limit to 100; 50 keeps the first paint small and
       still covers a working day of jobs. */
    namespace.jobsPageLimit = 50;
    namespace.jobsPollInterval = 2500;
    namespace.jobsPollAttempts = 120;
    namespace.jobsReportCap = 200;

    namespace.jobsInit = function (state) {
        if (state.jobs) {
            return state.jobs;
        }
        state.jobs = {
            installed: false,
            status: "idle",
            error: "",
            errorCode: "",
            items: [],
            loadedAt: "",
            filterDirection: "all",
            filterStatus: "all",
            query: "",
            selectedId: "",
            detail: null,
            detailStatus: "idle",
            detailError: "",
            detailRequest: 0,
            selectionGeneration: 0,
            listRequest: 0,
            pollTimer: 0,
            pollAttempts: 0,
            pollRunning: false,
            actionBusy: false,
            notice: "",
            noticeError: false,
            deadLetterOnly: false,
            audit: [],
            auditStatus: "idle",
            auditError: "",
            auditRequest: 0,
            form: null,
            /* #4118 — reconciliation across the original sync and every
               recovery attempt. Kept separate from `audit` on purpose: the
               audit trail is one job, this view spans attempts. */
            reconcile: null,
            reconcileSignature: "",
            reconcileScope: "",
            reconcileFilter: "all",
            reconcileOpen: "",
            reconcileVerification: null,
            reconcileVerifying: false
        };
        return state.jobs;
    };

    namespace.jobsState = function (root) {
        var state = namespace.getState(root);
        return state ? namespace.jobsInit(state) : null;
    };

    /* ---- transport: the typed body is what the view needs ---- */

    namespace.jobsFetch = function (url, options) {
        return namespace.filesFetch(url, options);
    };

    namespace.jobsT = function (key, fallback, params) {
        return namespace.filesT(key, fallback, params);
    };

    /* ---- normalisation ---- */

    namespace.jobsEntry = function (raw) {
        var job = raw && typeof raw === "object" ? raw : {};
        var error = job.error && typeof job.error === "object" ? job.error : null;
        var conflict = job.conflict && typeof job.conflict === "object" ? job.conflict : null;
        return {
            id: namespace.text(job.job_id, ""),
            provider: namespace.text(job.provider, ""),
            direction: namespace.text(job.direction, "import"),
            accountId: namespace.text(job.account_id || job.accountId, ""),
            status: namespace.text(job.status, "running"),
            source: namespace.text(job.source, ""),
            destination: namespace.text(job.destination, ""),
            total: Number(job.total_items) || 0,
            processed: Number(job.processed_items) || 0,
            imported: Number(job.imported_items) || 0,
            skipped: Number(job.skipped_items) || 0,
            failed: Number(job.failed_items) || 0,
            bytes: Number(job.bytes) || 0,
            error: error ? {
                code: namespace.text(error.code, ""),
                message: namespace.text(error.message, ""),
                reconnect: error.reconnect === true
            } : null,
            conflict: conflict ? namespace.jobsConflict(conflict) : null,
            report: Array.isArray(job.report) ? job.report.map(namespace.jobsReportEntry) : [],
            schedule: namespace.text(job.schedule, ""),
            nextRunAt: namespace.text(job.next_run_at, ""),
            pausedReason: namespace.text(job.paused_reason, ""),
            attempts: Number(job.attempts) || 0,
            maxAttempts: Number(job.max_attempts) || 3,
            deadLetter: job.dead_letter === true,
            lastRunAt: namespace.text(job.last_run_at, ""),
            createdAt: namespace.text(job.created_at, ""),
            updatedAt: namespace.text(job.updated_at, ""),
            acknowledged: false
        };
    };

    namespace.jobsConflict = function (raw) {
        var conflict = raw && typeof raw === "object" ? raw : {};
        return {
            remoteId: namespace.text(conflict.remote_id, ""),
            name: namespace.text(conflict.name, ""),
            localVersion: namespace.text(conflict.local_version, ""),
            remoteVersion: namespace.text(conflict.remote_version, ""),
            policy: namespace.text(conflict.policy, "")
        };
    };

    namespace.jobsReportEntry = function (raw) {
        var entry = raw && typeof raw === "object" ? raw : {};
        var bytes = Number(entry.bytes);
        return {
            item: namespace.text(entry.name || entry.remote_id || entry.item, ""),
            remoteId: namespace.text(entry.remote_id || entry.remoteId, ""),
            status: namespace.text(entry.status, ""),
            detail: namespace.text(entry.reason || entry.detail, ""),
            remoteVersion: namespace.text(entry.remote_version || entry.replaced_version, ""),
            link: namespace.safeUrl(entry.web_view_link || ""),
            bytes: Number.isFinite(bytes) && bytes > 0 ? bytes : 0
        };
    };

    namespace.jobsNormalizeList = function (payload) {
        var transfers = payload && Array.isArray(payload.transfers) ? payload.transfers : [];
        return transfers.map(namespace.jobsEntry).filter(function (job) {
            return !!job.id;
        });
    };

    /* ---- presentation helpers ---- */

    namespace.jobsRunning = function (job) {
        return !!job && (job.status === "running" || job.status === "queued");
    };

    namespace.jobsStatusLabel = function (status) {
        var map = {
            running: ["integrations-jobs-status-running", "Running"],
            queued: ["integrations-jobs-status-running", "Running"],
            scheduled: ["integrations-jobs-status-scheduled", "Scheduled"],
            paused: ["integrations-jobs-status-paused", "Paused"],
            cancelled: ["integrations-jobs-status-cancelled", "Cancelled"],
            completed: ["integrations-jobs-status-completed", "Completed"],
            partial: ["integrations-jobs-status-partial", "Completed with failures"],
            conflict: ["integrations-jobs-status-conflict", "Conflict"],
            failed: ["integrations-jobs-status-failed", "Failed"]
        };
        var entry = map[status];
        return entry ? namespace.jobsT(entry[0], entry[1]) : namespace.titleCase(status, "");
    };

    namespace.jobsControlUrl = function (id, action) {
        return namespace.jobsUrls.transfer + encodeURIComponent(id) + "/" + action;
    };

    namespace.jobsEntryStatusLabel = function (status) {
        var map = {
            imported: ["integrations-jobs-entry-imported", "Imported"],
            skipped: ["integrations-jobs-entry-skipped", "Skipped"],
            failed: ["integrations-jobs-entry-failed", "Failed"],
            conflict: ["integrations-jobs-entry-conflict", "Conflict"],
            planned: ["integrations-jobs-entry-planned", "Planned (dry run)"],
            created: ["integrations-jobs-entry-created", "Created"],
            updated: ["integrations-jobs-entry-updated", "Updated"]
        };
        var entry = map[status];
        return entry ? namespace.jobsT(entry[0], entry[1]) : namespace.titleCase(status, "");
    };

    namespace.jobsDirectionLabel = function (direction) {
        return direction === "export"
            ? namespace.jobsT("integrations-jobs-direction-export-one", "Export")
            : namespace.jobsT("integrations-jobs-direction-import-one", "Import");
    };

    namespace.jobsProgress = function (job) {
        var total = job && job.total > 0 ? job.total : 0;
        var done = job ? job.processed : 0;
        if (!total) {
            return { done: done, total: 0, percent: null };
        }
        return {
            done: Math.min(done, total),
            total: total,
            percent: Math.max(0, Math.min(100, Math.round((done / total) * 100)))
        };
    };

    namespace.jobsDuration = function (job) {
        if (!job || !job.createdAt || !job.updatedAt) {
            return "";
        }
        var start = new Date(job.createdAt).getTime();
        var end = new Date(job.updatedAt).getTime();
        if (!Number.isFinite(start) || !Number.isFinite(end) || end < start) {
            return "";
        }
        var seconds = Math.max(0, Math.round((end - start) / 1000));
        if (seconds < 60) {
            return seconds + "s";
        }
        var minutes = Math.floor(seconds / 60);
        if (minutes < 60) {
            return minutes + "m " + (seconds % 60) + "s";
        }
        return Math.floor(minutes / 60) + "h " + (minutes % 60) + "m";
    };

    namespace.jobsVisible = function (state) {
        var jobs = state && state.jobs ? state.jobs : null;
        if (!jobs) {
            return [];
        }
        var query = (jobs.query || "").toLowerCase();
        return jobs.items.filter(function (job) {
            if (jobs.filterDirection !== "all" && job.direction !== jobs.filterDirection) {
                return false;
            }
            if (jobs.filterStatus !== "all" && job.status !== jobs.filterStatus) {
                return false;
            }
            if (!query) {
                return true;
            }
            var haystack = [job.provider, job.source, job.destination, job.id, job.status]
                .join(" ").toLowerCase();
            return haystack.indexOf(query) !== -1;
        });
    };

    namespace.jobsFind = function (state, id) {
        var jobs = state && state.jobs ? state.jobs : null;
        if (!jobs || !id) {
            return null;
        }
        for (var index = 0; index < jobs.items.length; index += 1) {
            if (jobs.items[index].id === id) {
                return jobs.items[index];
            }
        }
        return jobs.detail && jobs.detail.id === id ? jobs.detail : null;
    };

    /* ---- derived request bodies (never a guessed endpoint) ---- */

    namespace.jobsSplitDestination = function (value) {
        var text = namespace.text(value, "").replace(/^\/+/, "").replace(/\/+$/, "");
        var slash = text.indexOf("/");
        if (slash === -1) {
            return { bucket: text, prefix: "" };
        }
        return { bucket: text.substring(0, slash), prefix: text.substring(slash + 1) };
    };

    namespace.jobsProviderImportUrl = function (provider) {
        if (provider === "gdrive") {
            return namespace.jobsUrls.gdriveImport;
        }
        if (provider === "onedrive") {
            return namespace.jobsUrls.onedriveImport;
        }
        return "";
    };

    namespace.jobsProviderExportUrl = function (provider) {
        if (provider === "gdrive") {
            return namespace.jobsUrls.gdriveExport;
        }
        if (provider === "onedrive") {
            return namespace.jobsUrls.onedriveExport;
        }
        if (provider === "sharepoint") {
            return namespace.jobsUrls.sharepointExport;
        }
        return "";
    };

    /* A repeated import is safe: the job ledger is unique on
       (branch, provider, remote id, bucket), so the runner reports duplicates
       as skipped instead of writing a second object
       (`transfer_store.rs:46-58`). The provider export route always creates a
       new remote file, so only a conflict replacement may repeat it. */
    namespace.jobsRerunBody = function (job) {
        if (!job || job.direction !== "import") {
            return null;
        }
        if (job.provider !== "gdrive" && job.provider !== "onedrive") {
            return null;
        }
        var destination = namespace.jobsSplitDestination(job.destination);
        if (!destination.bucket) {
            return null;
        }
        return {
            remote_id: job.source,
            destination_bucket: destination.bucket,
            destination_prefix: destination.prefix
        };
    };

    namespace.jobsConflictReplacement = function (job) {
        if (!job || !job.conflict || job.direction !== "export") {
            return null;
        }
        if (job.provider !== "gdrive" && job.provider !== "onedrive") {
            return null;
        }
        var conflict = job.conflict;
        if (!conflict.remoteId || !conflict.remoteVersion) {
            return null;
        }
        var source = namespace.jobsSplitDestination(job.source);
        if (!source.bucket || !source.prefix) {
            return null;
        }
        return {
            bucket: source.bucket,
            key: source.prefix,
            folder_id: job.destination === "root" ? "" : job.destination,
            replace_remote_id: conflict.remoteId,
            expected_version: conflict.remoteVersion,
            name: conflict.name,
            conflict: "overwrite"
        };
    };

    /* Audit (#3145 criterion 8): no audit endpoint exists, so the browser emits
       one structured line with ids, counts and codes — never a name or content. */
    namespace.jobsAudit = function (action, fields) {
        var payload = { action: "integrations.jobs." + action };
        Object.keys(fields || {}).forEach(function (key) {
            var value = fields[key];
            if (value === undefined || value === null || value === "") {
                return;
            }
            payload[key] = value;
        });
        try {
            console.info("[integrations][audit]", JSON.stringify(payload));
        } catch (ignore) { /* console unavailable */ }
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
