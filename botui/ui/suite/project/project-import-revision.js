"use strict";
/* #4275 / #4267 — schedule preview-before-commit flow.
 * A new project import and a revision compare both open a preview first; a
 * preview never writes, Cancel leaves the current selection and storage
 * untouched, and a new MPP import cannot bypass the preview. */
(function () {
    var state = null;

    function t(key, fallback, params) {
        var text = typeof projectT === "function" ? projectT(key, fallback, params) : fallback;
        if (params && typeof params === "object" && typeof text === "string") {
            Object.keys(params).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
        }
        return text;
    }

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
    }

    function modalHost() {
        return document.getElementById("project-modal");
    }

    function closeModal() {
        var host = modalHost();
        if (host) host.innerHTML = "";
        state = null;
    }

    function decisionLabel(choice) {
        return t("project-import-decision-" + String(choice).replace(/_/g, "-"), choice);
    }

    function choiceText(choice) {
        var fallback = choice === "keep"
            ? "Keep approved work"
            : choice === "remove"
                ? "Remove approved work"
                : choice;
        return t("project-import-decision-" + String(choice).replace(/_/g, "-"), fallback);
    }

    function hasLoadedProject() {
        return typeof currentProjectId !== "undefined" && !!currentProjectId &&
            typeof projectIsLoaded === "function" && projectIsLoaded();
    }

    function projectBaseRevision() {
        if (typeof currentProjectData === "undefined" || !currentProjectData ||
            currentProjectData.revision == null) return null;
        var value = Number(currentProjectData.revision);
        return isFinite(value) ? value : null;
    }

    function revisionErrorMessage(result, status) {
        var data = result || {};
        if (data.code === "revision_conflict" && typeof projectConflictMessage === "function") {
            return projectConflictMessage(data);
        }
        if (data.code === "stale_preview") {
            return t("project-import-preview-stale", "The preview is stale. Preview the revision again before applying.");
        }
        if (data.code === "approval_token_required") {
            return t("project-import-approval-required", "Preview the revision again to get a fresh approval before applying.");
        }
        return data.error || data.message || ("HTTP " + status);
    }

    function offerMode(file, input, runNewImport) {
        var host = modalHost();
        if (!host) { runNewImport(); return; }
        state = {
            file: file,
            input: input,
            runNewImport: runNewImport,
            preview: null,
            busy: false,
            mode: "new"
        };
        if (!hasLoadedProject()) {
            loadPreview(file, input, "new");
            return;
        }
        host.innerHTML =
            '<div class="modal" style="display:flex"><div class="modal-backdrop" data-revision-close></div>' +
            '<div class="modal-content project-import-revision-dialog" role="dialog" aria-modal="true" aria-labelledby="project-import-revision-title">' +
            '<h3 id="project-import-revision-title">' + esc(t("project-import-revision-title", "Schedule import")) + '</h3>' +
            '<p>' + esc(t("project-import-compare-help", "Choose whether to create a new project or compare this file with the current project by plan lineage and source UID.")) + '</p>' +
            '<div class="form-actions project-import-revision-actions">' +
            '<button type="button" class="btn-secondary" id="project-import-mode-new">' + esc(t("project-import-as-new", "Import as new")) + '</button>' +
            '<button type="button" class="btn-primary" id="project-import-mode-compare">' + esc(t("project-import-compare", "Compare with current project")) + '</button>' +
            '<button type="button" class="btn-cancel" id="project-import-mode-cancel">' + esc(t("action-cancel", "Cancel")) + '</button>' +
            '</div></div></div>';
        var close = host.querySelector("[data-revision-close]");
        if (close) close.addEventListener("click", cancel);
        var cancelButton = host.querySelector("#project-import-mode-cancel");
        if (cancelButton) cancelButton.addEventListener("click", cancel);
        var newButton = host.querySelector("#project-import-mode-new");
        if (newButton) newButton.addEventListener("click", function () {
            if (state && state.file) loadPreview(state.file, state.input, "new");
        });
        var compareButton = host.querySelector("#project-import-mode-compare");
        if (compareButton) compareButton.addEventListener("click", function () {
            if (state && state.file) loadPreview(state.file, state.input, "compare");
        });
        if (compareButton && typeof compareButton.focus === "function") compareButton.focus();
    }

    function cancel() {
        if (state && state.input) state.input.value = "";
        closeModal();
    }

    function failPreview(message) {
        var sourceFile = state && state.file;
        var sourceInput = state && state.input;
        var detail = String(message || "");
        var mppSource = typeof projectImportIsNativeMpp === "function" && projectImportIsNativeMpp(sourceFile);
        var mppVersion = typeof projectImportMppVersion === "function" ? projectImportMppVersion(detail) : "";
        var mppRefusal = mppSource && (!!mppVersion || /password protected|mpp_unsupported/i.test(detail));
        if (mppRefusal && typeof showUnsupportedMppImportNotice === "function") {
            closeModal();
            if (sourceInput) sourceInput.value = "";
            showUnsupportedMppImportNotice(message);
            return;
        }
        renderMessage(t("project-import-preview-failed", "Could not compare the schedule: {error}", { error: message }));
    }

    async function loadPreview(file, input, mode) {
        if (!state) state = { file: file, input: input, runNewImport: null, preview: null, busy: false };
        state.mode = mode === "compare" ? "compare" : "new";
        state.file = file;
        state.input = input;
        state.preview = null;
        var requestState = state;
        var host = modalHost();
        if (host) {
            host.innerHTML =
                '<div class="modal" style="display:flex"><div class="modal-backdrop" data-revision-close></div>' +
                '<div class="modal-content project-import-revision-dialog" role="dialog" aria-modal="true">' +
                '<p role="status" aria-live="polite">' + esc(t("project-import-preview-loading", "Comparing schedule…")) + '</p>' +
                '<div class="form-actions"><button type="button" class="btn-cancel" id="project-import-revision-loading-cancel">' +
                esc(t("action-cancel", "Cancel")) + '</button></div>' +
                '</div></div>';
            var loadingClose = host.querySelector("[data-revision-close]");
            if (loadingClose) loadingClose.addEventListener("click", cancel);
            var loadingCancel = host.querySelector("#project-import-revision-loading-cancel");
            if (loadingCancel) loadingCancel.addEventListener("click", cancel);
        }
        var form = new FormData();
        form.append("file", file);
        if (state.mode === "compare" && typeof currentProjectId !== "undefined" && currentProjectId) {
            form.append("project_id", currentProjectId);
            var previewBase = projectBaseRevision();
            if (previewBase != null) form.append("base_revision", String(previewBase));
        }
        try {
            var resp = await fetch("/api/projects/import/preview", {
                method: "POST",
                headers: typeof projectCsrfHeaders === "function" ? projectCsrfHeaders() : {},
                body: form
            });
            var detail = await resp.json().catch(function () { return {}; });
            if (state !== requestState) return;
            if (!resp.ok) {
                failPreview(revisionErrorMessage(detail, resp.status));
                return;
            }
            state.preview = detail;
            renderPreview();
        } catch (error) {
            if (state !== requestState) return;
            failPreview(error && error.message ? error.message : String(error));
        }
    }

    function renderMessage(message) {
        var host = modalHost();
        if (!host) { if (typeof projectAlert === "function") projectAlert(message); return; }
        host.innerHTML =
            '<div class="modal" style="display:flex"><div class="modal-backdrop" data-revision-close></div>' +
            '<div class="modal-content project-import-revision-dialog" role="alertdialog" aria-modal="true">' +
            '<p role="alert">' + esc(message) + '</p>' +
            '<div class="form-actions"><button type="button" class="btn-cancel" id="project-import-revision-dismiss">' +
            esc(t("action-cancel", "Cancel")) + '</button></div></div></div>';
        var close = host.querySelector("[data-revision-close]");
        if (close) close.addEventListener("click", cancel);
        var dismiss = host.querySelector("#project-import-revision-dismiss");
        if (dismiss) dismiss.addEventListener("click", cancel);
    }

    function projectDatesText(preview) {
        var start = preview.project_start_date || (preview.project_start_datetime || "").slice(0, 10);
        var finish = preview.project_finish_date || (preview.project_finish_datetime || "").slice(0, 10);
        if (!start && !finish) return "";
        return t("project-import-preview-dates", "Project dates: {start} – {finish}", {
            start: start || "—",
            finish: finish || "—"
        });
    }

    function renderPreview() {
        var preview = state && state.preview;
        var host = modalHost();
        if (!preview || !host) return;
        var isNew = state.mode === "new";
        var lineageKey = preview.lineage_status === "verified"
            ? "project-import-lineage-verified"
            : preview.lineage_status === "mismatch"
                ? "project-import-lineage-mismatch"
                : "project-import-lineage-uncertain";
        var lineageFallback = preview.lineage_status === "verified"
            ? "Source plan lineage verified"
            : preview.lineage_status === "mismatch"
                ? "Different source plan — import as new"
                : "Source plan lineage could not be verified";
        var changes = preview.changes || {};
        var summary = t("project-import-changes-summary",
            "Added {added} · moved {moved} · changed {changed} · deleted {deleted} · conflicting {conflicting}",
            {
                added: changes.added || 0, moved: changes.moved || 0, changed: changes.changed || 0,
                deleted: changes.deleted || 0, conflicting: changes.conflicting || 0
            });
        var title = isNew
            ? t("project-import-preview-new-title", "Preview new project")
            : t("project-import-compare", "Compare with current project");
        var html = '<div class="modal" style="display:flex"><div class="modal-backdrop" data-revision-close></div>' +
            '<div class="modal-content project-import-revision-dialog" role="dialog" aria-modal="true" aria-labelledby="project-import-revision-title">' +
            '<h3 id="project-import-revision-title">' + esc(title) + '</h3>';
        if (preview.project_name) {
            html += '<p class="project-import-preview-name">' + esc(preview.project_name) + '</p>';
        }
        var dates = projectDatesText(preview);
        if (dates) html += '<p class="project-import-preview-dates">' + esc(dates) + '</p>';
        var meta = window.ProjectImportPreviewMeta;
        var countsText = meta && typeof meta.countsText === "function" ? meta.countsText(preview, t) : "";
        html += '<p class="project-import-preview-counts">' + esc(countsText) + '</p>';
        if (meta && typeof meta.render === "function") {
            html += meta.render(preview, esc, t);
        }
        if (!isNew) {
            html += '<p class="project-import-lineage project-import-lineage-' + esc(preview.lineage_status || "uncertain") + '">' +
                esc(t(lineageKey, lineageFallback)) + '</p>' +
                '<p class="project-import-summary">' + esc(summary) + '</p>';
        }
        if (preview.already_applied) {
            html += '<p role="status">' + esc(t("project-import-already-applied", "This revision is already applied; applying again will not create another revision.")) + '</p>';
        }
        if (preview.duplicate_uids && preview.duplicate_uids.length) {
            html += '<p class="project-import-warning">' + esc(t("project-import-duplicate-uids", "Duplicate source UIDs")) + ': ' +
                esc(preview.duplicate_uids.map(function (item) { return item.message; }).join(" ")) + '</p>';
        }
        if (preview.unresolved_references && preview.unresolved_references.length) {
            html += '<p class="project-import-warning">' + esc(t("project-import-unresolved-references", "Unresolved references")) + ': ' +
                esc(preview.unresolved_references.map(function (item) { return item.message; }).join(" ")) + '</p>';
        }
        if (preview.warnings && preview.warnings.length) {
            html += '<p class="project-import-warning">' + esc(t("project-import-preview-unsupported", "Unsupported fields")) + ': ' +
                esc(preview.warnings.map(function (item) { return item && item.message ? item.message : String(item); }).join(" ")) + '</p>';
        }
        html += '<div class="project-import-revision-table-wrap"><table class="project-import-revision-table"><thead><tr>' +
            '<th>' + esc(t("project-import-entity", "Entity")) + '</th>' +
            '<th>' + esc(t("project-import-source-uid", "Source UID")) + '</th>' +
            '<th>' + esc(t("project-import-row", "Row")) + '</th>' +
            '<th>' + esc(t("project-import-details", "Details")) + '</th>' +
            '</tr></thead><tbody>';
        (preview.rows || []).forEach(function (row) {
            var kindKey = "project-import-change-" + (row.kind || "unchanged");
            var details = (meta && typeof meta.rowDetails === "function") ? meta.rowDetails(row, t) : [];
            html += '<tr data-change-kind="' + esc(row.kind) + '">' +
                '<td>' + esc(row.entity) + '</td>' +
                '<td>' + esc(row.source_uid == null ? "—" : row.source_uid) + '</td>' +
                '<td>' + esc(t(kindKey, row.kind)) + ': ' + esc(row.incoming_name || row.current_name || "") + '</td>' +
                '<td>' + esc(details.join(" · ")) + '</td></tr>';
        });
        html += '</tbody></table></div>';
        var decisions = preview.pending_decisions || [];
        if (!isNew && decisions.length) {
            html += '<section class="project-import-decisions"><h4>' +
                esc(t("project-import-pending-decisions", "Decisions required")) + '</h4>';
            decisions.forEach(function (decision, index) {
                var selectId = "project-import-decision-" + index;
                html += '<div class="project-import-decision" data-decision-index="' + index + '">' +
                    '<label for="' + selectId + '">' + esc(decision.message) + '</label>' +
                    '<select class="form-input" id="' + selectId + '" data-decision-code="' + esc(decision.code) + '"' +
                    ' data-decision-subject="' + esc(decision.subject_id || "") + '">' +
                    '<option value="">' + esc(t("project-import-choose-decision", "Choose a decision…")) + '</option>';
                (decision.choices || []).forEach(function (choice) {
                    html += '<option value="' + esc(choice) + '">' + esc(choiceText(choice)) + '</option>';
                });
                html += '</select></div>';
            });
            html += '</section>';
        }
        html += '<p class="project-import-revision-error" id="project-import-revision-error" role="alert"></p>';
        if (isNew) {
            html += '<div class="form-actions"><button type="button" class="btn-primary" id="project-import-revision-create">' +
                esc(t("project-import-preview-create", "Create project")) + '</button>' +
                '<button type="button" class="btn-cancel" id="project-import-revision-cancel">' +
                esc(t("action-cancel", "Cancel")) + '</button></div>';
        } else if (preview.lineage_status === "mismatch") {
            html += '<div class="form-actions"><button type="button" class="btn-secondary" id="project-import-revision-new">' +
                esc(t("project-import-as-new", "Import as new")) + '</button>' +
                '<button type="button" class="btn-cancel" id="project-import-revision-cancel">' +
                esc(t("action-cancel", "Cancel")) + '</button></div>';
        } else if ((preview.blocking_issues && preview.blocking_issues.length) ||
            (preview.unresolved_references && preview.unresolved_references.length)) {
            html += '<div class="form-actions"><button type="button" class="btn-primary" id="project-import-revision-apply" disabled>' +
                esc(t("project-import-apply-revision", "Apply revision")) + '</button>' +
                '<button type="button" class="btn-cancel" id="project-import-revision-cancel">' +
                esc(t("action-cancel", "Cancel")) + '</button></div>';
        } else {
            html += '<div class="form-actions"><button type="button" class="btn-primary" id="project-import-revision-apply">' +
                esc(t("project-import-apply-revision", "Apply revision")) + '</button>' +
                '<button type="button" class="btn-cancel" id="project-import-revision-cancel">' +
                esc(t("action-cancel", "Cancel")) + '</button></div>';
        }
        html += '</div></div>';
        host.innerHTML = html;
        var close = host.querySelector("[data-revision-close]");
        if (close) close.addEventListener("click", cancel);
        var cancelButton = host.querySelector("#project-import-revision-cancel");
        if (cancelButton) cancelButton.addEventListener("click", cancel);
        var createButton = host.querySelector("#project-import-revision-create");
        if (createButton) createButton.addEventListener("click", confirmNewImport);
        var newButton = host.querySelector("#project-import-revision-new");
        if (newButton) newButton.addEventListener("click", function () {
            var run = state && state.runNewImport;
            closeModal();
            if (typeof run === "function") run();
        });
        var applyButton = host.querySelector("#project-import-revision-apply");
        if (applyButton) applyButton.addEventListener("click", applyRevision);
    }

    function confirmNewImport() {
        var run = state && state.runNewImport;
        closeModal();
        if (typeof run === "function") run();
    }

    function collectedDecisions() {
        var host = modalHost();
        var decisions = [];
        var missing = false;
        if (!host) return { decisions: decisions, missing: true };
        host.querySelectorAll("[data-decision-code]").forEach(function (select) {
            var choice = String(select.value || "");
            if (!choice) { missing = true; return; }
            var subject = select.getAttribute("data-decision-subject") || "";
            decisions.push({
                code: select.getAttribute("data-decision-code") || "",
                subject_id: subject || null,
                choice: choice
            });
        });
        return { decisions: decisions, missing: missing };
    }

    async function applyRevision() {
        if (!state || !state.file || state.busy) return;
        var host = modalHost();
        var errorNode = host && host.querySelector("#project-import-revision-error");
        var collected = collectedDecisions();
        if (collected.missing) {
            if (errorNode) errorNode.textContent = t("project-import-decision-required", "Choose a decision for every conflicting or unresolved row before applying.");
            return;
        }
        state.busy = true;
        var button = host && host.querySelector("#project-import-revision-apply");
        if (button) button.disabled = true;
        var form = new FormData();
        form.append("file", state.file);
        form.append("project_id", typeof currentProjectId !== "undefined" ? String(currentProjectId) : "");
        var applyBase = state.preview && state.preview.base_revision != null
            ? Number(state.preview.base_revision)
            : projectBaseRevision();
        if (applyBase != null && isFinite(applyBase)) {
            form.append("base_revision", String(applyBase));
        }
        form.append("decisions", JSON.stringify(collected.decisions));
        if (state.preview && state.preview.approval_token) {
            form.append("approval_token", state.preview.approval_token);
        }
        try {
            var resp = await fetch("/api/projects/import/compare", {
                method: "POST",
                headers: typeof projectCsrfHeaders === "function" ? projectCsrfHeaders() : {},
                body: form
            });
            var result = await resp.json().catch(function () { return {}; });
            if (!resp.ok) throw new Error(revisionErrorMessage(result, resp.status));
            var projectId = result.project && result.project.id ? result.project.id : currentProjectId;
            var savedInput = state && state.input;
            closeModal();
            if (savedInput) savedInput.value = "";
            if (typeof loadProjectList === "function") loadProjectList();
            if (typeof selectProject === "function" && projectId) {
                selectProject(projectId);
            } else if (typeof loadProjectData === "function" && projectId) {
                loadProjectData(projectId);
            }
            if (typeof showProjectImportNotice === "function") {
                var actions = [];
                if (result.rollback_id) {
                    actions.push({
                        label: t("project-import-restore-action", "Restore prior revision"),
                        action: "restore",
                        onClick: function () {
                            if (window.ProjectImportRevisionRestore && typeof window.ProjectImportRevisionRestore.restore === "function") {
                                window.ProjectImportRevisionRestore.restore(projectId, result.rollback_id, result.revision);
                            }
                        }
                    });
                }
                showProjectImportNotice(
                    t("project-import-applied", "Revision {revision} applied as one durable change.", { revision: result.revision || "" }),
                    actions, "success"
                );
            }
        } catch (error) {
            if (errorNode) errorNode.textContent = error && error.message ? error.message : String(error);
            if (button) button.disabled = false;
            if (state) state.busy = false;
        }
    }

    window.ProjectImportRevision = {
        offerMode: offerMode,
        loadPreview: loadPreview,
        close: closeModal,
        decisionLabel: decisionLabel
    };
})();
