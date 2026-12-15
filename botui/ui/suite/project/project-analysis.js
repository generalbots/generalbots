"use strict";

/*
 * #3745 — task durations are inclusive (Jan 5 through Jan 7 is three days) and
 * the computed CPM values (late dates, total/free float, elapsed span) need a
 * read surface. The server exposes them at /api/projects/:id/critical-path;
 * project-state_a.js stores that response in `currentProjectAnalysis`. When the
 * optional read is unavailable we read the same schedule the Gantt draws.
 */

function projectAnalysisT(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

/* Inclusive duration, read from the stored duration (already inclusive) or
 * from the stored date span when only dates exist. `null` means unknown. */
function projectDurationDays(task) {
    if (window.GBProjectSchedule && typeof window.GBProjectSchedule.taskDurationDays === "function") {
        return window.GBProjectSchedule.taskDurationDays(task);
    }
    const value = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    return isFinite(value) && value > 0 ? Math.round(value) : null;
}

function projectDaysLabel(days) {
    const value = Number(days);
    if (!isFinite(value) || value < 0) return "-";
    return projectAnalysisT("project-days-value", "{ $days }d", { days: Math.round(value) });
}

function projectDurationLabel(task) {
    const days = projectDurationDays(task);
    return days == null ? "-" : projectDaysLabel(days);
}

/* Prefer the server CPM output; fall back to the local schedule. */
function projectTaskAnalysis(taskId) {
    const id = String(taskId);
    if (window.currentProjectAnalysis && Array.isArray(window.currentProjectAnalysis.float_analysis)) {
        const rows = window.currentProjectAnalysis.float_analysis;
        const row = rows.find((item) => String(item.task_id) === id);
        if (row) {
            return {
                lateStart: row.late_start || "-",
                lateFinish: row.late_finish || "-",
                totalFloat: row.total_float_days,
                freeFloat: row.free_float_days,
                elapsedSpan: window.currentProjectAnalysis.total_duration_days
            };
        }
    }
    if (typeof window.ganttSchedule !== "function") return null;
    const result = window.ganttSchedule(window.currentTasks || []);
    if (!result || !result.tasks || !result.tasks[id]) return null;
    const computed = result.tasks[id];
    return {
        lateStart: computed.lateStartDate || "-",
        lateFinish: computed.lateFinishDate || "-",
        totalFloat: computed.totalFloatDays,
        freeFloat: computed.freeFloatDays,
        elapsedSpan: result.spanDays
    };
}

function projectAnalysisMarkup(taskId) {
    const analysis = projectTaskAnalysis(taskId);
    if (!analysis) return "";
    return `
        <div class="td-section td-analysis" role="group"
            aria-label="${projectAnalysisT("project-analysis-title", "Schedule analysis")}">
            <h5>${projectAnalysisT("project-analysis-title", "Schedule analysis")}</h5>
            <div class="td-grid">
                <div><label>${projectAnalysisT("project-analysis-late-start", "Late start")}</label><span>${analysis.lateStart}</span></div>
                <div><label>${projectAnalysisT("project-analysis-late-finish", "Late finish")}</label><span>${analysis.lateFinish}</span></div>
                <div><label>${projectAnalysisT("project-analysis-total-float", "Total float")}</label><span>${projectDaysLabel(analysis.totalFloat)}</span></div>
                <div><label>${projectAnalysisT("project-analysis-free-float", "Free float")}</label><span>${projectDaysLabel(analysis.freeFloat)}</span></div>
                <div><label>${projectAnalysisT("project-analysis-elapsed-span", "Elapsed span")}</label><span>${projectDaysLabel(analysis.elapsedSpan)}</span></div>
            </div>
        </div>
    `;
}

window.projectDurationDays = projectDurationDays;
window.projectDaysLabel = projectDaysLabel;
window.projectDurationLabel = projectDurationLabel;
window.projectTaskAnalysis = projectTaskAnalysis;
window.projectAnalysisMarkup = projectAnalysisMarkup;
