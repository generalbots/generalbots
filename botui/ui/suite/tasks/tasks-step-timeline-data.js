"use strict";
/* #3488 — task/manifest loading and step normalization for the timeline. */
(function (window) {
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = String(fallback == null ? key : fallback);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function headers() {
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      return window.GBShared.auth.headers({ "Content-Type": "application/json" });
    }
    var out = { "Content-Type": "application/json" };
    try {
      var token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token");
      if (token) out.Authorization = "Bearer " + token;
    } catch (error) { /* cookie-only session */ }
    return out;
  }

  function request(url, options) {
    return fetch(url, Object.assign({ credentials: "same-origin", headers: headers() }, options || {}))
      .then(function (response) {
        return response.json().catch(function () { return {}; }).then(function (body) {
          if (!response.ok) throw new Error(body.error || t("tasks-step-unavailable", "This task is no longer available."));
          return body;
        });
      });
  }

  function fetchTask(taskId) {
    return request("/api/tasks/" + encodeURIComponent(taskId)).then(function (body) { return body.task || body; });
  }

  function fetchManifest(taskId) {
    return request("/api/tasks/" + encodeURIComponent(taskId) + "/manifest")
      .then(function (body) { return body.manifest || null; })
      .catch(function () { return null; });
  }

  function stepStatus(step) {
    return String((step && (step.status || step.state)) || "pending").toLowerCase();
  }

  function isDone(status) {
    return status === "completed" || status === "complete" || status === "done" ||
      status === "ok" || status === "success" || status === "resolved";
  }

  function isBlocked(status) {
    return status === "blocked" || status === "failed" || status === "error" ||
      status === "awaiting" || status === "waiting" || status === "pending_approval";
  }

  function pushStep(out, item, group, step, index) {
    out.push({
      id: String(group || "item") + "::" + String((step && step.name) || (step && step.id) || index),
      group: group || "",
      name: (step && step.name) || t("tasks-step", "Step"),
      status: stepStatus(step),
      detail: (step && (step.detail || step.reason)) || "",
      deps: (step && (step.depends_on || step.dependencies)) || [],
      duration: step && step.duration_seconds,
      decision: step && step.decision
    });
  }

  function collectSteps(manifest) {
    var out = [];
    if (!manifest) return out;
    if (Array.isArray(manifest.items)) {
      manifest.items.forEach(function (item) {
        var steps = Array.isArray(item.steps) ? item.steps : [];
        steps.forEach(function (step, index) { pushStep(out, item, item.name, step, index); });
        if (!steps.length) pushStep(out, item, "", item, 0);
      });
    }
    (manifest.sections || []).forEach(function (section) {
      var groups = [section].concat(section.children || []);
      groups.forEach(function (group) {
        (group.item_groups || []).concat(group.items || []).forEach(function (item, index) {
          pushStep(out, item, group.name || section.name, item, index);
        });
      });
    });
    return out;
  }

  function firstBlocked(steps, task, manifest) {
    for (var i = 0; i < steps.length; i++) {
      if (isBlocked(steps[i].status)) return steps[i];
    }
    if (task && isBlocked(String(task.status || "").toLowerCase())) {
      var current = (manifest && manifest.current_status) || {};
      return {
        id: "current",
        group: "",
        name: current.title || task.title || t("tasks-step-blocked-title", "Blocked step"),
        status: "blocked",
        detail: current.detail || task.description || "",
        deps: task.dependencies || [],
        duration: null,
        decision: null
      };
    }
    return null;
  }

  function duration(seconds) {
    if (seconds == null || isNaN(Number(seconds))) return "";
    var s = Math.max(0, Number(seconds));
    if (s < 60) return Math.round(s) + "s";
    var m = Math.floor(s / 60);
    return m + "m " + Math.round(s % 60) + "s";
  }

  function snapshot(manifest, blocked) {
    return [
      (manifest && manifest.status) || "",
      (manifest && manifest.completed_steps) || 0,
      blocked ? blocked.id : "",
      blocked ? blocked.detail : ""
    ].join("|");
  }

  function decisionList(steps) {
    return steps.filter(function (step) {
      return step.decision || ((step.status === "awaiting" || step.status === "blocked") && step.detail);
    }).slice(0, 6);
  }

  window.GBTasksTimelineData = {
    t: t,
    headers: headers,
    request: request,
    fetchTask: fetchTask,
    fetchManifest: fetchManifest,
    stepStatus: stepStatus,
    isDone: isDone,
    isBlocked: isBlocked,
    collectSteps: collectSteps,
    firstBlocked: firstBlocked,
    duration: duration,
    snapshot: snapshot,
    decisionList: decisionList
  };
})(window);
