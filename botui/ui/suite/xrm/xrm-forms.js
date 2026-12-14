"use strict";
/* #3327 / #3330 — fill/submit executor for the visible Browser tab.
   The autopilot fills and hands off; submission is an explicit human action.
   This module applies the server execution plan, never auto-checks consent and
   never submits without a confirmation. */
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

    function runIdOf(task) {
        var payload = task && task.payload ? task.payload : {};
        return payload.run_id || "";
    }

    function sessionIdOf(task) {
        return (task && task.browser_session_id) || "";
    }

    function browserHeaders(capability) {
        return capability ? { "X-Browser-Capability": capability } : {};
    }

    var CAPABILITY_PREFIX = "xrm-browser-capability:";

    function rememberCapability(sessionId, capability) {
        if (!sessionId || !capability) return "";
        try { window.sessionStorage.setItem(CAPABILITY_PREFIX + sessionId, capability); }
        catch (_) { return capability; }
        return capability;
    }

    function capabilityFor(sessionId) {
        if (!sessionId) return "";
        try { return window.sessionStorage.getItem(CAPABILITY_PREFIX + sessionId) || ""; }
        catch (_) { return ""; }
    }

    function applyStep(sessionId, capability, step) {
        if (!step || step.op !== "fill" || !step.selector || typeof step.text !== "string") {
            return Promise.resolve();
        }
        return api("/api/browser/session/" + encodeURIComponent(sessionId) + "/fill", {
            method: "POST",
            headers: browserHeaders(capability),
            body: JSON.stringify({ selector: step.selector, text: step.text })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-fill-failed", "Could not fill the form"));
        });
    }

    function applySteps(sessionId, capability, steps) {
        return (steps || []).reduce(function(pending, step) {
            return pending.then(function() { return applyStep(sessionId, capability, step); });
        }, Promise.resolve());
    }

    function clickSubmit(sessionId, capability, selector) {
        return api("/api/browser/session/" + encodeURIComponent(sessionId) + "/click", {
            method: "POST",
            headers: browserHeaders(capability),
            body: JSON.stringify({ selector: selector })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-submit-failed", "Could not submit the form"));
        });
    }

    function askConfirmation(message) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return window.GBModal.confirm(message, { destructive: false });
        }
        return Promise.resolve(false);
    }

    function recordRunOutcome(task, submitted, extraEvidence) {
        var runId = runIdOf(task);
        if (!runId) {
            return Promise.reject(new Error(t("xrm-task-no-run", "This task has no fill run")));
        }
        var payload = task && task.payload ? task.payload : {};
        var evidence = Object.assign({
            url: taskUrl(task),
            browser_session_id: sessionIdOf(task) || null,
            screenshot_url: payload.screenshot_url || null,
            confirmed_in: "browser"
        }, extraEvidence || {});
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
    }

    window.xrmConfirmRun = function(task, submitted) {
        var message = submitted
            ? t("xrm-task-confirm-submit", "Mark this form as submitted?")
            : t("xrm-task-confirm-failed", "Mark this form as not submitted?");
        var asked = askConfirmation(message);
        return asked.then(function (confirmed) {
            if (!confirmed) return null;
            return recordRunOutcome(task, submitted, {});
        });
    };

    /* Fill the visible tab from the server plan and, only when explicitly asked,
       submit through the page's own submit control after a human confirmation. */
    window.xrmExecuteRun = function(task, options) {
        var opts = options || {};
        var runId = runIdOf(task);
        var sessionId = opts.sessionId || sessionIdOf(task);
        if (!runId) return Promise.reject(new Error(t("xrm-task-no-run", "This task has no fill run")));
        if (!sessionId) return Promise.reject(new Error(t("xrm-task-no-session", "Open the form in the Browser first")));
        return api("/api/xrm/forms/runs/" + encodeURIComponent(runId) + "/execute", { method: "POST" })
            .then(function(response) {
                if (!response.ok) throw new Error(t("xrm-task-fill-failed", "Could not fill the form"));
                return response.json();
            })
            .then(function(plan) {
                return applySteps(sessionId, opts.capability, plan.steps).then(function() {
                    return plan;
                });
            })
            .then(function(plan) {
                if (!opts.submit) return { plan: plan, submitted: false };
                var submit = plan.submit || {};
                if (!submit.allowed) {
                    var reasons = submit.reasons && submit.reasons.length ? submit.reasons.join("; ") : "";
                    throw new Error(t("xrm-task-submit-blocked", "This form is not ready to submit") +
                        (reasons ? ": " + reasons : ""));
                }
                return askConfirmation(t("xrm-task-submit-confirm",
                        "Fill the page and submit it in the Browser? Check consent first."))
                    .then(function (confirmed) {
                        if (!confirmed) {
                            return { plan: plan, submitted: false, cancelled: true };
                        }
                        if (!plan.submit_selector) {
                            throw new Error(t("xrm-task-no-submit-control", "Could not find the submit button"));
                        }
                        return clickSubmit(sessionId, opts.capability, plan.submit_selector)
                            .then(function() {
                                return recordRunOutcome(task, true, {
                                    submitted_in: "browser",
                                    submit_selector: plan.submit_selector
                                });
                            })
                            .then(function(result) {
                                return { plan: plan, submitted: true, result: result };
                            });
                    });
            });
    };

    window.xrmSubmitRun = function(task) {
        return window.xrmExecuteRun(task, {
            submit: true,
            capability: capabilityFor(sessionIdOf(task))
        });
    };

    function autofill(task, sessionId, capability) {
        return window.xrmExecuteRun(task, {
            sessionId: sessionId,
            submit: false,
            capability: capability
        }).catch(function() { return null; });
    }

    window.xrmOpenInBrowser = function(task) {
        var url = taskUrl(task);
        if (!url) {
            return Promise.reject(new Error(t("xrm-task-no-url", "This task has no URL")));
        }
        var openTab = function(sessionId, capability) {
            var target = "/suite/browser/browser.html?session_id=" +
                encodeURIComponent(sessionId) + "&url=" + encodeURIComponent(url);
            var opened = window.open(target, "_blank", "noopener");
            if (opened && typeof opened.focus === "function") opened.focus();
            if (typeof window.loadXrmTasks === "function") window.loadXrmTasks();
            return { sessionId: sessionId, capability: capability };
        };
        if (task.browser_session_id) {
            var existingCapability = capabilityFor(task.browser_session_id);
            return api("/api/xrm/tasks/" + encodeURIComponent(task.id) + "/claim", {
                method: "POST",
                body: JSON.stringify({ browser_session_id: task.browser_session_id })
            }).then(function() { return openTab(task.browser_session_id, existingCapability); })
              .then(function(active) { return autofill(task, active.sessionId, active.capability); });
        }
        return api("/api/browser/session", {
            method: "POST",
            body: JSON.stringify({ headless: false, url: url })
        }).then(function(response) {
            if (!response.ok) throw new Error(t("xrm-task-open-failed", "Could not open the Browser"));
            return response.json();
        }).then(function(session) {
            var sessionId = session && session.id ? session.id : "";
            var capability = rememberCapability(sessionId, session && session.capability);
            return api("/api/xrm/tasks/" + encodeURIComponent(task.id) + "/claim", {
                method: "POST",
                body: JSON.stringify({ browser_session_id: sessionId })
            }).then(function() { return openTab(sessionId, capability); })
              .then(function(active) { return autofill(task, active.sessionId, active.capability); });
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
