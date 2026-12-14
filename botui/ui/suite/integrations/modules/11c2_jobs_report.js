"use strict";

/* Jobs tab — the read-only half of a job detail: the conflict choice, the
   per-item report and the footer actions (#3145).

   A conflict is never merged: the only write offered is a new export pinned to
   the version the job saw (`gdrive_export.rs:191-214`), and "keep" writes
   nothing at all. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function definition(label, value) {
        return namespace.jobsDefinition(label, value);
    }

    namespace.jobsRenderConflict = function (job) {
        if (!job.conflict || job.acknowledged) {
            return null;
        }
        var conflict = job.conflict;
        var box = document.createElement("div");
        box.className = "integrations-jobs-conflict";
        box.setAttribute("role", "group");
        var title = document.createElement("p");
        title.className = "integrations-jobs-conflict-title";
        title.textContent = t(
            "integrations-jobs-conflict-title",
            "Version conflict — nothing was merged"
        );
        box.appendChild(title);
        var description = document.createElement("p");
        description.className = "integrations-jobs-conflict-desc";
        description.textContent = t(
            "integrations-jobs-conflict-desc",
            "The provider changed this file after the version this job used. Both sides stay as they are until you choose one."
        );
        box.appendChild(description);

        var definitions = document.createElement("dl");
        definitions.className = "integrations-jobs-defs";
        definitions.appendChild(definition(t("integrations-jobs-conflict-name", "File"), conflict.name));
        definitions.appendChild(definition(
            t("integrations-jobs-conflict-local", "Version this job had"),
            conflict.localVersion
        ));
        definitions.appendChild(definition(
            t("integrations-jobs-conflict-remote", "Version on the provider"),
            conflict.remoteVersion
        ));
        definitions.appendChild(definition(
            t("integrations-jobs-conflict-remote-id", "Provider item"),
            conflict.remoteId
        ));
        box.appendChild(definitions);

        var actions = document.createElement("div");
        actions.className = "integrations-jobs-conflict-actions";
        var replacement = namespace.jobsConflictReplacement(job);
        if (replacement) {
            var replace = document.createElement("button");
            replace.type = "button";
            replace.className = "integrations-button";
            replace.setAttribute("data-action", "jobs-conflict-replace");
            replace.textContent = t("integrations-jobs-conflict-replace", "Replace provider copy");
            actions.appendChild(replace);
            var hint = document.createElement("p");
            hint.className = "integrations-jobs-conflict-hint";
            hint.textContent = t(
                "integrations-jobs-conflict-replace-hint",
                "Writes the GB copy over the provider copy, guarded by the version shown above."
            );
            actions.appendChild(hint);
        } else {
            var unsupported = document.createElement("p");
            unsupported.className = "integrations-jobs-conflict-hint";
            unsupported.textContent = t(
                "integrations-jobs-conflict-unsupported",
                "This conflict cannot be resolved here; check the report entries marked as conflicts."
            );
            actions.appendChild(unsupported);
        }
        var keep = document.createElement("button");
        keep.type = "button";
        keep.className = "integrations-button integrations-button-subtle";
        keep.setAttribute("data-action", "jobs-conflict-keep");
        keep.textContent = t("integrations-jobs-conflict-keep", "Keep provider copy");
        actions.appendChild(keep);
        var keepHint = document.createElement("p");
        keepHint.className = "integrations-jobs-conflict-hint";
        keepHint.textContent = t("integrations-jobs-conflict-keep-hint", "Nothing is written to the provider.");
        actions.appendChild(keepHint);
        box.appendChild(actions);
        return box;
    };

    namespace.jobsRenderReport = function (job) {
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-report";
        var heading = document.createElement("div");
        heading.className = "integrations-jobs-report-heading";
        var title = document.createElement("p");
        title.className = "integrations-jobs-report-title";
        title.textContent = t("integrations-jobs-report", "Per-item report");
        heading.appendChild(title);
        var count = document.createElement("span");
        count.className = "integrations-jobs-report-count";
        count.textContent = t("integrations-jobs-report-count", "{count} entries", {
            count: String(job.report.length)
        });
        heading.appendChild(count);
        wrap.appendChild(heading);
        var summary = document.createElement("p");
        summary.className = "integrations-jobs-report-summary";
        summary.setAttribute("role", "status");
        summary.textContent = t("integrations-jobs-report-summary",
            "Successful: {ok} · Failed: {failed} · Skipped: {skipped}", {
                ok: String(Number(job.imported) || 0),
                failed: String(Number(job.failed) || 0),
                skipped: String(Number(job.skipped) || 0)
            });
        wrap.appendChild(summary);

        if (!job.report.length) {
            var empty = document.createElement("p");
            empty.className = "integrations-jobs-report-empty";
            empty.textContent = t("integrations-jobs-report-empty", "No per-item entry was recorded.");
            wrap.appendChild(empty);
            return wrap;
        }
        var scroller = document.createElement("div");
        scroller.className = "integrations-jobs-report-scroll";
        var table = document.createElement("table");
        table.className = "integrations-jobs-table";
        var head = document.createElement("thead");
        var headRow = document.createElement("tr");
        [
            ["integrations-jobs-report-item", "Item"],
            ["integrations-jobs-report-status", "Status"],
            ["integrations-jobs-report-detail", "Detail"],
            ["integrations-jobs-report-bytes", "Bytes"]
        ].forEach(function (column) {
            var th = document.createElement("th");
            th.scope = "col";
            th.textContent = t(column[0], column[1]);
            headRow.appendChild(th);
        });
        head.appendChild(headRow);
        table.appendChild(head);
        var body = document.createElement("tbody");
        job.report.forEach(function (entry) {
            var tr = document.createElement("tr");
            tr.className = "integrations-jobs-report-row is-" + entry.status;
            var itemCell = document.createElement("td");
            if (entry.link) {
                var link = document.createElement("a");
                link.href = entry.link;
                link.rel = "noopener noreferrer";
                link.target = "_blank";
                link.textContent = entry.item || entry.link;
                itemCell.appendChild(link);
            } else {
                itemCell.textContent = entry.item || "—";
            }
            tr.appendChild(itemCell);
            var statusCell = document.createElement("td");
            statusCell.appendChild(namespace.jobsChip(
                namespace.jobsEntryStatusLabel(entry.status),
                entry.status
            ));
            tr.appendChild(statusCell);
            var detailCell = document.createElement("td");
            detailCell.textContent = entry.detail || "—";
            tr.appendChild(detailCell);
            var bytesCell = document.createElement("td");
            bytesCell.className = "integrations-jobs-num";
            bytesCell.textContent = entry.bytes ? namespace.filesFormatBytes(entry.bytes) : "—";
            tr.appendChild(bytesCell);
            body.appendChild(tr);
        });
        table.appendChild(body);
        scroller.appendChild(table);
        wrap.appendChild(scroller);
        if (job.report.length >= namespace.jobsReportCap && job.processed > job.report.length) {
            var truncated = document.createElement("p");
            truncated.className = "integrations-jobs-report-note";
            truncated.textContent = t(
                "integrations-jobs-report-truncated",
                "The report is capped at 200 entries; the counters cover the whole job."
            );
            wrap.appendChild(truncated);
        }
        return wrap;
    };

    function footerHint(text) {
        var hint = document.createElement("p");
        hint.className = "integrations-jobs-conflict-hint";
        hint.textContent = text;
        return hint;
    }

    namespace.jobsRenderFooter = function (job) {
        var footer = document.createElement("div");
        footer.className = "integrations-jobs-detail-footer";
        if (job.conflict && job.acknowledged) {
            var kept = document.createElement("p");
            kept.className = "integrations-jobs-report-note";
            kept.setAttribute("role", "status");
            kept.textContent = t("integrations-jobs-conflict-kept", "The provider copy was kept. Nothing was written.");
            footer.appendChild(kept);
        }
        var controls = document.createElement("div");
        controls.className = "integrations-jobs-controls";
        if (["running", "queued", "scheduled"].indexOf(job.status) !== -1) {
            controls.appendChild(controlButton("jobs-pause", t("integrations-jobs-pause", "Pause")));
        }
        if (job.status === "paused") {
            controls.appendChild(controlButton("jobs-resume", t("integrations-jobs-resume", "Resume")));
        }
        if (["running", "queued", "scheduled", "paused", "failed"].indexOf(job.status) !== -1) {
            controls.appendChild(controlButton("jobs-cancel", t("integrations-jobs-cancel", "Cancel")));
        }
        if (job.deadLetter || ["failed", "partial", "conflict"].indexOf(job.status) !== -1) {
            controls.appendChild(controlButton("jobs-retry", Number(job.failed) > 0
                ? t("integrations-jobs-retry-unresolved", "Retry unresolved items")
                : t("integrations-jobs-retry", "Retry")));
        }
        if (["completed", "partial", "failed", "cancelled"].indexOf(job.status) !== -1) {
            controls.appendChild(controlButton("jobs-schedule", t("integrations-jobs-schedule", "Schedule")));
        }
        controls.appendChild(controlButton("jobs-audit", t("integrations-jobs-audit", "Audit trail")));
        footer.appendChild(controls);
        if (job.pausedReason === "connection_revoked") {
            var paused = document.createElement("p");
            paused.className = "integrations-jobs-alert-message";
            paused.setAttribute("role", "alert");
            paused.textContent = t(
                "integrations-jobs-paused-revoked",
                "The connection was revoked. Reconnect it, then resume the job."
            );
            footer.appendChild(paused);
        }
        if (job.deadLetter) {
            var dead = document.createElement("p");
            dead.className = "integrations-jobs-report-note";
            dead.textContent = t(
                "integrations-jobs-dead-letter-hint",
                "This job exhausted its retries. Retry starts a fresh bounded attempt."
            );
            footer.appendChild(dead);
        }
        if (namespace.jobsRerunBody(job)) {
            var rerun = document.createElement("button");
            rerun.type = "button";
            rerun.className = "integrations-button";
            rerun.setAttribute("data-action", "jobs-rerun");
            rerun.textContent = t("integrations-jobs-rerun", "Run again");
            footer.appendChild(rerun);
            footer.appendChild(footerHint(t(
                "integrations-jobs-rerun-hint",
                "A second import skips files that were already brought over."
            )));
        } else if (job.direction === "import" && job.provider === "sharepoint") {
            footer.appendChild(footerHint(t(
                "integrations-jobs-rerun-sharepoint-hint",
                "The column mapping is not stored on the job — start a new job from New job."
            )));
        } else if (job.direction === "export") {
            footer.appendChild(footerHint(t(
                "integrations-jobs-rerun-export-hint",
                "An export is not replayed to avoid a second copy on the provider."
            )));
        }
        var openFiles = document.createElement("button");
        openFiles.type = "button";
        openFiles.className = "integrations-button integrations-button-subtle";
        openFiles.setAttribute("data-action", "jobs-open-files");
        openFiles.textContent = t("integrations-jobs-open-files", "Open Files");
        footer.appendChild(openFiles);
        return footer;
    };

    function controlButton(action, label) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "integrations-button integrations-button-subtle";
        button.setAttribute("data-action", action);
        button.textContent = label;
        return button;
    }

    /* The audit API returns ids, actions, counts and timestamps only — never a
       file name, row value or provider payload. */
    namespace.jobsRenderAudit = function (root, job) {
        var jobs = namespace.jobsState(root);
        if (!jobs || (!jobs.audit.length && jobs.auditStatus !== "loading" && jobs.auditStatus !== "error")) {
            return null;
        }
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-report";
        var title = document.createElement("p");
        title.className = "integrations-jobs-report-title";
        title.textContent = t("integrations-jobs-audit", "Audit trail");
        wrap.appendChild(title);
        if (jobs.auditStatus === "loading") {
            var loading = document.createElement("p");
            loading.className = "integrations-jobs-report-empty";
            loading.textContent = t("integrations-jobs-audit-loading", "Loading the audit trail…");
            wrap.appendChild(loading);
            return wrap;
        }
        if (jobs.auditStatus === "error") {
            var failure = document.createElement("p");
            failure.className = "integrations-jobs-report-empty is-error";
            failure.textContent = jobs.auditError;
            wrap.appendChild(failure);
            return wrap;
        }
        var scroller = document.createElement("div");
        scroller.className = "integrations-jobs-report-scroll";
        var table = document.createElement("table");
        table.className = "integrations-jobs-table";
        var head = document.createElement("thead");
        var headRow = document.createElement("tr");
        [
            ["integrations-jobs-audit-action", "Action"],
            ["integrations-jobs-audit-outcome", "Outcome"],
            ["integrations-jobs-audit-counts", "Counts"],
            ["integrations-jobs-audit-at", "When"]
        ].forEach(function (column) {
            var th = document.createElement("th");
            th.scope = "col";
            th.textContent = t(column[0], column[1]);
            headRow.appendChild(th);
        });
        head.appendChild(headRow);
        table.appendChild(head);
        var body = document.createElement("tbody");
        jobs.audit.forEach(function (entry) {
            var tr = document.createElement("tr");
            tr.className = "integrations-jobs-report-row";
            var action = document.createElement("td");
            action.textContent = namespace.text(entry.action, "");
            tr.appendChild(action);
            var outcome = document.createElement("td");
            outcome.textContent = namespace.text(entry.outcome, "");
            tr.appendChild(outcome);
            var counts = document.createElement("td");
            var value = entry && entry.counts && typeof entry.counts === "object" ? entry.counts : {};
            counts.textContent = [
                namespace.text(value.processed, "0") + " processed",
                namespace.text(value.imported, "0") + " imported",
                namespace.text(value.failed, "0") + " failed"
            ].join(" · ");
            tr.appendChild(counts);
            var at = document.createElement("td");
            at.textContent = namespace.filesFormatDate(namespace.text(entry.created_at, ""));
            tr.appendChild(at);
            body.appendChild(tr);
        });
        table.appendChild(body);
        scroller.appendChild(table);
        wrap.appendChild(scroller);
        return wrap;
    };

})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
