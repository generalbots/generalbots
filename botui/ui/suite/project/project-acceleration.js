"use strict";

/*
 * #4293 — earlier-delivery simulation panel (read-only until explicit
 * approval). Binds to the selected project revision, roster, calendar and
 * approved baseline, compares legal alternatives and reuses the isolated move
 * preview / shared schedule view before asking for approval of one revision.
 */
(function (root) {
  var state = { simulation: null, selectedId: null, approved: false };
  var rejectedIds = [];
  var pinnedTaskIds = [];

  function t(key, fallback, params) {
    if (typeof root.gbT === "function") return root.gbT(key, fallback, params);
    return String(fallback).replace(/\{\s*\$?([\w]+)\s*\}/g, function (token, name) {
      return params && params[name] != null ? params[name] : token;
    });
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function scheduleApi() {
    return root.GBProjectSchedule || (root.globalThis && root.globalThis.GBProjectSchedule) || null;
  }

  /* Month-end rule shared with the server: same day of month, clamped to the
   * last day of the target month (31 May - 3 months = 28/29 Feb). */
  function subtractCalendarMonths(value, months) {
    var match = /^(\d{4})-(\d{2})-(\d{2})/.exec(String(value || ""));
    if (!match) return "";
    var total = Number(match[1]) * 12 + (Number(match[2]) - 1) - (Number(months) || 0);
    var year = Math.floor(total / 12);
    var month = ((total % 12) + 12) % 12;
    var last = new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
    var day = Math.min(Number(match[3]), last);
    var api = scheduleApi();
    if (api && typeof api.dateFromDay === "function") {
      var base = api.dayNumber(
        String(year) + "-" + String(month + 1).padStart(2, "0") + "-" + String(day).padStart(2, "0")
      );
      if (!isNaN(base)) return api.dateFromDay(base);
    }
    return String(year) + "-" + String(month + 1).padStart(2, "0") + "-" + String(day).padStart(2, "0");
  }

  function csrfHeaders() {
    var headers = { "Content-Type": "application/json", Accept: "application/json" };
    var match = String((root.document && root.document.cookie) || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    return headers;
  }

  function apiJson(url, method, body) {
    return fetch(url, {
      method: method,
      credentials: "same-origin",
      headers: csrfHeaders(),
      body: body == null ? undefined : JSON.stringify(body)
    }).then(function (response) {
      return response.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function panel() { return document.getElementById("project-acceleration-panel"); }
  function projectId() { return root.currentProjectId || null; }
  function projectRevision() {
    var project = root.currentProjectData || {};
    return project.revision != null ? project.revision : null;
  }
  function monthsValue() {
    var input = document.getElementById("project-accelerate-months");
    var value = input ? Number(input.value) : 3;
    return isFinite(value) && value >= 1 ? Math.round(value) : 3;
  }
  function statusMessage(message, tone) {
    var node = document.getElementById("project-tracking-status");
    if (!node) return;
    node.textContent = message || "";
    node.setAttribute("data-tone", tone || "info");
  }
  function selectedSlot() {
    var select = document.getElementById("project-baseline-slot");
    var value = select ? Number(select.value) : 0;
    return isFinite(value) ? Math.max(0, Math.min(10, value)) : 0;
  }

  function requestBody() {
    return {
      months: monthsValue(),
      base_revision: projectRevision(),
      baseline_slot: selectedSlot(),
      rejected_candidate_ids: rejectedIds.slice(),
      pinned_task_ids: pinnedTaskIds.slice(),
      linked_goals: Array.isArray(root.currentProjectGoalLinks) ? root.currentProjectGoalLinks : []
    };
  }

  function simulate() {
    var host = panel();
    if (!host) return Promise.resolve();
    if (!projectId()) {
      host.innerHTML = '<p class="project-load-muted" role="status">' +
        esc(t("project-accelerate-select-project", "Select a project to simulate earlier delivery.")) + "</p>";
      return Promise.resolve();
    }
    host.innerHTML = '<p class="project-load-muted" role="status">' +
      esc(t("project-accelerate-loading", "Simulating earlier delivery…")) + "</p>";
    var url = "/api/projects/" + encodeURIComponent(projectId()) + "/accelerate";
    return apiJson(url, "POST", requestBody()).then(function (result) {
      if (!result.ok || !result.data) {
        var error = (result.data && (result.data.error || result.data.message)) || ("HTTP " + result.status);
        host.innerHTML = '<p class="project-load-incomplete" role="alert" data-tone="error">' +
          esc(t("project-accelerate-unavailable", "Simulation unavailable: { $error }", { error: error })) + "</p>";
        return;
      }
      if (result.data.revision != null && projectRevision() != null &&
          String(result.data.revision) !== String(projectRevision())) {
        host.innerHTML = '<p class="project-load-incomplete" role="alert" data-tone="error">' +
          esc(t("project-accelerate-stale", "The preview was discarded because the project changed.")) + "</p>";
        return;
      }
      state.simulation = result.data;
      if (!state.selectedId || !(result.data.candidates || []).some(function (item) {
        return item.id === state.selectedId;
      })) {
        var first = (result.data.candidates || []).filter(function (item) {
          return item.id !== "unchanged";
        })[0];
        state.selectedId = first ? first.id : ((result.data.candidates || [])[0] || {}).id || null;
      }
      render();
    });
  }

  function renderMove(move) {
    if (move.kind === "reallocate_staff") {
      return esc(t("project-accelerate-move-staff",
        "{ $task }: { $from } → { $to } ({ $hours }h)", {
          task: move.task_name, from: move.from_resource_name || "—",
          to: move.to_resource_name || "—", hours: Number(move.hours || 0).toFixed(1)
        }));
    }
    return esc(t("project-accelerate-move-date",
      "{ $task }: { $from } → { $to }", {
        task: move.task_name, from: move.from_date || "—", to: move.to_date || "—"
      }));
  }

  function renderCandidate(candidate, simulation) {
    var selected = candidate.id === state.selectedId;
    var moves = (candidate.moves || []).map(function (move) {
      return '<li data-task-id="' + esc(move.task_id) + '">' + renderMove(move) +
        ' <button type="button" class="btn-secondary project-accelerate-pin" data-pin-task="' +
        esc(move.task_id) + '">' + esc(t("project-accelerate-pin", "Pin package")) + "</button></li>";
    }).join("");
    var goals = (candidate.goal_milestones || []).map(function (goal) {
      return "<li>" + esc(t("project-accelerate-goal-line",
        "{ $title }: { $baseline } → { $projected }", {
          title: goal.title,
          baseline: (goal.baseline_date || "—"),
          projected: (goal.projected_date || "—")
        })) + (goal.at_risk ? " ⚠" : "") + "</li>";
    }).join("");
    var peak = candidate.peak_load || {};
    return '<article class="project-load-result project-accelerate-candidate' +
      (selected ? " is-selected" : "") + '" data-candidate-id="' + esc(candidate.id) + '">' +
      '<h4><label><input type="radio" name="project-accelerate-choice" value="' + esc(candidate.id) + '"' +
      (selected ? " checked" : "") + ' /> ' + esc(candidate.label) + "</label></h4>" +
      '<p class="project-load-status" data-status="' + (candidate.meets_target ? "feasible" : "delay") + '">' +
      esc(candidate.finish_date) + " · " +
      esc(candidate.meets_target
        ? t("project-load-status-feasible", "Feasible")
        : t("project-accelerate-gap", "Residual gap: { $days } working days (~{ $months } months)", {
          days: candidate.gap_working_days, months: simulation.gap_months || 0
        })) + "</p>" +
      "<p>" + esc(candidate.description) + "</p>" +
      "<p><strong>" + esc(t("project-accelerate-driving-path", "Driving path")) + ":</strong> " +
      esc((candidate.driving_path || []).join(" → ")) + "</p>" +
      (candidate.bottleneck ? "<p><strong>" + esc(t("project-accelerate-bottleneck", "Bottleneck")) + ":</strong> " +
        esc(candidate.bottleneck.message) + "</p>" : "") +
      "<p><strong>" + esc(t("project-accelerate-peak-load", "Peak load")) + ":</strong> " +
      esc(Number(peak.after_hours || 0).toFixed(1)) + "h / " + esc(Number(peak.after_capacity || 0).toFixed(1)) + "h" +
      " (" + esc(t("project-accelerate-before", "before")) + " " +
      esc(Number(peak.before_hours || 0).toFixed(1)) + "h)</p>" +
      "<p><strong>" + esc(t("project-accelerate-cost-delta", "Cost delta")) + ":</strong> " +
      esc(Number(candidate.cost_delta || 0).toFixed(2)) + "</p>" +
      "<p><strong>" + esc(t("project-accelerate-roster", "Roster: { $count } existing people, no headcount increase", {
        count: simulation.roster_count
      })) + "</strong></p>" +
      (moves ? "<div><strong>" + esc(t("project-accelerate-moves", "People moved / package changes")) +
        "</strong><ul>" + moves + "</ul></div>" : "") +
      ((candidate.residual_risks || []).length ? "<div><strong>" +
        esc(t("project-accelerate-risks", "Residual risks")) + "</strong><ul>" +
        candidate.residual_risks.map(function (risk) { return "<li>" + esc(risk) + "</li>"; }).join("") +
        "</ul></div>" : "") +
      ((candidate.assumptions || []).length ? "<details><summary>" +
        esc(t("project-accelerate-assumptions", "Evidence and assumptions")) + "</summary><ul>" +
        candidate.assumptions.map(function (line) { return "<li>" + esc(line) + "</li>"; }).join("") +
        "</ul></details>" : "") +
      (goals ? "<div><strong>" + esc(t("project-accelerate-goals", "Linked Goals milestones")) +
        "</strong><ul>" + goals + "</ul></div>" : "") +
      (selected ? '<div class="project-load-controls">' +
        '<button type="button" class="btn-secondary" id="project-accelerate-compare-btn">' +
        esc(t("project-accelerate-compare", "Compare in Tracking Gantt")) + "</button>" +
        '<button type="button" class="btn-secondary" id="project-accelerate-why-btn">' +
        esc(t("project-accelerate-why", "Why not earlier?")) + "</button>" +
        '<button type="button" class="btn-primary" id="project-accelerate-approve-btn">' +
        esc(t("project-accelerate-approve", "Approve selected revision")) + "</button></div>" : "") +
      "</article>";
  }

  function render() {
    var host = panel();
    var sim = state.simulation;
    if (!host) return;
    if (!sim) {
      host.innerHTML = "";
      return;
    }
    var candidates = sim.candidates || [];
    var earliestLabel = esc(sim.earliest_feasible_finish || "");
    var controls = '<div class="project-load-controls">' +
      '<button type="button" class="btn-secondary" id="project-accelerate-reject-btn">' +
      esc(t("project-accelerate-reject-all", "Reject all alternatives")) + "</button>" +
      (pinnedTaskIds.length ? '<span class="project-load-muted">' +
        esc(t("project-accelerate-pinned", "Pinned: { $tasks }", { tasks: pinnedTaskIds.join(", ") })) + "</span>" : "") +
      "</div>";
    host.innerHTML =
      '<header class="project-load-header"><h3>' + esc(t("project-accelerate-title", "Earlier delivery scenario")) +
      "</h3><p class=\"project-load-muted\">" +
      esc(t("project-accelerate-revision", "Bound to revision { $revision }", { revision: sim.revision })) + " · " +
      esc(t("project-accelerate-month-rule", "Month-end rule: { $rule }", { rule: sim.month_end_rule })) + "</p></header>" +
      '<div class="project-load-grid">' +
      '<div class="project-load-card"><span class="project-load-card-label">' +
      esc(t("project-accelerate-original", "Current finish")) + "</span><strong class=\"project-load-card-value\">" +
      esc(sim.original_finish) + "</strong></div>" +
      '<div class="project-load-card"><span class="project-load-card-label">' +
      esc(t("project-accelerate-requested", "Requested finish")) + "</span><strong class=\"project-load-card-value\">" +
      esc(sim.requested_finish) + "</strong></div>" +
      '<div class="project-load-card"><span class="project-load-card-label">' +
      esc(t("project-accelerate-feasible", "Target feasible")) + "</span><strong class=\"project-load-card-value\">" +
      esc(sim.feasible ? t("project-load-status-feasible", "Feasible")
        : t("project-accelerate-infeasible", "Target infeasible")) + "</strong></div></div>" +
      "<p class=\"project-load-line\"><strong>" + esc(t("project-accelerate-baseline", "Approved baseline")) +
      ":</strong> " + esc(sim.baseline_name || "—") + " r" + esc(sim.baseline_revision == null ? "—" : sim.baseline_revision) +
      " · " + esc(t("project-accelerate-earliest", "Earliest legal finish: { $date }", { date: earliestLabel })) + "</p>" +
      (sim.why_not_earlier && sim.why_not_earlier.length
        ? '<ul class="project-load-violations" id="project-accelerate-why">' +
          sim.why_not_earlier.map(function (line) { return "<li>" + esc(line) + "</li>"; }).join("") + "</ul>"
        : "") +
      (sim.controlling_activities && sim.controlling_activities.length
        ? "<p class=\"project-load-muted\"><strong>" + esc(t("project-accelerate-controlling", "Controlling activities")) +
          ":</strong> " + esc(sim.controlling_activities.map(function (item) {
            return item.name + " (" + item.start_date + " → " + item.finish_date + ")";
          }).join(", ")) + "</p>" : "") +
      '<p class="project-load-muted">' + esc(t("project-accelerate-approve-required",
        "Explicit approval is required before any change is saved.")) + "</p>" +
      controls +
      (candidates.length
        ? candidates.map(function (candidate) { return renderCandidate(candidate, sim); }).join("")
        : '<p class="project-load-muted" role="status">' +
          esc(t("project-accelerate-no-candidates", "No legal alternative meets the requested date.")) + "</p>");
    bindCandidate();
  }

  function selectedCandidate() {
    if (!state.simulation || !state.selectedId) return null;
    return (state.simulation.candidates || []).find(function (item) {
      return item.id === state.selectedId;
    }) || null;
  }

  /* Reuse the isolated move preview to compare one changed task with the
   * unchanged plan before the user switches to the Tracking Gantt view. */
  function previewChangedTask(candidate) {
    var core = root.GBProjectSimulation;
    var update = (candidate.task_updates || [])[0];
    if (!core || typeof core.previewMove !== "function" || !update) return null;
    var tasks = Array.isArray(root.currentTasks) ? root.currentTasks : [];
    var resources = Array.isArray(root.currentResources) ? root.currentResources : [];
    var assignments = Array.isArray(root.currentAssignments) ? root.currentAssignments : [];
    if (!tasks.length) return null;
    var project = root.currentProjectData || {};
    var settings = project.settings || {};
    return core.previewMove(tasks, resources, assignments, {
      revision: project.revision,
      project_start: settings.project_start || project.start_date || project.startDate,
      working_days: settings.working_days || settings.workingDays,
      holidays: settings.holidays,
      hours_per_day: settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay
    }, { task_id: update.task_id, to_date: update.start_date });
  }

  function compareSelected() {
    var candidate = selectedCandidate();
    if (!candidate) return;
    root.projectAccelerationOverlay = {
      candidateId: candidate.id,
      taskUpdates: candidate.task_updates || [],
      assignmentUpdates: candidate.assignment_updates || [],
      preview: previewChangedTask(candidate)
    };
    if (typeof root.switchView === "function") root.switchView("gantt");
    if (root.ProjectTrackingUI && typeof root.ProjectTrackingUI.applyPreset === "function") {
      root.ProjectTrackingUI.applyPreset("tracking");
    }
    statusMessage(t("project-accelerate-compare-status",
      "Showing { $candidate } against the unchanged plan in Tracking Gantt.", {
        candidate: candidate.label
      }), "info");
  }

  function whyNotEarlier() {
    var sim = state.simulation;
    if (!sim) return;
    var lines = sim.why_not_earlier && sim.why_not_earlier.length
      ? sim.why_not_earlier
      : [t("project-accelerate-no-gap", "The requested date is already feasible within the existing roster.")];
    statusMessage(lines.join(" "), sim.feasible ? "success" : "info");
    var node = document.getElementById("project-accelerate-why");
    if (node) node.scrollIntoView({ block: "nearest" });
  }

  function approveSelected() {
    var candidate = selectedCandidate();
    if (!candidate || !projectId()) return;
    if (!root.confirm(t("project-accelerate-approve-confirm",
      "Apply the selected alternative to the project? The original baseline and actuals are preserved."))) {
      return;
    }
    statusMessage(t("project-accelerate-saving", "Saving approved revision…"), "info");
    var body = requestBody();
    body.candidate_id = candidate.id;
    body.approved = true;
    body.approved_by = (root.currentUser && (root.currentUser.name || root.currentUser.username)) || "";
    apiJson("/api/projects/" + encodeURIComponent(projectId()) + "/accelerate/approve", "POST", body)
      .then(function (result) {
        if (!result.ok || !result.data) {
          statusMessage(t("project-accelerate-approve-failed", "Could not approve the selected alternative."), "error");
          return;
        }
        state.approved = true;
        if (result.data.project) root.currentProjectData = result.data.project;
        statusMessage(t("project-accelerate-approved", "Approved and applied to revision { $revision }.", {
          revision: (result.data.project && result.data.project.revision) || ""
        }), "success");
        simulate();
        if (typeof root.loadProject === "function" && projectId()) root.loadProject(projectId());
      });
  }

  function rejectAll() {
    if (!state.simulation) return;
    rejectedIds = (state.simulation.candidates || []).map(function (item) { return item.id; })
      .filter(function (id) { return id !== "unchanged"; });
    statusMessage(t("project-accelerate-rejected", "All proposed alternatives rejected; the unchanged plan is kept."), "info");
    simulate();
  }

  function bindCandidate() {
    var host = panel();
    if (!host) return;
    Array.prototype.forEach.call(host.querySelectorAll('input[name="project-accelerate-choice"]'), function (input) {
      input.addEventListener("change", function () {
        state.selectedId = input.value;
        render();
      });
    });
    Array.prototype.forEach.call(host.querySelectorAll(".project-accelerate-pin"), function (button) {
      button.addEventListener("click", function () {
        var taskId = button.getAttribute("data-pin-task");
        if (taskId && pinnedTaskIds.indexOf(taskId) === -1) pinnedTaskIds.push(taskId);
        simulate();
      });
    });
    var compare = host.querySelector("#project-accelerate-compare-btn");
    if (compare) compare.addEventListener("click", compareSelected);
    var why = host.querySelector("#project-accelerate-why-btn");
    if (why) why.addEventListener("click", whyNotEarlier);
    var approve = host.querySelector("#project-accelerate-approve-btn");
    if (approve) approve.addEventListener("click", approveSelected);
    var reject = host.querySelector("#project-accelerate-reject-btn");
    if (reject) reject.addEventListener("click", rejectAll);
    var run = document.getElementById("project-accelerate-btn");
    if (run && !run.getAttribute("data-bound")) {
      run.setAttribute("data-bound", "1");
      run.addEventListener("click", simulate);
    }
  }

  function refresh() {
    var host = panel();
    if (host && state.simulation && projectId() &&
        String(state.simulation.project_id) === String(projectId())) {
      render();
    }
  }

  var api = {
    subtractCalendarMonths: subtractCalendarMonths,
    simulate: simulate,
    refresh: refresh,
    render: render,
    whyNotEarlier: whyNotEarlier,
    compareSelected: compareSelected,
    approveSelected: approveSelected,
    rejectAll: rejectAll,
    previewChangedTask: previewChangedTask,
    state: state
  };
  root.ProjectAcceleration = api;
  if (typeof document !== "undefined") {
    document.addEventListener("DOMContentLoaded", function () {
      bindCandidate();
      refresh();
    });
    if (document.readyState !== "loading") {
      bindCandidate();
      refresh();
    }
  }
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this));
