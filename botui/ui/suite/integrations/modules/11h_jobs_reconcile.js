"use strict";

/* Jobs tab — reconcile a recovery attempt with the original sync (#4118).

   A retry replays the same job (`routes_transfer_jobs.rs:264`), while "Run
   again" starts a new import job (`11d_jobs_actions.js`). This module joins
   every job that shares one bridge scope (provider, account, direction,
   source and destination) and collapses their per-item reports by stable
   item identity plus revision.

   The known outcome across attempts is deliberately separate from a fresh
   destination verification: the view never writes, never retries and never
   starts a recovery while it is being inspected. A verification service that
   is missing or fails leaves the imported rows "unverified" instead of
   pretending they were observed.

   `jobsReconcilePages` accepts every page a caller fetched, so the totals do
   not depend on the visible list or report cap. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function text(value, fallback) {
        return namespace.text(value, fallback);
    }

    var OUTCOMES = {
        imported: "imported",
        created: "imported",
        updated: "imported",
        skipped: "skipped",
        failed: "failed",
        conflict: "conflict",
        planned: "planned"
    };

    /* Unknown report statuses stay unresolved: an unrecognised entry is not
       evidence that an item arrived. */
    namespace.jobsOutcome = function (status) {
        return OUTCOMES[text(status, "").toLowerCase()] || "failed";
    };

    /* The original job scope. The account joins the key so two accounts on the
       same provider never share one history even when the source label is
       identical. */
    namespace.jobsScopeKey = function (job, fallbackAccount) {
        if (!job) {
            return "";
        }
        var account = text(job.accountId, "") || text(fallbackAccount, "");
        return [
            text(job.provider, ""),
            text(job.direction, "import"),
            account,
            text(job.source, ""),
            text(job.destination, "")
        ].join("|");
    };

    function sortAttempts(attempts) {
        return attempts.map(function (job, index) {
            return { job: job, index: index };
        }).sort(function (left, right) {
            var a = text(left.job.createdAt || left.job.updatedAt, "");
            var b = text(right.job.createdAt || right.job.updatedAt, "");
            if (a && b && a !== b) {
                return a < b ? -1 : 1;
            }
            if (a && !b) {
                return 1;
            }
            if (!a && b) {
                return -1;
            }
            /* The list arrives newest first; no timestamp means "older last". */
            return right.index - left.index;
        }).map(function (entry) {
            return entry.job;
        });
    }

    namespace.jobsAttempts = function (jobs, job) {
        if (!jobs || !job || !job.id) {
            return [];
        }
        var scope = namespace.jobsScopeKey(job);
        var seen = {};
        var found = [];
        var pool = [job];
        if (jobs.detail) {
            pool.unshift(jobs.detail);
        }
        if (Array.isArray(jobs.items)) {
            pool = pool.concat(jobs.items);
        }
        pool.forEach(function (candidate) {
            if (!candidate || !candidate.id || seen[candidate.id]) {
                return;
            }
            if (namespace.jobsScopeKey(candidate, job.accountId) !== scope) {
                return;
            }
            seen[candidate.id] = true;
            found.push(candidate);
        });
        return sortAttempts(found);
    };

    function applyVerification(row, verification) {
        var at = verification && verification.at ? verification.at : null;
        if (verification && verification.status === "ready" && at &&
            Object.prototype.hasOwnProperty.call(at, row.identity)) {
            return { verification: "verified", verifiedAt: text(at[row.identity], "") };
        }
        if (verification && verification.status === "unavailable") {
            return { verification: "unavailable", verifiedAt: "" };
        }
        return { verification: "unverified", verifiedAt: "" };
    }

    namespace.jobsReconcile = function (attempts, options) {
        var verification = options && options.verification
            ? options.verification
            : { status: "idle" };
        var ordered = sortAttempts(Array.isArray(attempts) ? attempts : []);
        var rowsByKey = {};
        var rows = [];
        var latestByIdentity = {};
        var identityOrder = [];
        var denominator = 0;
        var meta = [];

        ordered.forEach(function (attempt, attemptIndex) {
            var jobId = text(attempt.id, "");
            denominator = Math.max(denominator, Number(attempt.total) || 0);
            meta.push({
                id: jobId,
                status: text(attempt.status, ""),
                at: text(attempt.createdAt || attempt.updatedAt, "")
            });
            var report = Array.isArray(attempt.report) ? attempt.report : [];
            report.forEach(function (entry, entryIndex) {
                var identity = text(entry.remoteId, "") || text(entry.item, "");
                if (!identity) {
                    return;
                }
                var revision = text(entry.remoteVersion, "");
                var rowKey = identity + "\u0000" + revision;
                var outcome = namespace.jobsOutcome(entry.status);
                var rank = attemptIndex * 100000 + entryIndex;
                var row = rowsByKey[rowKey];
                if (!row) {
                    row = {
                        key: rowKey,
                        identity: identity,
                        name: text(entry.item, "") || identity,
                        revision: revision,
                        initialOutcome: outcome,
                        lastOutcome: outcome,
                        lastReason: text(entry.detail, ""),
                        firstAttempt: jobId,
                        lastAttempt: jobId,
                        lastAttemptAt: text(attempt.updatedAt || attempt.createdAt, ""),
                        attemptIds: [],
                        lastRank: rank,
                        isLatest: false,
                        verification: "unverified",
                        verifiedAt: "",
                        remaining: "retry"
                    };
                    rowsByKey[rowKey] = row;
                    rows.push(row);
                }
                if (row.attemptIds.indexOf(jobId) === -1) {
                    row.attemptIds.push(jobId);
                }
                /* A replayed event maps to the same row; only the newest
                   observation changes the outcome. */
                if (rank >= row.lastRank) {
                    row.lastOutcome = outcome;
                    row.lastReason = text(entry.detail, "");
                    row.lastAttempt = jobId;
                    row.lastAttemptAt = text(attempt.updatedAt || attempt.createdAt, "") ||
                        row.lastAttemptAt;
                    row.lastRank = rank;
                }
            });
        });

        rows.forEach(function (row) {
            var applied = applyVerification(row, verification);
            row.verification = applied.verification;
            row.verifiedAt = applied.verifiedAt;
            var current = latestByIdentity[row.identity];
            if (!current) {
                latestByIdentity[row.identity] = row;
                identityOrder.push(row.identity);
            } else if (row.lastRank >= current.lastRank) {
                latestByIdentity[row.identity] = row;
            }
        });
        identityOrder.forEach(function (identity) {
            latestByIdentity[identity].isLatest = true;
        });
        rows.forEach(function (row) {
            if (!row.isLatest) {
                row.remaining = "previous";
            }
        });

        /* The service keeps at most 200 per-item entries per job while the
           counters cover the whole run (`gdrive_import.rs:31-32`). Everything
           the oldest attempt counted but did not report stays as an aggregate
           remainder, so a 250-item run still totals correctly. A later attempt
           that reports an item the oldest one could not (a new identity) takes
           that place instead of adding to the denominator. */
        var base = ordered.length ? ordered[0] : {};
        var baseIdentities = {};
        var baseReported = { imported: 0, skipped: 0, unresolved: 0 };
        (Array.isArray(base.report) ? base.report : []).forEach(function (entry) {
            var identity = text(entry.remoteId, "") || text(entry.item, "");
            if (identity) {
                baseIdentities[identity] = true;
            }
            var outcome = namespace.jobsOutcome(entry.status);
            if (outcome === "imported") {
                baseReported.imported += 1;
            } else if (outcome === "skipped") {
                baseReported.skipped += 1;
            } else {
                baseReported.unresolved += 1;
            }
        });
        var residual = {
            imported: Math.max(0, (Number(base.imported) || 0) - baseReported.imported),
            skipped: Math.max(0, (Number(base.skipped) || 0) - baseReported.skipped),
            unresolved: Math.max(0, (Number(base.failed) || 0) - baseReported.unresolved)
        };
        var unseen = identityOrder.filter(function (identity) {
            return !baseIdentities[identity];
        }).length;
        ["unresolved", "skipped", "imported"].forEach(function (bucket) {
            var taken = Math.min(residual[bucket], unseen);
            residual[bucket] -= taken;
            unseen -= taken;
        });

        var totals = {
            attempts: ordered.length,
            items: 0,
            revisions: rows.length,
            imported: 0,
            skipped: 0,
            unresolved: 0,
            missing: 0,
            recovered: 0,
            verified: 0,
            unverified: 0
        };
        identityOrder.forEach(function (identity) {
            var row = latestByIdentity[identity];
            if (row.initialOutcome === "failed" || row.initialOutcome === "conflict") {
                if (row.lastOutcome === "imported") {
                    totals.recovered += 1;
                }
            }
            if (row.lastOutcome === "imported") {
                totals.imported += 1;
                if (row.verification === "verified") {
                    totals.verified += 1;
                    row.remaining = "none";
                } else {
                    totals.unverified += 1;
                    row.remaining = "verify";
                }
            } else if (row.lastOutcome === "skipped") {
                totals.skipped += 1;
                row.remaining = "skipped";
            } else if (row.lastOutcome === "conflict") {
                totals.unresolved += 1;
                row.remaining = "conflict";
            } else if (row.lastOutcome === "planned") {
                totals.unresolved += 1;
                row.remaining = "planned";
            } else {
                totals.unresolved += 1;
                row.remaining = "retry";
            }
        });
        totals.imported += residual.imported;
        totals.skipped += residual.skipped;
        totals.unresolved += residual.unresolved;
        totals.unverified += residual.imported;
        totals.items = identityOrder.length + residual.imported + residual.skipped +
            residual.unresolved;
        totals.missing = Math.max(0, denominator - totals.items);

        return {
            scope: ordered.length ? namespace.jobsScopeKey(ordered[0]) : "",
            attempts: meta,
            rows: rows,
            totals: totals,
            verification: text(verification.status, "idle")
        };
    };

    /* Callers pass every page of attempts they fetched; the model never caps
       the report. A page is either the list payload or the bare array. */
    namespace.jobsReconcilePages = function (pages, options) {
        var attempts = [];
        (Array.isArray(pages) ? pages : []).forEach(function (page) {
            var list = Array.isArray(page)
                ? page
                : (page && Array.isArray(page.transfers) ? page.transfers : []);
            list.forEach(function (job) {
                if (job && job.id) {
                    attempts.push(job);
                }
            });
        });
        return namespace.jobsReconcile(attempts, options);
    };

    namespace.jobsReconcileRows = function (recon, filter) {
        if (!recon || !Array.isArray(recon.rows)) {
            return [];
        }
        if (filter === "failing") {
            return recon.rows.filter(function (row) {
                return row.isLatest && ["failed", "conflict", "planned"].indexOf(row.lastOutcome) !== -1;
            });
        }
        if (filter === "recovered") {
            return recon.rows.filter(function (row) {
                return row.isLatest && row.lastOutcome === "imported" &&
                    (row.initialOutcome === "failed" || row.initialOutcome === "conflict");
            });
        }
        if (filter === "unverified") {
            return recon.rows.filter(function (row) {
                return row.isLatest && row.lastOutcome === "imported" &&
                    row.verification !== "verified";
            });
        }
        return recon.rows;
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
