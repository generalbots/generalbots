"use strict";

/*
 * #4269 — per-project working view state for Project navigation.
 *
 * Keeping revision, view, zoom, selection and focus per project makes the
 * return path deterministic and prevents a project switch from leaving stale
 * task-sheet selection, undo history or details from the previous schedule.
 */
(function (window, document) {
    var STORAGE_KEY = "gb-project-navigation-state";
    var memory = loadMemory();

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function escapeHtml(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    }

    function readStorage() {
        try {
            return window.sessionStorage ? window.sessionStorage.getItem(STORAGE_KEY) : null;
        } catch (error) {
            return null;
        }
    }

    function writeStorage(raw) {
        try {
            if (window.sessionStorage) window.sessionStorage.setItem(STORAGE_KEY, raw);
        } catch (error) { /* storage disabled */ }
    }

    function loadMemory() {
        var raw = readStorage();
        if (raw) {
            try {
                var parsed = JSON.parse(raw);
                if (parsed && typeof parsed === "object") {
                    if (!parsed.projects || typeof parsed.projects !== "object") parsed.projects = {};
                    return parsed;
                }
            } catch (error) { /* start clean */ }
        }
        return { lastProjectId: "", projects: {} };
    }

    function persistMemory() {
        try { writeStorage(JSON.stringify(memory)); } catch (error) { /* ignore */ }
    }

    function currentTask(taskId) {
        var tasks = Array.isArray(window.currentTasks) ? window.currentTasks : [];
        for (var i = 0; i < tasks.length; i += 1) {
            if (tasks[i] && String(tasks[i].id) === String(taskId)) return tasks[i];
        }
        return null;
    }

    function saveCurrentProjectView() {
        var id = window.currentProjectId;
        if (!id || !window.currentProjectData) return;
        if (typeof window.projectIsLoaded === "function" && !window.projectIsLoaded()) return;
        var sheet = window.ProjectTaskSheet;
        var state = sheet && sheet.state ? sheet.state : null;
        memory.projects[String(id)] = {
            revision: window.currentProjectData.revision != null ? Number(window.currentProjectData.revision) : null,
            view: typeof window.currentView === "string" ? window.currentView : "gantt",
            zoom: typeof window.currentZoom === "string" ? window.currentZoom : "week",
            selectedTaskId: state && state.selectedTaskId != null ? String(state.selectedTaskId) : "",
            selectedCol: state && state.selected && state.selected.col != null ? Number(state.selected.col) : 4,
            collapsed: state && state.collapsed ? Object.assign({}, state.collapsed) : {}
        };
        memory.lastProjectId = String(id);
        persistMemory();
    }

    function resetTaskSheetForProject() {
        var sheet = window.ProjectTaskSheet;
        var state = sheet && sheet.state ? sheet.state : null;
        if (state) {
            state.selectedTaskId = null;
            state.selectedIds = {};
            state.cellErrors = {};
            state.editing = null;
            state.undo = [];
            state.redo = [];
            state.anchorRow = null;
            state.lastImpact = null;
            state.selected = { row: 0, col: 4 };
            state.collapsed = {};
        }
        var panel = document.getElementById("task-details");
        if (panel) {
            panel.removeAttribute("data-task-id");
            panel.innerHTML = '<p class="empty-message" role="status">' +
                escapeHtml(t("project-select-task-details", "Select a task to view details")) + "</p>";
        }
        if (sheet && typeof sheet.render === "function" && Array.isArray(window.currentTasks)) {
            sheet.render(window.currentTasks);
        }
    }

    function taskLevel(task) {
        var level = Number(task && (task.outline_level != null ? task.outline_level : task.outlineLevel));
        return isFinite(level) && level > 0 ? Math.round(level) : 1;
    }

    function parentIdOf(task) {
        var parent = task && (task.parent_id != null ? task.parent_id : task.parentId);
        return parent == null || parent === "" ? "" : String(parent);
    }

    function ancestorIds(taskId) {
        var sheet = window.ProjectTaskSheet;
        var list = (sheet && sheet.state && Array.isArray(sheet.state.tasks) && sheet.state.tasks.length)
            ? sheet.state.tasks
            : (Array.isArray(window.currentTasks) ? window.currentTasks : []);
        var byId = {};
        var indexById = {};
        list.forEach(function (task, index) {
            if (!task || task.id == null) return;
            var id = String(task.id);
            byId[id] = task;
            indexById[id] = index;
        });
        var out = [];
        var seen = {};
        var current = String(taskId);
        seen[current] = true;
        while (byId[current]) {
            var parentId = parentIdOf(byId[current]);
            if (parentId && byId[parentId] && !seen[parentId]) {
                out.push(parentId);
                seen[parentId] = true;
                current = parentId;
                continue;
            }
            var level = taskLevel(byId[current]);
            var found = "";
            if (level > 1) {
                for (var i = indexById[current] - 1; i >= 0; i -= 1) {
                    var candidate = list[i];
                    var candidateId = candidate && candidate.id != null ? String(candidate.id) : "";
                    if (!candidateId || seen[candidateId]) continue;
                    if (taskLevel(candidate) < level) { found = candidateId; break; }
                }
            }
            if (!found) break;
            out.push(found);
            seen[found] = true;
            current = found;
        }
        return out;
    }

    function expandAncestors(taskId) {
        var sheet = window.ProjectTaskSheet;
        var state = sheet && sheet.state ? sheet.state : null;
        if (!state) return false;
        var changed = false;
        ancestorIds(taskId).forEach(function (id) {
            if (state.collapsed && state.collapsed[id]) {
                delete state.collapsed[id];
                changed = true;
            }
        });
        return changed;
    }

    function revealTask(taskId, options) {
        var opts = options || {};
        var id = String(taskId == null ? "" : taskId);
        if (!id || !currentTask(id)) return false;
        var sheet = window.ProjectTaskSheet;
        if (sheet && typeof sheet.selectTask === "function") {
            var state = sheet.state || {};
            if (opts.column != null && isFinite(Number(opts.column))) {
                if (!state.selected) state.selected = { row: 0, col: 4 };
                state.selected.col = Math.max(0, Math.round(Number(opts.column)));
            }
            if (state) {
                state.selectedIds = {};
                expandAncestors(id);
                if (state.collapsed) {
                    ancestorIds(id).forEach(function (ancestor) { delete state.collapsed[ancestor]; });
                }
            }
            if (typeof sheet.render === "function") sheet.render(window.currentTasks || []);
            sheet.selectTask(id, !!opts.focus);
        } else if (typeof window.showTaskDetail === "function") {
            window.showTaskDetail(id);
        }
        var chartRow = document.querySelector ? document.querySelector('.gantt-row[data-task-id="' +
            (window.CSS && typeof window.CSS.escape === "function" ? window.CSS.escape(id) : id) + '"]') : null;
        if (chartRow && typeof chartRow.scrollIntoView === "function") {
            try { chartRow.scrollIntoView({ block: "nearest" }); } catch (error) { /* older engines */ }
        }
        return true;
    }

    function restoreProjectView(projectId, focus) {
        var saved = memory.projects[String(projectId)];
        if (!saved) return false;
        if (saved.revision != null && isFinite(saved.revision) && window.currentProjectData &&
            (window.currentProjectData.revision == null ||
                Number(window.currentProjectData.revision) < saved.revision)) {
            window.currentProjectData.revision = saved.revision;
        }
        var sheet = window.ProjectTaskSheet;
        if (sheet && sheet.state && saved.collapsed && typeof saved.collapsed === "object") {
            sheet.state.collapsed = Object.assign({}, saved.collapsed);
        }
        if (saved.view && typeof window.switchView === "function") window.switchView(saved.view);
        if (saved.zoom && typeof window.zoomGantt === "function") window.zoomGantt(saved.zoom);
        if (saved.selectedTaskId && currentTask(saved.selectedTaskId)) {
            revealTask(saved.selectedTaskId, { focus: focus, column: saved.selectedCol });
        }
        return true;
    }

    window.ProjectNavigationView = {
        memory: function () { return memory; },
        saveCurrentProjectView: saveCurrentProjectView,
        resetTaskSheetForProject: resetTaskSheetForProject,
        revealTask: revealTask,
        restoreProjectView: restoreProjectView,
        currentTask: currentTask,
        ancestorIds: ancestorIds
    };
})(window, document);
