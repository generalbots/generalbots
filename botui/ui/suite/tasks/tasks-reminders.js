// #4305 — reminder policy, next action and per-state delivery feedback for
// ordinary human tasks. Background delivery runs on the server scheduler even
// when the Tasks tab is closed; this panel only edits the approved rule and
// reads the durable job states.
"use strict";

(function (window, document) {
  var state = {
    taskId: "",
    seq: 0,
    task: null,
    detail: null,
    notice: "",
    loadError: "",
    busy: false,
    requestId: ""
  };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function headers(extra) {
    var base = Object.assign({ "Content-Type": "application/json" }, extra || {});
    if (typeof window.authHeaders === "function") {
      try { base = window.authHeaders(base); } catch (_error) { /* keep base */ }
    } else if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
      try { base = window.GBShared.auth.headers(base); } catch (_error) { /* keep base */ }
    }
    var hasCsrf = Object.keys(base).some(function (key) { return key.toLowerCase() === "x-csrf-token"; });
    if (!hasCsrf) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) {
        try { base["X-CSRF-Token"] = decodeURIComponent(match[1]); } catch (_error) { base["X-CSRF-Token"] = match[1]; }
      }
    }
    return base;
  }

  function newRequestId() {
    try {
      if (window.crypto && typeof window.crypto.randomUUID === "function") {
        return window.crypto.randomUUID();
      }
    } catch (_error) { /* fall through */ }
    return "rem-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function formatTime(value) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try {
      return date.toLocaleString(window.GB_LOCALE || undefined);
    } catch (_error) {
      return date.toISOString();
    }
  }

  var STAGES = {
    advance: "tasks-reminder-stage-advance",
    grace: "tasks-reminder-stage-grace",
    followup: "tasks-reminder-stage-followup",
    escalation: "tasks-reminder-stage-escalation",
    redistribute: "tasks-reminder-stage-redistribute",
    exception: "tasks-reminder-stage-exception"
  };

  function stageLabel(stage) {
    var key = STAGES[stage] || "tasks-reminder-stage-exception";
    return t(key, stage || "", {});
  }

  function statusLabel(status) {
    var key = "tasks-reminder-status-" + String(status || "").replace(/_/g, "-");
    return t(key, status || "", {});
  }

  function policyStatusLabel(status) {
    if (status === "active") return t("tasks-reminder-policy-active", "Active", {});
    if (status === "paused") return t("tasks-reminder-policy-paused", "Paused", {});
    return t("tasks-reminder-policy-inactive", "Inactive", {});
  }

  function ensureHost() {
    var inspector = document.querySelector("#task-detail-content .gb-task-inspector");
    if (!inspector) return null;
    var host = inspector.querySelector("#task-deadline-panel");
    if (!host) {
      host = document.createElement("section");
      host.id = "task-deadline-panel";
      host.className = "detail-section-box gb-task-reminder-panel";
      host.setAttribute("aria-live", "polite");
      var deps = inspector.querySelector("#gb-task-dependencies");
      if (deps && deps.parentNode === inspector) {
        inspector.insertBefore(host, deps);
      } else {
        inspector.appendChild(host);
      }
    }
    return host;
  }

  function optionList(selected) {
    var source = document.getElementById("task-edit-assignee") || document.getElementById("task-create-assignee");
    var options = ['<option value="">' + esc(t("tasks-reminder-lead-none", "No lead", {})) + "</option>"];
    if (source) {
      Array.prototype.forEach.call(source.options || [], function (option) {
        if (!option.value) return;
        options.push(
          '<option value="' + esc(option.value) + '"' +
          (String(option.value) === String(selected) ? " selected" : "") + ">" +
          esc(option.textContent) + "</option>"
        );
      });
    }
    return options.join("");
  }

  function renderStates(detail) {
    var counts = detail.reminder_states || {};
    var keys = ["queued", "provider_accepted", "delivered", "failed", "suppressed", "acknowledged"];
    var rows = keys.map(function (status) {
      return '<div class="status-text" data-reminder-state="' + status + '"><strong>' +
        esc(statusLabel(status)) + ":</strong> " + esc(Number(counts[status] || 0)) + "</div>";
    }).join("");
    var jobs = (detail.reminders || []).slice(0, 10).map(function (job) {
      var line = esc(t("tasks-reminder-job-line", "{stage}: {status} (attempts: {attempts})", {
        stage: stageLabel(job.stage),
        status: statusLabel(job.status),
        attempts: Number(job.attempts || 0)
      }));
      if (job.next_attempt_at && (job.status === "queued" || job.status === "claimed")) {
        line += " · " + esc(t("tasks-reminder-job-next", "Next retry: {time}", {
          time: formatTime(job.next_attempt_at)
        }));
      }
      if (job.last_error) {
        line += " · " + esc(t("tasks-reminder-job-reason", "Reason: {reason}", {
          reason: job.last_error
        }));
      }
      return '<div class="status-text" data-reminder-job="' + esc(job.status) + '">' + line + "</div>";
    }).join("");
    return '<div class="section-label">' + esc(t("tasks-reminder-jobs-title", "Reminder delivery", {})) + "</div>" +
      rows + jobs;
  }

  function renderPanel(host, task) {
    var detail = state.detail || {};
    var policy = (detail.policies || [])[0] || {};
    var next = detail.next_action || {};
    var nextText = next.next_stage
      ? t("tasks-reminder-preview-result", "Next reminder: {stage} at {time}", {
          stage: stageLabel(next.next_stage),
          time: formatTime(next.next_at)
        })
      : t("tasks-reminder-next-none", "No reminder scheduled", {});

    var hints = "";
    if (state.loadError) {
      hints += '<div class="status-text task-capacity-error" role="alert" data-reminder-load-error>' +
        esc(state.loadError) + "</div>";
    }
    if (!task.assignee_id) {
      hints += '<div class="status-text" data-reminder-hint="unassigned">' +
        esc(t("tasks-reminder-unassigned", "Task is unassigned; no reminder will be sent.", {})) + "</div>";
    }
    if (!task.due_date) {
      hints += '<div class="status-text" data-reminder-hint="no-deadline">' +
        esc(t("tasks-reminder-no-deadline", "Set a due date before scheduling reminders.", {})) + "</div>";
    }

    var html =
      '<div class="section-label">' + esc(t("tasks-reminder-panel-title", "Reminder policy", {})) + "</div>" +
      '<div class="status-text" data-reminder-next-action><strong>' +
      esc(t("tasks-reminder-next-action", "Next action", {})) + ":</strong> " + esc(nextText) + "</div>" +
      '<div class="status-text" data-reminder-policy-status><strong>' +
      esc(t("label-status", "Status", {})) + ":</strong> " +
      esc(policyStatusLabel(policy.status || "inactive")) + "</div>" +
      hints +
      '<div class="form-group"><label for="task-reminder-advance">' +
      esc(t("tasks-reminder-field-advance", "Advance notice (minutes)", {})) + "</label>" +
      '<input id="task-reminder-advance" type="number" min="0" max="10080" value="' +
      esc(policy.advance_minutes != null ? policy.advance_minutes : 60) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-grace">' +
      esc(t("tasks-reminder-field-grace", "Grace period (minutes)", {})) + "</label>" +
      '<input id="task-reminder-grace" type="number" min="0" max="10080" value="' +
      esc(policy.grace_minutes != null ? policy.grace_minutes : 30) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-attempts">' +
      esc(t("tasks-reminder-field-max-attempts", "Maximum attempts", {})) + "</label>" +
      '<input id="task-reminder-attempts" type="number" min="1" max="10" value="' +
      esc(policy.max_attempts != null ? policy.max_attempts : 3) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-backoff">' +
      esc(t("tasks-reminder-field-backoff", "Retry backoff (seconds)", {})) + "</label>" +
      '<input id="task-reminder-backoff" type="number" min="0" max="86400" value="' +
      esc(policy.retry_backoff_seconds != null ? policy.retry_backoff_seconds : 300) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-timezone">' +
      esc(t("tasks-reminder-field-timezone", "Time zone", {})) + "</label>" +
      '<input id="task-reminder-timezone" type="text" value="' +
      esc(policy.timezone || task.due_timezone || "UTC") + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-workday-start">' +
      esc(t("tasks-reminder-field-workday-start", "Workday start (minutes after midnight)", {})) + "</label>" +
      '<input id="task-reminder-workday-start" type="number" min="0" max="1439" value="' +
      esc(policy.workday_start_minute != null ? policy.workday_start_minute : 540) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-workday-end">' +
      esc(t("tasks-reminder-field-workday-end", "Workday end (minutes after midnight)", {})) + "</label>" +
      '<input id="task-reminder-workday-end" type="number" min="0" max="1440" value="' +
      esc(policy.workday_end_minute != null ? policy.workday_end_minute : 1020) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-holidays">' +
      esc(t("tasks-reminder-field-holidays", "Holidays (YYYY-MM-DD, comma-separated)", {})) + "</label>" +
      '<input id="task-reminder-holidays" type="text" value="' +
      esc((policy.holidays || []).join(", ")) + '" /></div>' +
      '<div class="form-group"><label for="task-reminder-lead">' +
      esc(t("tasks-reminder-field-lead", "Escalation lead", {})) + "</label>" +
      '<select id="task-reminder-lead">' + optionList(policy.escalation_lead_id || "") + "</select></div>" +
      '<div class="form-group"><label for="task-reminder-eta">' +
      esc(t("tasks-reminder-eta-label", "New ETA", {})) + "</label>" +
      '<input id="task-reminder-eta" type="datetime-local" /></div>' +
      '<div class="task-reminder-actions">' +
      '<button type="button" class="btn-secondary" data-gb-reminder-action="preview">' +
      esc(t("tasks-reminder-action-preview", "Preview", {})) + "</button>" +
      '<button type="button" class="btn-primary" data-gb-reminder-action="approve">' +
      esc(t("tasks-reminder-action-approve", "Approve policy", {})) + "</button>" +
      '<button type="button" class="btn-secondary" data-gb-reminder-action="pause">' +
      esc(t("tasks-reminder-action-pause", "Pause", {})) + "</button>" +
      '<button type="button" class="btn-secondary" data-gb-reminder-action="resume">' +
      esc(t("tasks-reminder-action-resume", "Resume", {})) + "</button>" +
      '<button type="button" class="btn-secondary" data-gb-reminder-action="acknowledge">' +
      esc(t("tasks-reminder-action-acknowledge", "Acknowledge", {})) + "</button>" +
      '<button type="button" class="btn-secondary" data-gb-reminder-action="eta">' +
      esc(t("tasks-reminder-action-eta", "Propose new ETA", {})) + "</button>" +
      "</div>" +
      '<div id="task-reminder-status" class="status-text" role="status" aria-live="polite">' +
      esc(state.notice) + "</div>" +
      renderStates(detail);

    host.innerHTML = html;
    host.dataset.taskId = state.taskId;
    if (!host.dataset.gbReminderBound) {
      host.dataset.gbReminderBound = "1";
      host.addEventListener("click", onClick);
    }
  }

  function policyPayload(action) {
    var fields = {
      action: action,
      advance_minutes: Number(document.getElementById("task-reminder-advance").value || 0),
      grace_minutes: Number(document.getElementById("task-reminder-grace").value || 0),
      max_attempts: Number(document.getElementById("task-reminder-attempts").value || 1),
      retry_backoff_seconds: Number(document.getElementById("task-reminder-backoff").value || 0),
      timezone: document.getElementById("task-reminder-timezone").value || "UTC",
      workday_start_minute: Number(document.getElementById("task-reminder-workday-start").value || 0),
      workday_end_minute: Number(document.getElementById("task-reminder-workday-end").value || 0),
      holidays: (document.getElementById("task-reminder-holidays").value || "")
        .split(",").map(function (item) { return item.trim(); }).filter(Boolean)
    };
    var lead = document.getElementById("task-reminder-lead");
    if (lead && lead.value) fields.escalation_lead_id = lead.value;
    if (action === "preview") fields.preview = true;
    if (state.task && state.task.updated_at) fields.expected_updated_at = state.task.updated_at;
    if (action !== "preview") fields.request_id = state.requestId;
    return fields;
  }

  function sendAction(action) {
    if (state.busy || !state.taskId) return;
    if (!state.requestId) state.requestId = newRequestId();
    var isResponse = action === "acknowledge" || action === "eta";
    var body;
    var url;
    if (isResponse) {
      body = {
        kind: action,
        request_id: state.requestId
      };
      if (state.task && state.task.updated_at) body.expected_updated_at = state.task.updated_at;
      if (state.detail && state.detail.latest_owner_reminder_id) {
        body.reminder_id = state.detail.latest_owner_reminder_id;
      }
      if (action === "eta") {
        var etaField = document.getElementById("task-reminder-eta");
        var raw = etaField && etaField.value ? etaField.value : "";
        var date = raw ? new Date(raw) : null;
        if (!date || isNaN(date.getTime())) {
          state.notice = t("tasks-reminder-error", "Could not update the reminder policy.", {});
          if (state.task) renderPanel(ensureHost(), state.task);
          return;
        }
        body.proposed_eta = date.toISOString();
      }
      url = "/api/tasks/" + encodeURIComponent(state.taskId) + "/deadline/respond";
    } else {
      body = policyPayload(action);
      url = "/api/tasks/" + encodeURIComponent(state.taskId) + "/deadline/policy";
    }
    state.busy = true;
    state.notice = "";
    var taskId = state.taskId;
    fetch(url, {
      method: "POST",
      headers: headers(),
      credentials: "same-origin",
      body: JSON.stringify(body)
    })
      .then(function (response) {
        return response.text().then(function (text) {
          var data = {};
          try { data = text ? JSON.parse(text) : {}; } catch (_error) { data = {}; }
          return { ok: response.ok, status: response.status, data: data || {} };
        });
      })
      .then(function (result) {
        state.busy = false;
        if (state.taskId !== taskId) return;
        if (!result.ok) {
          state.notice = result.data.message || result.data.error ||
            (result.status === 401 || result.status === 403
              ? t("tasks-sign-in-to-load", "Sign in to load tasks.", {})
              : t("tasks-reminder-error", "Could not update the reminder policy.", {}));
          if (state.task) renderPanel(ensureHost(), state.task);
          return;
        }
        state.requestId = "";
        state.notice = t("tasks-reminder-saved", "Reminder policy updated.", {});
        if (result.data.task) state.task = result.data.task;
        if (result.data.deadline) state.detail = result.data.deadline;
        if (action === "preview" && result.data.next_action) {
          state.detail = state.detail || {};
          state.detail.next_action = result.data.next_action;
          state.notice = t("tasks-reminder-preview-result", "Next reminder: {stage} at {time}", {
            stage: stageLabel(result.data.next_action.next_stage),
            time: formatTime(result.data.next_action.next_at)
          });
        }
        if (action !== "preview" && typeof window.loadTaskDetails === "function") {
          window.loadTaskDetails(taskId);
        } else if (state.task) {
          renderPanel(ensureHost(), state.task);
        }
      })
      .catch(function () {
        state.busy = false;
        if (state.taskId !== taskId) return;
        state.notice = t("tasks-reminder-error", "Could not update the reminder policy.", {});
        if (state.task) renderPanel(ensureHost(), state.task);
      });
  }

  function onClick(event) {
    var target = event.target && event.target.closest
      ? event.target.closest("[data-gb-reminder-action]")
      : null;
    if (!target) return;
    event.preventDefault();
    sendAction(target.getAttribute("data-gb-reminder-action"));
  }

  function load(task) {
    if (!task || !task.id) return;
    var host = ensureHost();
    if (!host) return;
    var taskId = String(task.id);
    if (state.taskId !== taskId) {
      state.taskId = taskId;
      state.detail = null;
      state.notice = "";
      state.loadError = "";
      state.requestId = "";
    }
    state.task = task;
    var seq = ++state.seq;
    fetch("/api/tasks/" + encodeURIComponent(taskId) + "/deadline", {
      headers: headers(),
      credentials: "same-origin"
    })
      .then(function (response) {
        return response.text().then(function (text) {
          var data = {};
          try { data = text ? JSON.parse(text) : {}; } catch (_error) { data = {}; }
          if (!response.ok) {
            var failure = new Error(data.message || data.error || ("HTTP " + response.status));
            failure.status = response.status;
            throw failure;
          }
          return data;
        });
      })
      .then(function (data) {
        if (seq !== state.seq || state.taskId !== taskId) return;
        state.detail = (data && data.deadline) || {};
        state.loadError = "";
        if (data && data.task) state.task = data.task;
        renderPanel(host, state.task);
      })
      .catch(function (error) {
        if (seq !== state.seq || state.taskId !== taskId) return;
        state.detail = {};
        state.loadError = (error && (error.status === 401 || error.status === 403))
          ? ((error && error.message) || t("tasks-sign-in-to-load", "Sign in to load tasks.", {}))
          : t("tasks-load-error", "Could not load tasks.", {});
        renderPanel(host, state.task);
      });
  }

  function render(task) {
    var host = ensureHost();
    if (!host) return;
    if (!task || !task.id) {
      host.innerHTML = "";
      return;
    }
    state.task = task;
    load(task);
  }

  window.GBTasksReminders = { render: render, load: load };
})(window, document);
