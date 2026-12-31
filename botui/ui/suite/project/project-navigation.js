"use strict";

/*
 * #4269 — one-shot Project deep links.
 *
 * A navigation request (project, optional task or milestone id) is consumed
 * once when the authorized target is ready. No timer retries: a stale request
 * can never reselect an earlier project or replace a later user choice.
 */
(function (window, document) {
    var listenerEpoch = 0;
    var navigateSeq = 0;
    var pendingKey = "";
    var appliedKey = "";
    var lastLoadedProjectId = "";
    var switchInfo = null;
    var booted = false;
    var view = window.ProjectNavigationView || null;

    function t(key, fallback, params) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    }

    function memoryData() {
        return view && typeof view.memory === "function" ? view.memory() : { lastProjectId: "", projects: {} };
    }

    function normalizeParams(raw) {
        var source = raw || {};
        var projectId = source.project_id || source.projectId || "";
        var taskId = source.task_id || source.taskId || "";
        var milestoneId = source.milestone_id || source.milestoneId || "";
        return {
            project_id: projectId ? String(projectId) : "",
            task_id: taskId ? String(taskId) : "",
            milestone_id: milestoneId ? String(milestoneId) : "",
            restore_only: source.restore_only === true
        };
    }

    function queryParams() {
        try {
            var query = new URLSearchParams(window.location.search);
            return normalizeParams({
                project_id: query.get("project_id") || "",
                task_id: query.get("task_id") || "",
                milestone_id: query.get("milestone_id") || ""
            });
        } catch (error) {
            return normalizeParams({});
        }
    }

    function bootParams() {
        var globalParams = normalizeParams(window.__gbAppParams__ || {});
        var query = queryParams();
        return {
            project_id: globalParams.project_id || query.project_id,
            task_id: globalParams.task_id || query.task_id,
            milestone_id: globalParams.milestone_id || query.milestone_id,
            restore_only: false
        };
    }

    function eventParams(raw) {
        var query = queryParams();
        var event = normalizeParams(raw || {});
        return {
            project_id: event.project_id || query.project_id,
            task_id: event.task_id || query.task_id,
            milestone_id: event.milestone_id || query.milestone_id,
            restore_only: false
        };
    }

    function requestKey(params) {
        return [params.project_id, params.task_id, params.milestone_id].join("|");
    }

    function targetTaskId(params) {
        return params.task_id || params.milestone_id || "";
    }

    function hasTarget(params) {
        return !!(params.project_id || params.task_id || params.milestone_id);
    }

    function noticeElement() {
        return document.getElementById("project-navigation-notice");
    }

    function clearNotice() {
        var notice = noticeElement();
        if (!notice) return;
        notice.textContent = "";
        notice.removeAttribute("data-tone");
        notice.setAttribute("hidden", "hidden");
        notice.hidden = true;
    }

    function showNotice(key, fallback, tone) {
        var notice = noticeElement();
        var message = t(key, fallback);
        if (!notice) {
            if (typeof window.projectAlert === "function") window.projectAlert(message);
            return;
        }
        notice.textContent = message;
        notice.setAttribute("data-tone", tone || "warning");
        notice.removeAttribute("hidden");
        notice.hidden = false;
    }

    function showRouteNotice(reason) {
        if (reason === "filtered") {
            showNotice("project-link-filtered",
                "That task or milestone is hidden by the current filters.");
        } else if (reason === "archived") {
            showNotice("project-link-archived",
                "That task or milestone is archived.");
        } else if (reason === "inaccessible") {
            showNotice("project-link-inaccessible",
                "You cannot open that task or milestone.");
        } else if (reason === "removed" || reason === "not-found") {
            showNotice("project-link-removed",
                "That task or milestone is no longer in this project.");
        }
    }

    function reasonForStatus(status) {
        if (status === 401 || status === 403) return "inaccessible";
        if (status === 404) return "removed";
        if (status === 410) return "archived";
        return "failed";
    }

    function taskArchived(task) {
        if (!task || typeof task !== "object") return false;
        return !!(task.archived_at || task.archived === true || task.archived === "true" ||
            task.deleted_at || task.removed_at ||
            String(task.status_lifecycle || "").toLowerCase() === "archived");
    }

    function taskHiddenByFilter(task) {
        if (!task) return false;
        var milestones = document.getElementById("show-milestones");
        var isMilestone = !!(task.is_milestone || task.isMilestone ||
            String(task.task_type || task.taskType || "").toLowerCase() === "milestone");
        return !!(isMilestone && milestones && !milestones.checked);
    }

    function currentTask(taskId) {
        if (view && typeof view.currentTask === "function") return view.currentTask(taskId);
        return null;
    }

    function taskFromLookup(payload) {
        if (!payload || typeof payload !== "object") return null;
        if (payload.project_id) return payload;
        if (payload.task && payload.task.project_id) return payload.task;
        return null;
    }

    async function lookupTask(taskId) {
        try {
            var response = await fetch("/api/project-tasks/" + encodeURIComponent(taskId), {
                headers: { Accept: "application/json" },
                credentials: "same-origin"
            });
            if (!response.ok) {
                return { ok: false, status: response.status, reason: reasonForStatus(response.status) };
            }
            var payload = await response.json().catch(function () { return null; });
            var task = taskFromLookup(payload);
            if (!task) return { ok: false, status: response.status, reason: "removed" };
            return { ok: true, task: task };
        } catch (error) {
            return { ok: false, status: 0, reason: "failed" };
        }
    }

    function cancelNavigation() {
        navigateSeq += 1;
        pendingKey = "";
    }

    async function navigate(params, token, key) {
        var projectId = params.project_id;
        var targetId = targetTaskId(params);
        if (!hasTarget(params)) return false;
        clearNotice();
        if (!projectId && targetId) {
            var lookup = await lookupTask(targetId);
            if (token !== navigateSeq) return false;
            if (!lookup.ok) {
                if (lookup.reason !== "failed") showRouteNotice(lookup.reason);
                return false;
            }
            if (taskArchived(lookup.task)) {
                showRouteNotice("archived");
                return false;
            }
            projectId = String(lookup.task.project_id || "");
            if (!projectId) {
                showRouteNotice("removed");
                return false;
            }
        }
        if (!projectId) return false;
        if (typeof window.selectProject !== "function") return false;
        try {
            await window.selectProject(projectId, {
                fromNavigation: true,
                navigationTaskId: targetId
            });
        } catch (error) { /* loadProjectData reports its own failure */ }
        if (token !== navigateSeq) return false;
        var loaded = typeof window.projectIsLoaded === "function" && window.projectIsLoaded() &&
            String(window.currentProjectId) === String(projectId);
        if (!loaded) {
            var failure = typeof window.projectLoadFailure !== "undefined" ? window.projectLoadFailure : null;
            var reason = failure && String(failure.projectId) === String(projectId)
                ? failure.reason : "failed";
            if (reason === "archived" || reason === "removed" || reason === "inaccessible") {
                showRouteNotice(reason);
            }
            return false;
        }
        if (targetId) {
            var task = currentTask(targetId);
            if (!task) {
                var existing = await lookupTask(targetId);
                if (token !== navigateSeq) return false;
                if (!existing.ok) {
                    if (existing.reason !== "failed") showRouteNotice(existing.reason);
                    return false;
                }
                if (taskArchived(existing.task)) {
                    showRouteNotice("archived");
                    return false;
                }
                if (String(existing.task.project_id || "") !== String(projectId)) {
                    showRouteNotice("removed");
                    return false;
                }
                showRouteNotice("filtered");
                return false;
            }
            if (taskArchived(task)) {
                showRouteNotice("archived");
                return false;
            }
            if (taskHiddenByFilter(task)) {
                showRouteNotice("filtered");
                return false;
            }
            if (!view || typeof view.revealTask !== "function" || !view.revealTask(targetId, { focus: true })) {
                showRouteNotice("removed");
                return false;
            }
        }
        if (key) appliedKey = key;
        return true;
    }

    function startNavigation(params, source) {
        var key = requestKey(params);
        if (!hasTarget(params)) return;
        if (key && key === pendingKey) return;
        var sheet = window.ProjectTaskSheet;
        var selected = sheet && sheet.state ? sheet.state.selectedTaskId : "";
        var duplicate = key && key === appliedKey &&
            String(window.currentProjectId || "") === String(params.project_id || window.currentProjectId || "") &&
            String(selected || "") === String(targetTaskId(params) || selected || "");
        if (duplicate && !params.restore_only) return;
        var token = ++navigateSeq;
        pendingKey = key;
        Promise.resolve(navigate(params, token, key)).then(function (applied) {
            if (token !== navigateSeq) return;
            pendingKey = "";
            if (applied && key) appliedKey = key;
        }).catch(function (error) {
            if (token !== navigateSeq) return;
            pendingKey = "";
            if (window.gbLogError) window.gbLogError(error, "ProjectNavigation." + source);
            else if (window.console && console.error) console.error("Project navigation failed:", error);
        });
    }

    function beforeSelect(projectId, options) {
        var opts = options || {};
        if (!opts.fromNavigation) cancelNavigation();
        if (view && typeof view.saveCurrentProjectView === "function") view.saveCurrentProjectView();
        switchInfo = {
            changed: String(projectId == null ? "" : projectId) !== String(window.currentProjectId || ""),
            fromNavigation: !!opts.fromNavigation,
            targetTaskId: opts.navigationTaskId ? String(opts.navigationTaskId) : ""
        };
    }

    function afterLoad(projectId, options) {
        var id = String(projectId == null ? "" : projectId);
        if (String(window.currentProjectId || "") !== id) return;
        if (typeof window.projectIsLoaded === "function" && !window.projectIsLoaded()) return;
        var opts = options || {};
        var changed = switchInfo ? switchInfo.changed : id !== lastLoadedProjectId;
        var fromNavigation = !!(opts.fromNavigation || (switchInfo && switchInfo.fromNavigation));
        var navigationTarget = opts.navigationTaskId || (switchInfo && switchInfo.targetTaskId) || "";
        if (changed) {
            if (view && typeof view.resetTaskSheetForProject === "function") view.resetTaskSheetForProject();
            var restored = view && typeof view.restoreProjectView === "function"
                ? view.restoreProjectView(id, !fromNavigation || !navigationTarget) : false;
            if (!fromNavigation && !restored) {
                if (typeof window.switchView === "function") window.switchView("gantt");
                if (typeof window.zoomGantt === "function") window.zoomGantt("week");
            }
        } else if (fromNavigation && !navigationTarget) {
            if (view && typeof view.restoreProjectView === "function") view.restoreProjectView(id, true);
        }
        lastLoadedProjectId = id;
        switchInfo = null;
    }

    function isProjectWindow(appId) {
        var value = String(appId || "");
        return value === "project" || value.indexOf("project-") === 0;
    }

    function hostWindowId() {
        var root = document.querySelector ? document.querySelector(".project-app") : null;
        var win = root && root.closest ? root.closest(".window-element, .window-element-glass, .window") : null;
        return win && win.id ? win.id.replace(/^window-/, "") : "";
    }

    function onDeepLink(event) {
        var detail = event && event.detail ? event.detail : {};
        if (detail.appId && !isProjectWindow(detail.appId)) return;
        var params = eventParams(detail.params || {});
        if (!hasTarget(params)) return;
        startNavigation(params, "event");
    }

    function onWindowClose(event) {
        var id = event && event.detail ? String(event.detail.id || "") : "";
        var host = hostWindowId();
        if (host) {
            if (id && id !== host) return;
        } else if (id) {
            return;
        }
        if (window.ProjectGrowthPreview) window.ProjectGrowthPreview.dispose();
        if (view && typeof view.saveCurrentProjectView === "function") view.saveCurrentProjectView();
        cancelNavigation();
    }

    function onPageHide() {
        if (view && typeof view.saveCurrentProjectView === "function") view.saveCurrentProjectView();
    }

    function boot() {
        if (booted) return;
        booted = true;
        if (window.__gbAppParams__?.preview === "wbs" ||
            new URLSearchParams(window.location?.search || "").get("preview") === "wbs") return;
        var params = bootParams();
        if (hasTarget(params)) {
            startNavigation(params, "boot");
            return;
        }
        var memory = memoryData();
        if (memory.lastProjectId) {
            startNavigation({
                project_id: String(memory.lastProjectId),
                task_id: "",
                milestone_id: "",
                restore_only: true
            }, "restore");
        }
    }

    function dispose() {
        document.removeEventListener("gb:deep-link", onDeepLink);
        document.removeEventListener("gb-window-close", onWindowClose);
        if (window.removeEventListener) window.removeEventListener("pagehide", onPageHide);
        cancelNavigation();
    }

    if (window.ProjectNavigation && typeof window.ProjectNavigation.dispose === "function") {
        try { window.ProjectNavigation.dispose(); } catch (error) { /* stale instance */ }
    }
    listenerEpoch += 1;
    document.addEventListener("gb:deep-link", onDeepLink);
    document.addEventListener("gb-window-close", onWindowClose);
    if (window.addEventListener) window.addEventListener("pagehide", onPageHide);

    window.ProjectNavigation = {
        boot: boot,
        beforeSelect: beforeSelect,
        afterLoad: afterLoad,
        revealTask: function (taskId, options) {
            return !!(view && typeof view.revealTask === "function" && view.revealTask(taskId, options));
        },
        saveCurrentProjectView: function () {
            if (view && typeof view.saveCurrentProjectView === "function") view.saveCurrentProjectView();
        },
        cancelNavigation: cancelNavigation,
        dispose: dispose,
        state: function () {
            return {
                memory: memoryData(),
                pendingKey: pendingKey,
                appliedKey: appliedKey,
                navigateSeq: navigateSeq,
                listenerEpoch: listenerEpoch
            };
        }
    };
})(window, document);
