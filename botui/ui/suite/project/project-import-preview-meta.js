"use strict";
/* P05/P08 — preview metadata, expected affected task set and blocking issues.
 * Kept separate from project-import-revision.js so that dialog stays compact. */
(function () {
    function renderMetadata(preview, esc, t) {
        var rows = [
            [t("project-import-preview-source-kind", "Source kind"), preview.source_kind || "unknown"],
            [t("project-import-preview-schedule-precision", "Schedule precision"), preview.schedule_precision || ""],
            [t("project-import-preview-save-status", "Internal save status"), preview.internal_save_status || ""],
            [t("project-import-preview-output-filename", "Output filename"), preview.output_filename || ""]
        ];
        var html = '<dl class="project-import-preview-meta">';
        rows.forEach(function (row) {
            if (!row[1]) return;
            html += '<div><dt>' + esc(row[0]) + '</dt><dd>' + esc(row[1]) + '</dd></div>';
        });
        html += '</dl>';
        var affected = Array.isArray(preview.affected_tasks) ? preview.affected_tasks : [];
        if (affected.length) {
            html += '<section class="project-import-affected" aria-labelledby="project-import-affected-title">' +
                '<h4 id="project-import-affected-title">' +
                esc(t("project-import-preview-affected-tasks", "Expected affected tasks")) +
                ' (' + affected.length + ')</h4>' +
                '<ul class="project-import-affected-list" tabindex="0">';
            affected.forEach(function (task) {
                var uid = task.source_uid == null ? "" : ("UID " + task.source_uid + " · ");
                var label = uid + String(task.name || "") + " · " + String(task.kind || "") +
                    " · " + String(task.expected_start_date || "—") + " → " +
                    String(task.expected_finish_date || "—") + " · " + String(task.reason || "");
                html += '<li>' + esc(label) + '</li>';
            });
            html += '</ul></section>';
        }
        var blockers = Array.isArray(preview.blocking_issues) ? preview.blocking_issues : [];
        if (blockers.length) {
            html += '<section class="project-import-blockers" role="alert" aria-labelledby="project-import-blockers-title">' +
                '<h4 id="project-import-blockers-title">' + esc(t("project-import-preview-blocked", "This revision cannot be applied")) + '</h4>' +
                '<ul class="project-import-blocker-list" tabindex="0">';
            blockers.forEach(function (issue) {
                html += '<li>' + esc((issue && issue.message) || String(issue)) + '</li>';
            });
            html += '</ul></section>';
        }
        return html;
    }

    function countsText(preview, t) {
        return t("project-import-preview-counts",
            "{tasks} tasks · {resources} resources · {assignments} assignments · {calendars} calendars", {
                tasks: preview.task_count || 0,
                resources: preview.resource_count || 0,
                assignments: preview.assignment_count || 0,
                calendars: preview.calendar_count || 0
            });
    }

    function rowDetails(row, t) {
        var details = [];
        if (row.parent_source_uid != null || row.outline_level != null) {
            details.push(t("project-import-preview-hierarchy-detail",
                "Parent UID {parent} · outline {level}", {
                    parent: row.parent_source_uid == null ? "—" : String(row.parent_source_uid),
                    level: row.outline_level == null ? "—" : String(row.outline_level)
                }));
        }
        if (row.start_date || row.finish_date) {
            details.push((row.start_date || "—") + " → " + (row.finish_date || "—"));
        }
        if (row.is_milestone) details.push(t("project-import-preview-milestone-detail", "Milestone"));
        if (row.changed_fields && row.changed_fields.length) details.push(row.changed_fields.join(", "));
        if (row.dependency_effects && row.dependency_effects.length) details.push(row.dependency_effects.join("; "));
        if (row.milestone_effect) details.push(row.milestone_effect);
        return details;
    }

    window.ProjectImportPreviewMeta = {
        render: renderMetadata,
        countsText: countsText,
        rowDetails: rowDetails
    };
})();
