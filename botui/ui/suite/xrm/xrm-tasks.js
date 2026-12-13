"use strict";
/* #3331 — the XRM "Needs you" queue. Lists human_review/form tasks with the
   exact blocker list, the proposed field map and a visible Browser deep link. */
(function() {
    var TASK_TYPES = ["human_review", "form"];
    var state = { tasks: [] };

    function t(key, fallback) {
        return (typeof window.gbT === "function") ? window.gbT(key, fallback) : fallback;
    }

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function pretty(value) {
        try {
            return JSON.stringify(value == null ? {} : value, null, 2);
        } catch (_) {
            return "{}";
        }
    }

    function api(url, options) {
        var headers = { "Content-Type": "application/json" };
        if (window.authHeaders) headers = window.authHeaders(headers);
        return fetch(url, Object.assign({ headers: headers, credentials: "same-origin" }, options || {}));
    }

    function injectView() {
        if (document.getElementById("xrm-tasks-view")) return;
        var container = document.querySelector(".xrm-container");
        if (!container) return;
        container.insertAdjacentHTML("beforeend",
            '<div id="xrm-tasks-view" class="xrm-view gb-pane gb-pane-primary">' +
                '<div class="xrm-list-header"><div class="list-filters">' +
                    '<h2 data-i18n="xrm-tasks">' + esc(t("xrm-tasks", "Needs you")) + "</h2>" +
                    '<button type="button" class="btn-secondary" id="xrm-tasks-refresh" data-i18n="xrm-task-refresh">' +
                        esc(t("xrm-task-refresh", "Refresh")) + "</button>" +
                    '<span id="xrm-tasks-result" class="xrm-bulk-result" role="status" aria-live="polite" aria-atomic="true"></span>' +
                "</div></div>" +
                '<div id="xrm-tasks-list" class="xrm-tasks-list" role="status" aria-live="polite" aria-atomic="true"></div>' +
            "</div>"
        );
        var refresh = document.getElementById("xrm-tasks-refresh");
        if (refresh) refresh.addEventListener("click", function() { loadTasks(); });
        var list = document.getElementById("xrm-tasks-list");
        if (list) list.addEventListener("click", onAction);
    }

    function result(text) {
        var el = document.getElementById("xrm-tasks-result");
        if (el) el.textContent = text || "";
    }

    function render() {
        var list = document.getElementById("xrm-tasks-list");
        if (!list) return;
        if (!state.tasks.length) {
            list.innerHTML = '<div class="gb-state gb-state-empty"><span class="gb-state-msg">' +
                esc(t("xrm-tasks-empty", "No form tasks need you right now")) + "</span></div>";
            return;
        }
        list.innerHTML = state.tasks.map(function(task) {
            var payload = task.payload || {};
            var blocker = task.blocker || task.reason || "";
            var mapJson = pretty(payload.field_map || {});
            var evidenceJson = pretty(task.evidence || {});
            var openLabel = task.browser_session_id
                ? t("xrm-task-focus-browser", "Focus in Browser")
                : t("xrm-task-open-browser", "Open in Browser");
            var canSubmit = !!payload.run_id && task.status !== "blocked";
            return '<article class="xrm-task-card" data-task-id="' + esc(task.id) + '">' +
                "<header><h3>" + esc(task.title || task.task_key) + "</h3>" +
                    '<span class="xrm-task-status" data-status="' + esc(task.status) + '">' + esc(task.status) + "</span></header>" +
                '<p class="xrm-task-meta">' + esc(task.task_type) + " · " + esc(task.lane || "-") + "</p>" +
                (blocker ? '<p class="xrm-task-blocker"><strong>' + esc(t("xrm-task-blocker", "Blocker")) + ":</strong> " + esc(blocker) + "</p>" : "") +
                "<details><summary>" + esc(t("xrm-task-proposed-map", "Proposed map")) + "</summary><pre>" + esc(mapJson) + "</pre></details>" +
                "<details><summary>" + esc(t("xrm-task-evidence", "Evidence")) + "</summary><pre>" + esc(evidenceJson) + "</pre></details>" +
                '<div class="xrm-task-actions">' +
                    '<button type="button" class="btn-primary" data-action="open">' + esc(openLabel) + "</button>" +
                    (canSubmit
                        ? '<button type="button" class="btn-secondary" data-action="fill-submit">' +
                            esc(t("xrm-task-fill-submit", "Fill and submit")) + "</button>"
                        : "") +
                    '<button type="button" class="btn-secondary" data-action="submitted">' + esc(t("xrm-task-submitted", "Submitted")) + "</button>" +
                    '<button type="button" class="btn-secondary" data-action="failed">' + esc(t("xrm-task-failed", "Not submitted")) + "</button>" +
                    '<button type="button" class="btn-secondary" data-action="done">' + esc(t("xrm-task-mark-done", "Mark done")) + "</button>" +
                "</div></article>";
        }).join("");
    }

    function loadTasks() {
        injectView();
        result(t("xrm-loading", "Loading…"));
        return api("/api/xrm/tasks").then(function(response) {
            if (!response.ok) throw new Error(t("xrm-load-failed", "Could not load records"));
            return response.json();
        }).then(function(rows) {
            state.tasks = (rows || []).filter(function(task) {
                return TASK_TYPES.indexOf(task.task_type) !== -1 && task.status !== "done";
            });
            result("");
            render();
        }).catch(function() {
            result(t("xrm-load-failed", "Could not load records"));
        });
    }

    function taskById(id) {
        return state.tasks.find(function(task) { return task.id === id; });
    }

    function onAction(event) {
        var button = event.target.closest("button[data-action]");
        if (!button) return;
        var card = button.closest("[data-task-id]");
        var task = card ? taskById(card.getAttribute("data-task-id")) : null;
        if (!task) return;
        var action = button.getAttribute("data-action");
        var pending;
        if (action === "open" && window.xrmOpenInBrowser) {
            pending = window.xrmOpenInBrowser(task);
        } else if (action === "fill-submit" && window.xrmSubmitRun) {
            pending = window.xrmSubmitRun(task);
        } else if (action === "submitted" && window.xrmConfirmRun) {
            pending = window.xrmConfirmRun(task, true);
        } else if (action === "failed" && window.xrmConfirmRun) {
            pending = window.xrmConfirmRun(task, false);
        } else if (action === "done" && window.xrmMarkTaskDone) {
            pending = window.xrmMarkTaskDone(task);
        }
        if (pending && pending.catch) {
            pending.catch(function(error) {
                result(error && error.message ? error.message : t("xrm-load-failed", "Could not load records"));
            });
        }
    }

    window.loadXrmTasks = function() {
        injectView();
        return loadTasks();
    };

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", injectView);
    } else {
        injectView();
    }
})();
