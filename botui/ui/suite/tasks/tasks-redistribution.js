// #4311 — overdue-work redistribution preview, explicit approval and optional
// delegated automatic handoff. Preview never writes; accept calls the
// revision-checked execute endpoint and replays the same request id on retry.
(function (window, document) {
  "use strict";

  var DATA = window.GBTasksRedistributionData || {};
  var state = {
    taskId: null,
    task: null,
    preview: null,
    previewSeq: 0,
    previewedAt: null,
    requestId: null,
    actorId: null,
    selectedBackupId: null,
    users: [],
    people: [],
    timeOff: [],
    teams: [],
    projects: [],
    busy: false,
  };

  function T(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params || {});
    var text = fallback == null ? key : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function authHeaders(extra) {
    var base = Object.assign({ Accept: "application/json" }, extra || {});
    if (typeof window.authHeaders === "function") return window.authHeaders(base);
    if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      return window.GBShared.auth.headers(base);
    }
    return base;
  }

  function fetchJson(url, options) {
    var init = Object.assign({ credentials: "same-origin", headers: authHeaders() }, options || {});
    return window.fetch(url, init).then(function (response) {
      return response.text().then(function (text) {
        var body = null;
        try { body = text ? JSON.parse(text) : null; } catch (error) { body = null; }
        if (!response.ok) {
          var detail = body && (body.message || body.error);
          var failure = new Error(detail || ("HTTP " + response.status));
          failure.status = response.status;
          failure.body = body;
          throw failure;
        }
        return body;
      });
    });
  }

  function userLabel(id) {
    var user = state.users.filter(function (row) { return String(row.id) === String(id); })[0];
    if (!user) return id || T("tasks-assignee-unassigned", "Unassigned");
    return user.label || user.username || user.email || String(id);
  }

  function setStatus(message, isError) {
    var status = byId("task-redistribute-status");
    if (!status) return;
    status.textContent = message || "";
    status.classList.toggle("task-capacity-error", !!isError);
  }

  function formatHours(value) {
    if (typeof value !== "number" || !isFinite(value)) return T("tasks-redistribute-unknown", "Unknown");
    return (Math.round(value * 10) / 10) + "h";
  }

  function line(label, value) {
    var row = document.createElement("div");
    row.className = "task-redistribute-row";
    var name = document.createElement("span");
    name.className = "task-redistribute-label";
    name.textContent = label + ": ";
    var text = document.createElement("span");
    text.textContent = value;
    row.appendChild(name);
    row.appendChild(text);
    return row;
  }

  function renderPreview(preview) {
    var panel = byId("task-redistribute-preview");
    if (!panel) return;
    var view = preview && preview.evaluation ? preview.evaluation : preview;
    panel.textContent = "";
    var eligible = view.eligible || [];
    var candidates = view.candidates || [];
    if (!state.selectedBackupId ||
      !eligible.some(function (row) { return String(row.user_id) === String(state.selectedBackupId); })) {
      state.selectedBackupId = view.proposed_assignee_id || null;
    }
    var proposed = state.selectedBackupId ? userLabel(state.selectedBackupId) :
      T("tasks-redistribute-none", "No change proposed");
    panel.appendChild(line(T("tasks-redistribute-reason", "Reason"), view.reason || "—"));
    panel.appendChild(line(T("tasks-redistribute-due", "Why intervention is due"),
      (view.trigger_reason || "") + (view.trigger_reason ? " · " : "") +
      (view.intervention_due ? T("tasks-redistribute-yes", "Yes") : T("tasks-redistribute-no", "No"))));
    panel.appendChild(line(T("tasks-redistribute-response", "Last response"),
      view.last_owner_response_at || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-deadline", "Deadline"),
      view.original_due_at || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-predecessors", "Unfinished predecessors"),
      (view.blocked_by || []).join(", ") || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-proposed", "Proposed new owner"), proposed));
    panel.appendChild(line(T("tasks-redistribute-remaining", "Estimated remaining hours"),
      formatHours(view.remaining_hours)));
    panel.appendChild(line(T("tasks-redistribute-capacity", "Capacity before → after"),
      formatHours(view.capacity_before) + " → " + formatHours(view.capacity_after)));
    if (eligible.length) {
      var choose = document.createElement("div");
      choose.className = "task-redistribute-row";
      var chooseLabel = document.createElement("label");
      chooseLabel.setAttribute("for", "task-redistribute-backup");
      chooseLabel.textContent = T("tasks-redistribute-backup", "Choose backup owner") + ": ";
      var select = document.createElement("select");
      select.id = "task-redistribute-backup";
      eligible.forEach(function (row) {
        var option = document.createElement("option");
        option.value = row.user_id;
        option.textContent = userLabel(row.user_id) + " (" +
          formatHours(row.free_before) + " → " + formatHours(row.free_after) + ")";
        if (String(row.user_id) === String(state.selectedBackupId)) option.selected = true;
        select.appendChild(option);
      });
      select.addEventListener("change", function () {
        state.selectedBackupId = select.value;
      });
      choose.appendChild(chooseLabel);
      choose.appendChild(select);
      panel.appendChild(choose);
    }
    var excluded = candidates.length ? candidates.filter(function (row) { return !row.eligible; }) :
      (view.excluded || []).map(function (row) {
        return { user_id: row.user_id, reason: row.reason };
      });
    if (excluded.length) {
      panel.appendChild(line(T("tasks-redistribute-excluded", "Excluded candidates"), excluded.map(function (row) {
        return userLabel(row.user_id) + " (" + (row.reason || "excluded") + ")";
      }).join("; ")));
    }
    var accept = byId("task-redistribute-accept-btn");
    if (accept) accept.disabled = !state.selectedBackupId || view.action === "blocked" || view.action === "exception";
  }

  function normalizePreview(payload) {
    if (payload && payload.preview && !payload.proposed_assignee_id) return payload.preview;
    return payload;
  }

  function loadReferenceData() {
    return Promise.all([
      fetchJson("/api/directory/users").catch(function () { return { users: [] }; }),
      fetchJson("/api/people?limit=200").catch(function () { return []; }),
      fetchJson("/api/people/time-off?limit=200").catch(function () { return []; }),
      fetchJson("/api/auth/me").catch(function () { return null; }),
      fetchJson("/api/people/teams").catch(function () { return []; }),
      fetchJson("/api/projects").catch(function () { return []; }),
    ]).then(function (results) {
      var usersPayload = results[0];
      var rows = usersPayload && Array.isArray(usersPayload.users) ? usersPayload.users : [];
      state.users = rows.filter(function (row) {
        return row && typeof row.id === "string" && row.id;
      }).map(function (row) {
        return {
          id: row.id,
          username: row.username || "",
          email: row.email || "",
          is_active: row.is_active !== false,
          label: row.username && row.email ? row.username + " · " + row.email : (row.username || row.email || ""),
        };
      });
      state.people = Array.isArray(results[1]) ? results[1] : (results[1] && results[1].people) || [];
      state.timeOff = Array.isArray(results[2]) ? results[2] : (results[2] && results[2].time_off) || [];
      var me = results[3];
      state.actorId = me && (me.id || me.user_id || me.sub) || null;
      state.teams = Array.isArray(results[4]) ? results[4] : [];
      state.projects = Array.isArray(results[5]) ? results[5] : [];
      DATA.fillOptions("task-redistribute-teams", state.teams, function (team) {
        return team.name || team.id;
      });
      DATA.fillOptions("task-redistribute-projects", state.projects, function (project) {
        return project.name || project.title || project.id;
      });
      DATA.fillOptions("task-redistribute-pool", state.users, function (user) {
        return user.label || user.username || user.email || user.id;
      });
    });
  }

  function previewTaskRedistribution() {
    if (!state.taskId || state.busy) return Promise.resolve();
    var seq = ++state.previewSeq;
    state.requestId = null;
    state.previewedAt = null;
    setStatus(T("tasks-redistribute-loading", "Checking eligible backups…"));
    return loadReferenceData().then(function () {
      var body = { policy: DATA.policyFromForm(state), candidates: DATA.buildCandidates(state) };
      if (state.task && state.task.updated_at) body.expected_updated_at = state.task.updated_at;
      return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/redistribution-preview", {
        method: "POST",
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify(body),
      });
    }).then(function (response) {
      if (seq !== state.previewSeq) return;
      var preview = normalizePreview(response);
      state.preview = preview;
      state.previewedAt = response && response.previewed_at || null;
      state.selectedBackupId = preview.proposed_assignee_id || null;
      setStatus("");
      renderPreview(preview);
    }).catch(function (error) {
      if (seq !== state.previewSeq) return;
      setStatus(T("tasks-redistribute-failed", "Redistribution failed: {error}", { error: error.message }), true);
    });
  }

  function openTaskRedistribution() {
    var taskId = window.TasksState && window.TasksState.selectedTaskId;
    var modal = byId("task-redistribute-modal");
    if (!modal) return;
    if (!taskId) {
      if (typeof window.showToast === "function") {
        window.showToast(T("tasks-redistribute-select", "Select a task first."), "warning");
      }
      return;
    }
    state.taskId = taskId;
    state.task = null;
    state.preview = null;
    state.requestId = null;
    state.previewedAt = null;
    state.selectedBackupId = null;
    state.busy = false;
    modal.style.display = "flex";
    setStatus(T("tasks-redistribute-loading", "Checking eligible backups…"));
    fetchJson("/api/tasks/" + encodeURIComponent(taskId)).then(function (data) {
      state.task = data && (data.task || data);
      return previewTaskRedistribution();
    }).catch(function (error) {
      setStatus(T("tasks-redistribute-failed", "Redistribution failed: {error}", { error: error.message }), true);
    });
  }

  function closeTaskRedistribution() {
    var modal = byId("task-redistribute-modal");
    if (modal) modal.style.display = "none";
  }

  function acceptTaskRedistribution() {
    if (state.busy || !state.task || !state.preview || !state.selectedBackupId) {
      return Promise.resolve(false);
    }
    state.busy = true;
    var accept = byId("task-redistribute-accept-btn");
    if (accept) { accept.disabled = true; accept.setAttribute("aria-busy", "true"); }
    if (!state.requestId) {
      state.requestId = "redist-" + state.taskId + "-" + (state.task.updated_at || "") + "-" + Date.now();
    }
    setStatus(T("tasks-redistribute-saving", "Moving the task…"));
    var payload = {
      policy: DATA.policyFromForm(state),
      candidates: DATA.buildCandidates(state),
      expected_updated_at: state.task.updated_at,
      approved: true,
      backup_id: state.selectedBackupId,
      request_id: state.requestId,
      previewed_at: state.previewedAt,
      expected_last_owner_response_at: state.preview.last_owner_response_at || null,
    };
    return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/redistribution-execute", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(payload),
    }).then(function (result) {
      state.busy = false;
      if (accept) accept.setAttribute("aria-busy", "false");
      state.preview = result.preview || state.preview;
      renderPreview(state.preview);
      setStatus(T("tasks-redistribute-moved", "Task moved once."));
      if (typeof window.showToast === "function") {
        window.showToast(T("tasks-redistribute-moved", "Task moved once."), "success");
      }
      if (window.htmx && typeof window.htmx.trigger === "function") {
        window.htmx.trigger(document.body, "taskCreated");
      }
      if (typeof window.loadTaskDetails === "function" && window.TasksState.selectedTaskId === state.taskId) {
        window.loadTaskDetails(state.taskId);
      }
      return true;
    }).catch(function (error) {
      state.busy = false;
      if (accept) { accept.disabled = false; accept.setAttribute("aria-busy", "false"); }
      if (error && error.body && error.body.preview) renderPreview(error.body.preview);
      setStatus(T("tasks-redistribute-failed", "Redistribution failed: {error}", { error: error.message }), true);
      return false;
    });
  }

  function recordDecision(decision) {
    if (state.busy || !state.task) {
      setStatus(T(decision === "defer" ? "tasks-redistribute-deferred" : "tasks-redistribute-rejected",
        decision === "defer" ? "Move deferred." : "Move rejected."));
      closeTaskRedistribution();
      return Promise.resolve(false);
    }
    state.busy = true;
    var requestId = "redist-" + decision + "-" + state.taskId + "-" + Date.now();
    return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/redistribution-execute", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        decision: decision,
        expected_updated_at: state.task.updated_at,
        request_id: requestId,
      }),
    }).then(function () {
      state.busy = false;
      setStatus(T(decision === "defer" ? "tasks-redistribute-deferred" : "tasks-redistribute-rejected",
        decision === "defer" ? "Move deferred." : "Move rejected."));
      closeTaskRedistribution();
      return true;
    }).catch(function (error) {
      state.busy = false;
      setStatus(T("tasks-redistribute-failed", "Redistribution failed: {error}", { error: error.message }), true);
      return false;
    });
  }

  function deferTaskRedistribution() {
    return recordDecision("defer");
  }

  function rejectTaskRedistribution() {
    return recordDecision("reject");
  }

  window.openTaskRedistribution = openTaskRedistribution;
  window.closeTaskRedistribution = closeTaskRedistribution;
  window.previewTaskRedistribution = previewTaskRedistribution;
  window.acceptTaskRedistribution = acceptTaskRedistribution;
  window.deferTaskRedistribution = deferTaskRedistribution;
  window.rejectTaskRedistribution = rejectTaskRedistribution;
})(window, document);
