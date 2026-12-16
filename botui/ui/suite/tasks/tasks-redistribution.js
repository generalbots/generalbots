// #4311 — overdue-work redistribution preview, explicit approval and optional
// delegated automatic handoff. Preview never writes; accept calls the
// revision-checked execute endpoint and replays the same request id on retry.
(function (window, document) {
  "use strict";

  var state = {
    taskId: null,
    task: null,
    preview: null,
    previewSeq: 0,
    requestId: null,
    actorId: null,
    users: [],
    people: [],
    timeOff: [],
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

  function toDate(value) {
    if (!value) return null;
    var parsed = new Date(value);
    return isNaN(parsed.getTime()) ? null : parsed;
  }

  function personForUser(user) {
    if (!user) return null;
    return state.people.filter(function (person) {
      if (!person) return false;
      if (person.user_id && String(person.user_id) === String(user.id)) return true;
      return user.email && person.email &&
        String(person.email).toLowerCase() === String(user.email).toLowerCase();
    })[0] || null;
  }

  function skillsFor(person) {
    var fields = person && person.custom_fields;
    var raw = fields && fields.skills;
    if (Array.isArray(raw)) return raw.map(String).filter(Boolean);
    if (typeof raw === "string") {
      return raw.split(",").map(function (part) { return part.trim(); }).filter(Boolean);
    }
    return null;
  }

  function onLeave(person, now) {
    var personId = person && person.id;
    if (!personId) return false;
    return state.timeOff.some(function (entry) {
      if (!entry) return false;
      if (entry.person_id && String(entry.person_id) !== String(personId)) return false;
      var status = String(entry.status || "approved").toLowerCase();
      if (status !== "approved") return false;
      var start = toDate(entry.start_date || entry.date);
      var end = toDate(entry.end_date || entry.start_date || entry.date);
      return !!start && !!end && start <= now && now <= end;
    });
  }

  function userLabel(id) {
    var user = state.users.filter(function (row) { return String(row.id) === String(id); })[0];
    if (!user) return id || T("tasks-assignee-unassigned", "Unassigned");
    return user.label || user.username || user.email || String(id);
  }

  function buildCandidates() {
    var now = new Date();
    var model = window.GBTasksCapacity;
    return state.users.map(function (user) {
      var person = personForUser(user);
      var weekly = model ? model.weeklyHoursFor(person) : 40;
      var available = weekly;
      if (model) {
        available = model.compute({
          weekStart: now,
          workingHours: weekly,
          personId: person && person.id,
          timeOff: state.timeOff,
        }).totals.capacity;
      }
      return {
        user_id: user.id,
        active: true,
        on_leave: onLeave(person, now),
        skills: skillsFor(person),
        team_id: person && (person.team_id || person.department_id) || null,
        project_ids: [],
        available_hours: available,
        committed_hours: 0,
        hours_before_deadline: available,
        active_work_unknown: false,
      };
    });
  }

  function policyFromForm() {
    var mode = byId("task-redistribute-mode");
    var active = byId("task-redistribute-active");
    var automatic = mode && mode.value === "automatic" && !!(active && active.checked);
    var now = new Date();
    return {
      trigger: "overdue",
      grace_business_days: 1,
      required_skills: [],
      backup_pool: [],
      max_moves: 1,
      cooldown_days: 7,
      mode: mode ? mode.value : "propose",
      active: automatic,
      authorized_by: automatic ? state.actorId : null,
      authorized_at: automatic && state.actorId ? now.toISOString() : null,
      expires_at: automatic && state.actorId
        ? new Date(now.getTime() + 7 * 86400000).toISOString()
        : null,
      moves_in_window: 0,
    };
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
    panel.textContent = "";
    var proposed = preview.proposed_assignee_id ? userLabel(preview.proposed_assignee_id) : T("tasks-redistribute-none", "No change proposed");
    panel.appendChild(line(T("tasks-redistribute-reason-code", "Reason: {code}", { code: preview.reason }), preview.intervention_due ? T("tasks-redistribute-yes", "Yes") : T("tasks-redistribute-no", "No")));
    panel.appendChild(line(T("tasks-redistribute-due", "Why intervention is due"), preview.intervention_due ? T("tasks-redistribute-yes", "Yes") : T("tasks-redistribute-no", "No")));
    panel.appendChild(line(T("tasks-redistribute-response", "Last response"), preview.last_owner_response_at || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-deadline", "Deadline"), preview.original_due_at || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-predecessors", "Unfinished predecessors"), (preview.blocked_by || []).join(", ") || T("tasks-redistribute-none-label", "—")));
    panel.appendChild(line(T("tasks-redistribute-proposed", "Proposed new owner"), proposed));
    panel.appendChild(line(T("tasks-redistribute-remaining", "Estimated remaining hours"), formatHours(preview.remaining_hours)));
    panel.appendChild(line(T("tasks-redistribute-capacity", "Capacity before → after"), formatHours(preview.capacity_before) + " → " + formatHours(preview.capacity_after)));
    var excluded = (preview.candidates || []).filter(function (row) { return !row.eligible; });
    if (excluded.length) {
      panel.appendChild(line(T("tasks-redistribute-excluded", "Excluded candidates"), excluded.map(function (row) {
        return userLabel(row.user_id) + " (" + (row.reason || "excluded") + ")";
      }).join("; ")));
    }
    var accept = byId("task-redistribute-accept-btn");
    if (accept) accept.disabled = !preview.proposed_assignee_id || preview.action === "exception" || preview.action === "none";
  }

  function loadReferenceData() {
    return Promise.all([
      fetchJson("/api/directory/users").catch(function () { return { users: [] }; }),
      fetchJson("/api/people?limit=200").catch(function () { return []; }),
      fetchJson("/api/people/time-off?limit=200").catch(function () { return []; }),
      fetchJson("/api/auth/me").catch(function () { return null; }),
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
          label: row.username && row.email ? row.username + " · " + row.email : (row.username || row.email || ""),
        };
      });
      state.people = Array.isArray(results[1]) ? results[1] : (results[1] && results[1].people) || [];
      state.timeOff = Array.isArray(results[2]) ? results[2] : (results[2] && results[2].time_off) || [];
      var me = results[3];
      state.actorId = me && (me.id || me.user_id || me.sub) || null;
    });
  }

  function previewTaskRedistribution() {
    if (!state.taskId || state.busy) return Promise.resolve();
    var seq = ++state.previewSeq;
    state.requestId = null;
    setStatus(T("tasks-redistribute-loading", "Checking eligible backups…"));
    return loadReferenceData().then(function () {
      return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/redistribution-preview", {
        method: "POST",
        headers: authHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ policy: policyFromForm(), candidates: buildCandidates() }),
      });
    }).then(function (preview) {
      if (seq !== state.previewSeq) return;
      state.preview = preview;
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
    if (state.busy || !state.task || !state.preview || !state.preview.proposed_assignee_id) {
      return Promise.resolve(false);
    }
    state.busy = true;
    var accept = byId("task-redistribute-accept-btn");
    if (accept) { accept.disabled = true; accept.setAttribute("aria-busy", "true"); }
    if (!state.requestId) {
      state.requestId = "redist-" + state.taskId + "-" + (state.task.updated_at || "") + "-" + Date.now();
    }
    setStatus(T("tasks-redistribute-saving", "Moving the task…"));
    return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/redistribution-execute", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({
        policy: policyFromForm(),
        candidates: buildCandidates(),
        expected_updated_at: state.task.updated_at,
        approved: true,
        request_id: state.requestId,
      }),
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
      setStatus(T("tasks-redistribute-failed", "Redistribution failed: {error}", { error: error.message }), true);
      return false;
    });
  }

  function deferTaskRedistribution() {
    setStatus(T("tasks-redistribute-deferred", "Move deferred."));
    closeTaskRedistribution();
  }

  function rejectTaskRedistribution() {
    setStatus(T("tasks-redistribute-rejected", "Move rejected."));
    closeTaskRedistribution();
  }

  window.openTaskRedistribution = openTaskRedistribution;
  window.closeTaskRedistribution = closeTaskRedistribution;
  window.previewTaskRedistribution = previewTaskRedistribution;
  window.acceptTaskRedistribution = acceptTaskRedistribution;
  window.deferTaskRedistribution = deferTaskRedistribution;
  window.rejectTaskRedistribution = rejectTaskRedistribution;
})(window, document);
