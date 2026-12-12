"use strict";
/* #3331 — open a human-review form in a visible Browser tab and record the
   human outcome. Never submits automatically. */
(function() {
    function t(key, fallback) {
        return (typeof window.gbT === "function") ? window.gbT(key, fallback) : fallback;
    }

    function api(url, options) {
        var headers = Object.assign({ "Content-Type": "application/json" },
            (options && options.headers) || {});
        if (window.authHeaders) headers = window.authHeaders(headers);
        return fetch(url, Object.assign({ credentials: "same-origin" }, options || {}, { headers: headers }));
    }

    function taskUrl(task) {
        var payload = task && task.payload ? task.payload : {};
        return payload.url || (payload.programme_form && payload.programme_form.url) || "";
    }


    function autofill(task, sessionId, capability) {
        var payload = task && task.payload ? task.payload : {};
        var runId = payload.run_id;
        if (!runId || !sessionId) return Promise.resolve(null);
        return new Promise(function(resolve) { setTimeout(resolve, 2000); })
            .then(function() {
                return api("/api/xrm/forms/runs/" + encodeURIComponent(runId) + "/fill-plan");
            })
            .then(function(response) {
                if (!response.ok) return null;
                return response.json();
            })
            .then(function(plan) {
                var fields = plan && plan.fields ? plan.fields : [];
                return fields.reduce(function(pending, field) {
                    return pending.then(function() {
                        return api("/api/browser/session/" + encodeURIComponent(sessionId) + "/fill", {
                            method: "POST",
                            headers: capability ? { "X-Browser-Capability": capability } : {},
                            body: JSON.stringify({ selector: field.selector, text: field.text })
                        }).catch(function() { return null; });
                    });
                }, Promise.resolve());
            })
            .catch(function() { return null; });
    }

    window.xrmOpenInBrowser = function(task) {
        var url = taskUrl(task);
        if (!url) {
            return Promise.reject(new Error(t("xrm-task-no-url", "This task has no URL")));
        }
        var openTab = function(sessionId) {
            var target = "/suite/browser/browser.html?session_id=" +
                encodeURIComponent(sessionId) + "&url=" + encodeURIComponent(url);
            var opened = window.open(target, "_blank", "noopener");
            if (opened && typeof opened.focus === "function") opened.focus();
            if (typeof window.loadXrmTasks === "function") window.loadXrmTasks();
            return sessionId;
        };
        if (task.browser_session_id) {
            return api("/api/xrm/tasks/" + encodeURIComponent(task.id) + "/claim", {
                method: "POST",
                body: JSON.stringify({ browser_session_id: task.browser_session_id })
            }).then(function() { return openTab(task.browser_session_id); })
              .then(function(sessionId) { return autofill(task, sessionId); });
        }
        return api("/api/browser/session", {
            method: "POST",
            body: JSON.stringify({ headless: false, url: url })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-open-failed", "Could not open the Browser"));
            return response.json();
        }).then(function(session) {
            var sessionId = session && session.id ? session.id : "";
            return api("/api/xrm/tasks/" + encodeURIComponent(task.id) + "/claim", {
                method: "POST",
                body: JSON.stringify({ browser_session_id: sessionId })
            }).then(function() { return openTab(sessionId); })
              .then(function(active) { return autofill(task, active); });
        });
    };

    window.xrmConfirmRun = function(task, submitted) {
        var payload = task && task.payload ? task.payload : {};
        var runId = payload.run_id;
        if (!runId) {
            return Promise.reject(new Error(t("xrm-task-no-run", "This task has no fill run")));
        }
        var message = submitted
            ? t("xrm-task-confirm-submit", "Mark this form as submitted?")
            : t("xrm-task-confirm-failed", "Mark this form as not submitted?");
        if (!window.confirm(message)) return Promise.resolve(null);
        var evidence = {
            url: taskUrl(task),
            browser_session_id: task.browser_session_id || null,
            screenshot_url: payload.screenshot_url || null,
            confirmed_in: "browser"
        };
        return api("/api/xrm/forms/runs/" + encodeURIComponent(runId) + "/confirm", {
            method: "POST",
            body: JSON.stringify({
                submitted: submitted,
                field_map: payload.field_map || {},
                evidence: evidence
            })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-record-failed", "Could not record the outcome"));
            return response.json();
        }).then(function(result) {
            if (typeof window.loadXrmTasks === "function") window.loadXrmTasks();
            return result;
        });
    };

    window.xrmMarkTaskDone = function(task) {
        return api("/api/xrm/tasks/" + encodeURIComponent(task.id) + "/done", {
            method: "POST",
            body: JSON.stringify({
                evidence: {
                    url: taskUrl(task),
                    confirmed_in: "browser",
                    browser_session_id: task.browser_session_id || null
                }
            })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-done-failed", "Could not complete the task"));
            if (typeof window.loadXrmTasks === "function") window.loadXrmTasks();
            return response.json();
        });
    };
})();
