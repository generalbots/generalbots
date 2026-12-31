"use strict";
/* #3331 — the XRM "Needs you" queue. Lists human_review/form tasks with the
   exact blocker list, the proposed field map and a visible Browser deep link. */
(function() {
    var TASK_TYPES = ["human_review", "form"];
    var states = new WeakMap();
    function stateFor(root) {
        var state = states.get(root);
        if (!state) { state = { tasks: [], generation: 0 }; states.set(root, state); }
        return state;
    }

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

    function injectView(container) {
        if (!container || container.querySelector("#xrm-tasks-view")) return;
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
        var refresh = container.querySelector("#xrm-tasks-refresh");
        if (refresh) refresh.addEventListener("click", function() { loadTasks(container); });
        var list = container.querySelector("#xrm-tasks-list");
        if (list) list.addEventListener("click", function(event) { onAction(event, container); });
    }

    function result(root, text) {
        var el = root.querySelector("#xrm-tasks-result");
        if (el) el.textContent = text || "";
    }

    function render(root) {
        var list = root.querySelector("#xrm-tasks-list");
        var state = stateFor(root);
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

    function loadTasks(root) {
        injectView(root);
        var state = stateFor(root);
        var generation = ++state.generation;
        result(root, t("xrm-loading", "Loading…"));
        return api("/api/xrm/tasks").then(function(response) {
            if (!response.ok) throw new Error(t("xrm-load-failed", "Could not load records"));
            return response.json();
        }).then(function(rows) {
            if (generation !== state.generation || !root.isConnected) return;
            state.tasks = (rows || []).filter(function(task) {
                return TASK_TYPES.indexOf(task.task_type) !== -1 && task.status !== "done";
            });
            result(root, "");
            render(root);
        }).catch(function() {
            if (generation === state.generation && root.isConnected) result(root, t("xrm-load-failed", "Could not load records"));
        });
    }

    function taskById(root, id) {
        return stateFor(root).tasks.find(function(task) { return task.id === id; });
    }

    function onAction(event, root) {
        var button = event.target.closest("button[data-action]");
        if (!button) return;
        var card = button.closest("[data-task-id]");
        var task = card ? taskById(root, card.getAttribute("data-task-id")) : null;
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
                result(root, error && error.message ? error.message : t("xrm-load-failed", "Could not load records"));
            });
        }
    }

    window.loadXrmTasks = function(root) {
        root = root || document.querySelector(".xrm-container");
        if (!root) return;
        injectView(root);
        return loadTasks(root);
    };

    if (document.readyState !== "loading") {
        var root = document.querySelector(".xrm-container");
        if (root) injectView(root);
    }
})();
