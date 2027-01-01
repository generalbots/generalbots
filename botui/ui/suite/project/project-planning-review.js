"use strict";
/* #4291 — Project planning draft review and revision-bound publish flow. */
(function (window, document) {
  var R = window.ProjectPlanningRender;
  var state = {
    drafts: [],
    draft: null,
    loading: false,
    preview: null,
    receipt: null,
    statusMessage: "",
    tone: "info",
    conflicts: [],
    requiresReview: false,
    reviewedChanged: false,
    publishing: false,
    selectedPackages: {},
    goalSelection: {},
    goalInputs: {},
    notifications: [],
    confirmExternal: false
  };
  var generation = 0;
  function t(key, fallback, params) {
    return R.t(key, fallback, params);
  }
  function ensureHost() {
    var host = document.getElementById("project-planning-review");
    if (host) return host;
    host = document.createElement("section");
    host.id = "project-planning-review";
    host.className = "project-planning-review";
    host.hidden = true;
    host.setAttribute("role", "region");
    host.setAttribute("aria-live", "polite");
    var main = document.querySelector(".project-main") || document.body;
    var views = main.querySelector ? main.querySelector(".project-views") : null;
    if (views && views.parentNode) views.parentNode.insertBefore(host, views);
    else main.appendChild(host);
    return host;
  }
  function openHost() {
    var host = ensureHost();
    host.hidden = false;
    var app = document.querySelector(".project-app");
    if (app) app.classList.add("planning-review-open");
    return host;
  }
  function closeReview() {
    var host = ensureHost();
    host.hidden = true;
    var app = document.querySelector(".project-app");
    if (app) app.classList.remove("planning-review-open");
  }
  function setStatus(message, tone) {
    state.statusMessage = message || "";
    state.tone = tone || "info";
  }
  function applyDraft(draft, options) {
    var opts = options || {};
    state.draft = draft;
    state.preview = null;
    if (opts.clearReceipt) state.receipt = null;
    if (!opts.keepConflicts) state.conflicts = [];
    if (!opts.keepReview) {
      state.requiresReview = false;
      state.reviewedChanged = false;
    }
    var tasks = Array.isArray(draft.tasks) ? draft.tasks : [];
    var selected = {};
    tasks.forEach(function (task) {
      if (task.kind === "summary" && state.selectedPackages[task.id] && !opts.clearSelection) {
        selected[task.id] = true;
      }
      if (state.goalSelection[task.id] == null && task.goal_id) {
        state.goalSelection[task.id] = true;
        state.goalInputs[task.id] = task.goal_id;
      }
    });
    if (opts.clearSelection) state.selectedPackages = {};
    else state.selectedPackages = selected;
  }
  function render() {
    var host = ensureHost();
    var body = "";
    if (state.loading) {
      body = '<p class="planning-loading" role="status">' + R.esc(t("project-planning-loading", "Loading plan draft…")) + "</p>";
    } else if (state.draft) {
      body = R.renderDraft(state);
    } else {
      body = R.renderPicker(state.drafts, state);
    }
    host.innerHTML = R.renderHeader(state.draft, state) + body;
    bindEvents(host);
  }
  function parseError(payload, fallback) {
    return window.ProjectPlanningApi.parseError(payload, fallback);
  }
  function readJson(response) {
    return window.ProjectPlanningApi.readJson(response);
  }
  function refreshPreview(expectedGeneration) {
    return window.ProjectPlanningApi.refreshPreview(
      state,
      function () { return expectedGeneration === generation; },
      buildPayload
    );
  }
  function buildPayload() {
    var draft = state.draft;
    var tasks = Array.isArray(draft.tasks) ? draft.tasks : [];
    var goals = [];
    tasks.forEach(function (task) {
      if ((task.kind === "milestone" || task.is_approval_gate) && state.goalSelection[task.id]) {
        var goal = String(state.goalInputs[task.id] || task.goal_id || "").trim();
        if (goal) goals.push({ milestone_id: task.id, goal_id: goal });
      }
    });
    var recipients = (state.notifications || []).map(function (item) {
      return {
        name: String(item.name || "").trim(),
        email: item.email ? String(item.email).trim() : null,
        message: String(item.message || "").trim()
      };
    }).filter(function (item) { return item.name || item.email || item.message; });
    return {
      revision: draft.revision,
      active_project_id: draft.active_project_id || null,
      source_revision: draft.source_revision != null ? draft.source_revision : null,
      availability_snapshot_id: draft.availability_snapshot_id || null,
      idempotency_key: "planning:" + draft.id + ":r" + draft.revision,
      selected_goal_milestones: goals,
      notify_recipients: recipients,
      confirm_external_communication: !!state.confirmExternal
    };
  }
  async function loadDraft(draftId, options) {
    var opts = options || {};
    var current = ++generation;
    openHost();
    state.loading = true;
    if (!opts.keepStatus) setStatus(t("project-planning-loading", "Loading plan draft…"), "info");
    render();
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(draftId), {
        credentials: "same-origin"
      });
      if (current !== generation) return;
      var payload = await readJson(response);
      if (current !== generation) return;
      if (!response.ok || !payload) {
        state.loading = false;
        state.draft = null;
        setStatus(parseError(payload, t("project-planning-load-failed", "Could not load the plan draft.")), "error");
        render();
        return;
      }
      state.loading = false;
      applyDraft(payload, { keepConflicts: opts.keepConflicts, keepReview: opts.keepReview, clearSelection: !opts.keepSelection, clearReceipt: opts.clearReceipt });
      if (!opts.keepStatus) setStatus(opts.message || "", opts.tone || "info");
      render();
      refreshPreview(current);
    } catch (loadError) {
      if (current !== generation) return;
      state.loading = false;
      setStatus(t("project-planning-load-failed", "Could not load the plan draft."), "error");
      render();
    }
  }
  async function openPicker() {
    ++generation;
    openHost();
    state.loading = true;
    state.draft = null;
    setStatus("", "info");
    render();
    try {
      var response = await fetch("/api/project-planning/drafts", { credentials: "same-origin" });
      var drafts = await readJson(response);
      state.loading = false;
      state.drafts = response.ok && Array.isArray(drafts) ? drafts : [];
      if (!response.ok) setStatus(t("project-planning-load-failed", "Could not load the plan draft."), "error");
      render();
    } catch (error) {
      state.loading = false;
      state.drafts = [];
      setStatus(t("project-planning-load-failed", "Could not load the plan draft."), "error");
      render();
    }
  }
  function collectRerunIds() {
    return window.ProjectPlanningApi.collectRerunIds(state);
  }
  async function editTask(taskId, field, control) {
    var payload = { task_id: taskId };
    if (field === "name") payload.name = control.value;
    else if (field === "duration_days") payload.duration_days = Number(control.value);
    else if (field === "effort_low_hours") payload.effort_low_hours = Number(control.value);
    else if (field === "effort_high_hours") payload.effort_high_hours = Number(control.value);
    else if (field === "pinned") payload.pinned = !!control.checked;
    else if (field === "locked") payload.locked = !!control.checked;
    control.disabled = true;
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(state.draft.id) + "/tasks/edit", {
        method: "POST",
        credentials: "same-origin",
        headers: window.ProjectPlanningApi.writeHeaders(),
        body: JSON.stringify(payload)
      });
      var data = await readJson(response);
      if (!response.ok || !data) {
        var message = window.ProjectPlanningApi.failureMessage(data, response.status, t("project-planning-edit-failed", "Could not update the row: {error}", { error: response.status }), t);
        var row = document.querySelector('[data-planning-task-row="' + taskId + '"]');
        if (row) {
          row.setAttribute("data-has-error", "true");
          var cell = row.querySelector("td:nth-child(3)");
          if (cell) {
            var errorNode = document.createElement("div");
            errorNode.className = "planning-row-error";
            errorNode.setAttribute("role", "alert");
            errorNode.textContent = message;
            cell.appendChild(errorNode);
          }
        }
        setStatus(t("project-planning-edit-failed", "Could not update the row: {error}", { error: message }), "error");
        control.disabled = false;
        return;
      }
      applyDraft(data, { keepSelection: true, keepConflicts: state.conflicts, keepReview: state.requiresReview });
      setStatus(t("project-planning-edit-saved", "Plan draft updated."), "success");
      render();
      refreshPreview(generation);
    } catch (error) {
      control.disabled = false;
      setStatus(t("project-planning-edit-failed", "Could not update the row: {error}", { error: error.message || "" }), "error");
    }
  }
  async function rerunPackages() {
    var ids = collectRerunIds();
    if (!ids.length) return;
    setStatus(t("project-planning-rerun-selected", "Rerun selected packages"), "info");
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(state.draft.id) + "/allocate", {
        method: "POST",
        credentials: "same-origin",
        headers: window.ProjectPlanningApi.writeHeaders(),
        body: JSON.stringify({ rerun_task_ids: ids })
      });
      var data = await readJson(response);
      if (!response.ok || !data) {
        setStatus(window.ProjectPlanningApi.failureMessage(data, response.status, t("project-planning-rerun-failed", "Could not rerun packages: {error}", {
          error: parseError(data, String(response.status))
        }), t), "error");
        render();
        return;
      }
      state.selectedPackages = {};
      applyDraft(data, { clearSelection: true, keepConflicts: state.conflicts, keepReview: state.requiresReview });
      setStatus(t("project-planning-rerun-done", "Selected packages rerun."), "success");
      render();
      refreshPreview(generation);
    } catch (error) {
      setStatus(t("project-planning-rerun-failed", "Could not rerun packages: {error}", { error: error.message || "" }), "error");
      render();
    }
  }
  async function publishDraft() {
    if (state.publishing || !state.draft) return;
    if (state.requiresReview && !state.reviewedChanged) return;
    var draft = state.draft;
    var payload = buildPayload();
    var missingGoal = (draft.tasks || []).some(function (task) {
      if (!state.goalSelection[task.id]) return false;
      return !String(state.goalInputs[task.id] || task.goal_id || "").trim();
    });
    if (missingGoal) {
      setStatus(t("project-planning-goal-required", "Enter a Goal ID for every selected milestone link."), "error");
      render();
      return;
    }
    state.publishing = true;
    setStatus(t("project-planning-publish-progress", "Publishing plan…"), "info");
    render();
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(draft.id) + "/publish", {
        method: "POST",
        credentials: "same-origin",
        headers: window.ProjectPlanningApi.writeHeaders(),
        body: JSON.stringify(payload)
      });
      var data = await readJson(response);
      if (response.status === 409) {
        var conflicts = data && Array.isArray(data.conflicts) && data.conflicts.length
          ? data.conflicts : [parseError(data, t("project-planning-conflicts", "The plan changed and needs review before publishing:"))];
        state.publishing = false;
        state.conflicts = conflicts;
        state.requiresReview = true;
        state.reviewedChanged = false;
        await loadDraft(draft.id, {
          keepConflicts: true, keepReview: true, keepStatus: true, keepSelection: true, message: ""
        });
        render();
        return;
      }
      if (!response.ok || !data) {
        state.publishing = false;
        setStatus(window.ProjectPlanningApi.failureMessage(data, response.status, t("project-planning-publish-failed", "Could not publish the plan: {error}", {
          error: parseError(data, String(response.status))
        }), t), "error");
        render();
        return;
      }
      state.publishing = false;
      state.conflicts = [];
      state.requiresReview = false;
      state.reviewedChanged = false;
      state.receipt = data;
      state.draft.status = "published";
      state.draft.published_project_id = data.project_id;
      setStatus(t("project-planning-published", "Published revision {revision} to project {project}.", {
        revision: data.draft_revision, project: data.project_id
      }), "success");
      render();
    } catch (error) {
      state.publishing = false;
      setStatus(t("project-planning-publish-failed", "Could not publish the plan: {error}", { error: error.message || "" }), "error");
      render();
    }
  }
  async function retryDownstream() {
    if (!state.receipt || !state.draft) return;
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(state.draft.id) + "/publish/downstream/retry", {
        method: "POST",
        credentials: "same-origin",
        headers: window.ProjectPlanningApi.writeHeaders(),
        body: JSON.stringify({
          revision: state.receipt.draft_revision,
          idempotency_key: state.receipt.idempotency_key
        })
      });
      var data = await readJson(response);
      if (!response.ok || !data) {
        setStatus(window.ProjectPlanningApi.failureMessage(data, response.status, parseError(data, t("action-retry", "Retry")), t), "error");
        render();
        return;
      }
      state.receipt = data;
      setStatus(t("project-planning-retry-done", "Downstream work retried without recreating the project."), "success");
      render();
    } catch (error) {
      setStatus(error.message || "", "error");
      render();
    }
  }
  async function cancelDraft() {
    if (!state.draft) return;
    try {
      var response = await fetch("/api/project-planning/drafts/" + encodeURIComponent(state.draft.id) + "/cancel", {
        method: "POST",
        credentials: "same-origin",
        headers: window.ProjectPlanningApi.writeHeaders()
      });
      var data = await readJson(response);
      if (!response.ok || !data) {
        setStatus(window.ProjectPlanningApi.failureMessage(data, response.status, parseError(data, t("project-planning-publish-failed", "Could not publish the plan: {error}", {
          error: String(response.status)
        })), t), "error");
        render();
        return;
      }
      applyDraft(data, { keepConflicts: false, keepReview: false });
      setStatus(t("project-planning-cancelled", "Draft cancelled; nothing was published."), "info");
      render();
    } catch (error) {
      setStatus(error.message || "", "error");
      render();
    }
  }
  function bindEvents(host) {
    if (typeof window.ProjectPlanningBindEvents !== "function") return;
    window.ProjectPlanningBindEvents(host, {
      close: closeReview,
      cancel: cancelDraft,
      openDraft: function (id) { loadDraft(id); },
      setPackage: function (id, checked) {
        state.selectedPackages[id] = checked;
        var rerun = host.querySelector("[data-planning-rerun]");
        if (rerun) rerun.disabled = !collectRerunIds().length;
      },
      edit: editTask,
      rerun: rerunPackages,
      setGoal: function (id, checked) {
        state.goalSelection[id] = checked;
        render();
      },
      setGoalInput: function (id, value) {
        state.goalInputs[id] = value;
        render();
      },
      addRecipient: function () {
        state.notifications.push({ name: "", email: "", message: "" });
        render();
      },
      setNotification: function (index, field, value) {
        if (!state.notifications[index]) return;
        state.notifications[index][field] = value;
        render();
      },
      setExternal: function (checked) {
        state.confirmExternal = checked;
        render();
      },
      setReviewed: function (checked) {
        state.reviewedChanged = checked;
        render();
      },
      approve: publishDraft,
      retry: retryDownstream
    });
  }
  function openFromLocation() {
    var params = new URLSearchParams(window.location.search || "");
    var hash = String(window.location.hash || "").replace(/^#/, "");
    var hashParams = new URLSearchParams(hash);
    var id = params.get("draft_id") || params.get("draft") || params.get("planning_draft") ||
      params.get("planning_draft_id") || hashParams.get("draft_id") || hashParams.get("planning_draft");
    if (id && id.length > 8) loadDraft(id);
  }
  function init() {
    var button = document.getElementById("project-planning-review-btn");
    if (button) {
      button.addEventListener("click", function (event) {
        event.preventDefault();
        openPicker();
      });
    }
    openFromLocation();
    window.addEventListener("hashchange", openFromLocation);
  }
  window.ProjectPlanningReview = {
    openDraft: loadDraft,
    openPicker: openPicker,
    refresh: function () { if (state.draft) loadDraft(state.draft.id); },
    close: closeReview,
    state: state
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})(window, document);
