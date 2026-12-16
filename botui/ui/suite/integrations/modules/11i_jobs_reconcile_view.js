"use strict";

/* Jobs tab — the reconciliation view (#4118). The model and scope grouping
   live in `11h_jobs_reconcile.js` and the inspection actions in
   `11j_jobs_reconcile_actions.js`; this file caches the current reconciliation,
   paints the table, filters and the per-item reason panel, and extends the
   existing job detail renderer without editing the files other job fixes own. */

(function (namespace) {
    function t(key, fallback, params) {
        return namespace.jobsT(key, fallback, params);
    }

    function text(value, fallback) {
        return namespace.text(value, fallback);
    }

    function signatureOf(jobs, attempts, verification) {
        var parts = [jobs.selectedId, text(verification && verification.status, "idle")];
        var at = verification && verification.at ? verification.at : null;
        parts.push(at ? Object.keys(at).length : 0);
        attempts.forEach(function (attempt) {
            parts.push(attempt.id + ":" + text(attempt.updatedAt, "") + ":" +
                (Array.isArray(attempt.report) ? attempt.report.length : 0));
        });
        return parts.join("|");
    }

    namespace.jobsReconciliation = function (root) {
        var state = namespace.getState(root);
        var jobs = state && state.jobs ? state.jobs : null;
        if (!jobs || !jobs.detail) {
            return null;
        }
        var scope = namespace.jobsScopeKey(jobs.detail);
        if (jobs.reconcileScope && jobs.reconcileScope !== scope) {
            jobs.reconcileFilter = "all";
            jobs.reconcileOpen = "";
        }
        jobs.reconcileScope = scope;
        var verification = jobs.reconcileVerification;
        if (verification && verification.scope && verification.scope !== scope) {
            verification = null;
        }
        var attempts = namespace.jobsAttempts(jobs, jobs.detail);
        var signature = signatureOf(jobs, attempts, verification);
        if (jobs.reconcile && jobs.reconcileSignature === signature) {
            return jobs.reconcile;
        }
        jobs.reconcile = namespace.jobsReconcile(attempts, { verification: verification });
        jobs.reconcileSignature = signature;
        return jobs.reconcile;
    };

    /* ---- rendering ---- */

    function node(tag, className, content) {
        var element = document.createElement(tag);
        if (className) {
            element.className = className;
        }
        if (content !== undefined && content !== null) {
            element.textContent = String(content);
        }
        return element;
    }

    function cell(content) {
        var td = document.createElement("td");
        if (content && content.nodeType) {
            td.appendChild(content);
        } else {
            td.textContent = content === undefined || content === null || content === ""
                ? "—"
                : String(content);
        }
        return td;
    }

    function definition(label, value) {
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-def";
        wrap.appendChild(node("dt", "", label));
        wrap.appendChild(node("dd", "", value === undefined || value === null || value === "" ? "—" : value));
        return wrap;
    }

    function actionLabel(row) {
        var map = {
            retry: ["integrations-jobs-reconcile-action-retry", "Retry unresolved"],
            verify: ["integrations-jobs-reconcile-action-verify", "Verify"],
            none: ["integrations-jobs-reconcile-action-none", "None"],
            skipped: ["integrations-jobs-reconcile-action-skipped", "Skipped by policy"],
            conflict: ["integrations-jobs-reconcile-action-conflict", "Resolve conflict"],
            planned: ["integrations-jobs-reconcile-action-planned", "Waiting"],
            previous: ["integrations-jobs-reconcile-action-previous", "Superseded"]
        };
        var entry = map[row.remaining];
        return entry ? t(entry[0], entry[1]) : t("integrations-jobs-reconcile-action-none", "None");
    }

    function verificationLabel(row) {
        if (row.verification === "verified") {
            return t("integrations-jobs-reconcile-verified-at", "Verified {at}", {
                at: namespace.filesFormatDate(row.verifiedAt)
            });
        }
        if (row.verification === "unavailable") {
            return t("integrations-jobs-reconcile-unavailable", "Unavailable");
        }
        return t("integrations-jobs-reconcile-unverified", "Not verified");
    }

    function renderRow(row, index, openKey) {
        var tr = document.createElement("tr");
        tr.className = "integrations-jobs-report-row is-" + row.lastOutcome;
        var item = cell(row.name);
        var open = node("button", "integrations-button integrations-button-subtle",
            t("integrations-jobs-reconcile-open", "Inspect item"));
        open.type = "button";
        open.setAttribute("data-jobs-reconcile-key", String(index));
        open.setAttribute("aria-expanded", openKey === String(index) ? "true" : "false");
        open.setAttribute("aria-controls", "integrations-jobs-reconcile-detail");
        open.setAttribute("aria-label", t("integrations-jobs-reconcile-open", "Inspect item") + ": " + row.name);
        item.appendChild(document.createElement("br"));
        item.appendChild(open);
        tr.appendChild(item);
        tr.appendChild(cell(row.revision || "—"));
        tr.appendChild(cell(namespace.jobsEntryStatusLabel(row.initialOutcome)));
        tr.appendChild(cell(namespace.jobsEntryStatusLabel(row.lastOutcome) + " · " +
            namespace.filesFormatDate(row.lastAttemptAt)));
        tr.appendChild(cell(verificationLabel(row)));
        tr.appendChild(cell(actionLabel(row)));
        return tr;
    }

    function renderOpen(root, recon, jobs) {
        if (jobs.reconcileOpen === "" || jobs.reconcileOpen === null ||
            jobs.reconcileOpen === undefined) {
            return null;
        }
        var position = Number(jobs.reconcileOpen);
        var row = Number.isFinite(position) ? recon.rows[position] : null;
        if (!row) {
            return null;
        }
        var wrap = document.createElement("div");
        wrap.className = "integrations-jobs-reconcile-detail";
        wrap.setAttribute("data-jobs-reconcile-detail", "");
        wrap.setAttribute("id", "integrations-jobs-reconcile-detail");
        wrap.setAttribute("role", "region");
        wrap.setAttribute("aria-label", t("integrations-jobs-reconcile-open", "Inspect item") + ": " + row.name);
        wrap.tabIndex = -1;
        var definitions = document.createElement("dl");
        definitions.className = "integrations-jobs-defs";
        definitions.appendChild(definition(t("integrations-jobs-reconcile-item", "Item"), row.name));
        definitions.appendChild(definition(t("integrations-jobs-reconcile-revision", "Revision"),
            row.revision || "—"));
        definitions.appendChild(definition(t("integrations-jobs-reconcile-initial", "Initial outcome"),
            namespace.jobsEntryStatusLabel(row.initialOutcome)));
        definitions.appendChild(definition(t("integrations-jobs-reconcile-last", "Last attempt"),
            row.lastAttempt));
        definitions.appendChild(definition(t("integrations-jobs-reconcile-reason", "Last reason"),
            row.lastReason || t("integrations-jobs-reconcile-no-reason", "No reason was recorded.")));
        definitions.appendChild(definition(t("integrations-jobs-reconcile-verification",
            "Destination verification"), verificationLabel(row)));
        wrap.appendChild(definitions);
        var back = node("button", "integrations-button integrations-button-subtle",
            t("integrations-jobs-reconcile-back", "Back to reconciliation"));
        back.type = "button";
        back.setAttribute("data-jobs-reconcile-back", "");
        wrap.appendChild(back);
        return wrap;
    }

    namespace.jobsRenderReconciliation = function (root) {
        var jobs = namespace.jobsState(root);
        var region = root.querySelector("[data-jobs-detail]");
        if (!jobs || !region || !jobs.selectedId || !jobs.detail ||
            jobs.detail.id !== jobs.selectedId) {
            return;
        }
        var recon = namespace.jobsReconciliation(root);
        if (!recon) {
            return;
        }
        var section = document.createElement("div");
        section.className = "integrations-jobs-reconcile";
        section.setAttribute("role", "region");
        section.setAttribute("aria-label", t("integrations-jobs-reconcile-title",
            "Reconciliation across attempts"));

        var heading = document.createElement("div");
        heading.className = "integrations-jobs-report-heading";
        heading.appendChild(node("p", "integrations-jobs-report-title",
            t("integrations-jobs-reconcile-title", "Reconciliation across attempts")));
        heading.appendChild(node("span", "integrations-jobs-report-count",
            t("integrations-jobs-reconcile-count", "{rows} rows · {attempts} attempts", {
                rows: String(recon.totals.revisions),
                attempts: String(recon.totals.attempts)
            })));
        section.appendChild(heading);

        var summary = node("p", "integrations-jobs-report-summary",
            t("integrations-jobs-reconcile-summary",
                "{imported} imported · {skipped} skipped · {unresolved} unresolved", {
                    imported: String(recon.totals.imported),
                    skipped: String(recon.totals.skipped),
                    unresolved: String(recon.totals.unresolved)
                }));
        summary.setAttribute("role", "status");
        summary.setAttribute("aria-live", "polite");
        section.appendChild(summary);

        if (recon.totals.missing > 0) {
            var missing = node("p", "integrations-jobs-report-note",
                t("integrations-jobs-reconcile-missing",
                    "{missing} items were never reported by any attempt.", {
                        missing: String(recon.totals.missing)
                    }));
            missing.setAttribute("role", "status");
            missing.setAttribute("aria-live", "polite");
            section.appendChild(missing);
        }

        var verification = node("p", "integrations-jobs-report-note",
            recon.verification === "unavailable"
                ? t("integrations-jobs-reconcile-verification-unavailable",
                    "Destination verification is unavailable; imported items stay unverified.")
                : t("integrations-jobs-reconcile-verification",
                    "Destination verification: {verified} verified · {unverified} unverified", {
                        verified: String(recon.totals.verified),
                        unverified: String(recon.totals.unverified)
                    }));
        verification.setAttribute("role", "status");
        verification.setAttribute("aria-live", "polite");
        section.appendChild(verification);

        var controls = document.createElement("div");
        controls.className = "integrations-jobs-controls";
        var verify = node("button", "integrations-button integrations-button-subtle",
            jobs.reconcileVerifying
                ? t("integrations-jobs-reconcile-verifying", "Checking the destination…")
                : t("integrations-jobs-reconcile-verify", "Verify at destination"));
        verify.type = "button";
        verify.setAttribute("data-action", "jobs-reconcile-verify");
        verify.disabled = jobs.reconcileVerifying === true;
        controls.appendChild(verify);
        var filterLabel = document.createElement("label");
        filterLabel.className = "integrations-files-field";
        filterLabel.appendChild(node("span", "", t("integrations-jobs-reconcile-filter", "Show")));
        var select = document.createElement("select");
        select.setAttribute("data-jobs-reconcile-filter", "");
        select.setAttribute("aria-label", t("integrations-jobs-reconcile-filter", "Show"));
        [
            ["all", "integrations-jobs-reconcile-filter-all", "All outcomes"],
            ["failing", "integrations-jobs-reconcile-filter-failing", "Still failing"],
            ["recovered", "integrations-jobs-reconcile-filter-recovered", "Recovered"],
            ["unverified", "integrations-jobs-reconcile-filter-unverified", "Unverified"]
        ].forEach(function (option) {
            var element = document.createElement("option");
            element.value = option[0];
            element.textContent = t(option[1], option[2]);
            if (jobs.reconcileFilter === option[0]) {
                element.selected = true;
            }
            select.appendChild(element);
        });
        filterLabel.appendChild(select);
        controls.appendChild(filterLabel);
        section.appendChild(controls);

        var visible = namespace.jobsReconcileRows(recon, jobs.reconcileFilter);
        if (!visible.length) {
            section.appendChild(node("p", "integrations-jobs-report-empty",
                t("integrations-jobs-reconcile-empty",
                    "No per-item outcome was recorded for this scope.")));
        } else {
            var scroller = document.createElement("div");
            scroller.className = "integrations-jobs-report-scroll";
            var table = document.createElement("table");
            table.className = "integrations-jobs-table";
            table.setAttribute("aria-label", t("integrations-jobs-reconcile-title",
                "Reconciliation across attempts"));
            var head = document.createElement("thead");
            var headRow = document.createElement("tr");
            [["integrations-jobs-reconcile-item", "Item"],
                ["integrations-jobs-reconcile-revision", "Revision"],
                ["integrations-jobs-reconcile-initial", "Initial outcome"],
                ["integrations-jobs-reconcile-last", "Last attempt"],
                ["integrations-jobs-reconcile-verification", "Destination verification"],
                ["integrations-jobs-reconcile-remaining", "Remaining action"]].forEach(function (column) {
                    var th = document.createElement("th");
                    th.scope = "col";
                    th.textContent = t(column[0], column[1]);
                    headRow.appendChild(th);
                });
            head.appendChild(headRow);
            table.appendChild(head);
            var body = document.createElement("tbody");
            visible.forEach(function (row) {
                body.appendChild(renderRow(row, recon.rows.indexOf(row), jobs.reconcileOpen));
            });
            table.appendChild(body);
            scroller.appendChild(table);
            section.appendChild(scroller);
        }

        var open = renderOpen(root, recon, jobs);
        if (open) {
            section.appendChild(open);
        }
        region.appendChild(section);
    };

    /* Extend the existing detail renderer without owning 11c/11c2 (the job
       detail and report files are shared with other fixes). */
    if (!namespace.jobsReconcileInstalled && typeof namespace.jobsRenderDetail === "function") {
        var renderBase = namespace.jobsRenderDetail;
        namespace.jobsRenderDetail = function (root) {
            renderBase(root);
            namespace.jobsRenderReconciliation(root);
        };
        namespace.jobsReconcileInstalled = true;
    }


})(window.GBIntegrationsCatalog = window.GBIntegrationsCatalog || {});
