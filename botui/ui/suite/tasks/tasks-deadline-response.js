// #4304 — owner replies, blockers and revised ETAs before escalation.
// Loads the deadline read model for the selected task, shows the original
// commitment beside the current deadline and proposed ETA, and posts replies
// bound to the task revision, owner and delivered reminder with one stable
// request id per attempt.
(function (window, document) {
  "use strict";

  var state = {
    taskId: null,
    task: null,
    deadline: {},
    seq: 0,
    busy: false,
    action: null,
    pendingRequestId: null,
    blockerTasksLoadedFor: null,
  };

  function interpolate(text, params) {
    var values = params && typeof params === "object" ? params : {};
    return String(text).replace(/\{\s*\$?\s*([^{}\s]+)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(values, name) ? String(values[name]) : token;
    });
  }

  function T(key, fallback, params) {
    var text = String(fallback == null ? key : fallback);
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, text, params || {}); } catch (_error) { /* use fallback */ }
    }
    // gbT is provided by the shell, but the Tasks panel can also be rendered
    // during shell startup or with a legacy translator. Interpolate the
    // returned value so Fluent-style `{ $name }` placeholders never reach the
    // user as literal text.
    return interpolate(text, params);
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function authHeaders(extra) {
    var base = Object.assign({ Accept: "application/json" }, extra || {});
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

  function fetchJson(url, options) {
    var init = Object.assign({ credentials: "same-origin", headers: authHeaders() }, options || {});
    return window.fetch(url, init).then(function (response) {
      return response.text().then(function (text) {
        var body = null;
        try { body = text ? JSON.parse(text) : null; } catch (_error) { body = null; }
        if (!response.ok) {
          var detail = body && (body.message || body.error);
          var failure = new Error(detail || ("HTTP " + response.status));
          failure.status = response.status;
          failure.code = body && body.error;
          failure.body = body;
          throw failure;
        }
        return body || {};
      });
    });
  }

  function newRequestId() {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
      return window.crypto.randomUUID();
    }
    return "resp-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function formatValue(value) {
    if (!value) return T("tasks-deadline-none", "—");
    if (typeof window.gbFormatDateTime === "function") {
      try {
        var formatted = window.gbFormatDateTime(new Date(value));
        if (formatted) return formatted;
      } catch (_error) { /* fall through */ }
    }
    return String(value);
  }

  function formatTaskDue(task) {
    if (!task) return T("tasks-deadline-none", "—");
    if (window.GBTasksDeadline && typeof window.GBTasksDeadline.describeTaskDeadline === "function") {
      try { return window.GBTasksDeadline.describeTaskDeadline(task); } catch (_error) { /* fall through */ }
    }
    return formatValue(task.due_date);
  }

  function kindLabel(kind) {
    var key = "tasks-response-kind-" + String(kind || "none").replace(/_/g, "-");
    var fallback = {
      acknowledge: "Acknowledgment",
      eta: "Proposed ETA",
      blocker: "Blocker",
      "request-help": "Help request",
      complete: "Marked done",
      none: "No response",
    }[String(kind || "none").replace(/_/g, "-")] || String(kind || "");
    return T(key, fallback);
  }

  function decisionLabel(decision) {
    if (decision === "pending_review") return T("tasks-deadline-eta-pending", "Pending review");
    if (decision === "accepted") return T("tasks-deadline-eta-accepted", "Accepted");
    if (decision === "rejected") return T("tasks-deadline-eta-rejected", "Rejected");
    return T("tasks-deadline-decision-recorded", "Recorded");
  }

  function stageLabel(stage) {
    if (!stage) return T("tasks-deadline-none", "—");
    return T("tasks-deadline-stage-" + stage, String(stage));
  }

  function actorLabel(role) {
    var normalizedRole = String(role || "unassigned").replace(/_/g, "-");
    var key = "tasks-deadline-actor-" + normalizedRole;
    var fallback = {
      owner: "Task owner",
      lead: "Designated lead",
      blocker_owner: "Blocking task owner",
      reviewer: "Reviewer",
      unassigned: "No one assigned",
    }[role || "unassigned"] || "No one assigned";
    return T(key, fallback);
  }

  function isClosedStatus(status) {
    return ["done", "complete", "completed", "resolved", "canceled", "cancelled"].indexOf(
      String(status || "").trim().toLowerCase()
    ) !== -1;
  }

  function errorText(error) {
    var code = error && error.code;
    if (code === "auth_required" || (error && error.status === 401)) {
      return (error && error.message) || T("tasks-sign-in-to-load", "Sign in to load tasks.");
    }
    if (code === "reminder_expired" || (error && error.status === 410)) {
      return T("tasks-deadline-expired", "This reminder link has expired. Reopen the task to see the latest state.");
    }
    if (code === "task_closed" || (error && error.status === 409 && /closed/i.test(String(error.message || "")))) {
      return T("tasks-deadline-closed", "This task is already closed.");
    }
    if (code === "former_owner") {
      return T("tasks-deadline-former-owner", "Only the current owner can answer this reminder.");
    }
    if (code === "conflict" || code === "already_decided" || (error && error.status === 409)) {
      return T("tasks-deadline-conflict", "The task changed since this reminder was opened. Reload and try again.");
    }
    var detail = (error && error.message) || "";
    return T("tasks-deadline-failed", "Could not record the response: { $error }", { error: detail });
  }

  function line(label, value) {
    return '<div class="task-deadline-row"><span class="task-deadline-label">' +
      esc(label) + ":</span> <span>" + value + "</span></div>";
  }

  function responseRow(response) {
    var meta = T("tasks-deadline-response-meta", "{ $kind } · { $time } · { $decision }", {
      kind: kindLabel(response.kind),
      time: formatValue(response.created_at),
      decision: decisionLabel(response.decision),
    });
    var parts = [];
    if (response.proposed_eta) {
      parts.push(T("tasks-deadline-proposed-eta", "Proposed ETA") + ": " + esc(formatValue(response.proposed_eta)));
    }
    if (response.message) parts.push(esc(response.message));
    var review = "";
    if (response.kind === "eta" && response.decision === "pending_review") {
      review = '<div class="task-deadline-review-actions">' +
        '<button type="button" class="btn-secondary" data-gb-deadline-review="accept" data-response-id="' +
        esc(response.id) + '">' + esc(T("tasks-deadline-eta-accept", "Accept ETA")) + "</button>" +
        '<button type="button" class="btn-secondary" data-gb-deadline-review="reject" data-response-id="' +
        esc(response.id) + '">' + esc(T("tasks-deadline-eta-reject", "Reject ETA")) + "</button>" +
        "</div>";
    }
    return '<div class="task-deadline-response-item">' +
      '<div class="task-deadline-response-meta">' + esc(meta) + "</div>" +
      (parts.length ? '<div class="task-deadline-response-body">' + parts.join(" · ") + "</div>" : "") +
      review + "</div>";
  }

  function render() {
    var section = byId("task-deadline-section");
    if (!section) return;
    var task = state.task || {};
    var deadline = state.deadline || {};
    var responses = Array.isArray(deadline.responses) ? deadline.responses : [];
    var latest = deadline.latest_response || responses[0] || null;
    var latestEta = null;
    for (var i = 0; i < responses.length; i += 1) {
      if (responses[i] && responses[i].kind === "eta") { latestEta = responses[i]; break; }
    }
    var blockers = Array.isArray(deadline.blockers) ? deadline.blockers : [];

    var html = "";
    html += line(
      T("tasks-deadline-original-commitment", "Original commitment"),
      esc(formatValue(deadline.original_due_date || task.original_due_date || task.due_date))
    );
    html += line(T("tasks-deadline-current-deadline", "Current deadline"), esc(formatTaskDue(task)));
    html += line(
      T("tasks-deadline-proposed-eta", "Proposed ETA"),
      latestEta
        ? esc(formatValue(latestEta.proposed_eta)) + " · " + esc(decisionLabel(latestEta.decision))
        : esc(T("tasks-deadline-none", "—"))
    );
    html += line(
      T("tasks-deadline-latest-response", "Latest response"),
      latest
        ? esc(kindLabel(latest.kind)) + " · " + esc(formatValue(latest.created_at)) +
          (latest.message ? " · " + esc(latest.message) : "")
        : esc(T("tasks-deadline-no-response", "No response yet"))
    );
    if (blockers.length) {
      html += line(
        T("tasks-deadline-blocker", "Blocker"),
        blockers.map(function (blocker) {
          return esc(T("tasks-deadline-blocked-by", "Blocked by { $task } ({ $status })", {
            task: blocker.title || blocker.id,
            status: blocker.status || "",
          }));
        }).join("<br>")
      );
    } else {
      html += line(T("tasks-deadline-blocker", "Blocker"), esc(T("tasks-deadline-no-blocker", "No blocker reported")));
    }
    var nextJob = deadline.next_job;
    var nextText = nextJob
      ? T("tasks-deadline-next-check-value", "{ $stage } at { $time }", {
          stage: stageLabel(nextJob.stage),
          time: formatValue(nextJob.scheduled_for),
        })
      : T("tasks-deadline-no-next-check", "No next check scheduled");
    html += line(T("tasks-deadline-next-check", "Next check"), esc(nextText));
    var actor = deadline.expected_actor || {};
    html += line(
      T("tasks-deadline-expected-actor", "Expected to act"),
      esc(actorLabel(actor.role))
    );

    var exceptions = Array.isArray(deadline.exceptions) ? deadline.exceptions : [];
    if (exceptions.length) {
      html += '<div class="task-deadline-exception" role="alert">' +
        "<strong>" + esc(T("tasks-deadline-exception", "Escalation exception")) + ":</strong> " +
        esc(T("tasks-deadline-exception-detail", "A configured recipient or lead is missing; choose who should act.")) +
        "</div>";
    }

    var summary = byId("task-deadline-summary");
    if (summary) summary.innerHTML = html;

    var history = byId("task-deadline-history");
    if (history) {
      history.innerHTML = responses.length
        ? '<div class="section-label">' + esc(T("tasks-deadline-history", "Reply history")) + "</div>" +
          responses.map(responseRow).join("")
        : "";
    }

    var closed = isClosedStatus(task.status);
    var hasOwner = !!(task && task.assignee_id);
    if (closed) closeForm();
    var actions = byId("task-deadline-actions");
    if (actions) {
      actions.querySelectorAll("[data-gb-deadline-action]").forEach(function (button) {
        button.disabled = closed || !hasOwner || state.busy;
      });
    }
    section.style.display = "block";
  }

  function setError(message) {
    var node = byId("task-deadline-error");
    if (node) node.textContent = message || "";
  }

  function loadBlockerTasks() {
    var select = byId("task-deadline-blocker");
    if (!select || !state.taskId) return Promise.resolve();
    if (state.blockerTasksLoadedFor === state.taskId) return Promise.resolve();
    state.blockerTasksLoadedFor = state.taskId;
    return fetchJson("/api/tasks", { headers: authHeaders({ Accept: "application/json" }) })
      .then(function (body) {
        var tasks = body && Array.isArray(body.tasks) ? body.tasks : [];
        tasks.forEach(function (task) {
          if (!task || !task.id || String(task.id) === String(state.taskId)) return;
          var option = document.createElement("option");
          option.value = String(task.id);
          option.textContent = (task.title || String(task.id)) + " (" + (task.status || "") + ")";
          select.appendChild(option);
        });
      })
      .catch(function () {
        state.blockerTasksLoadedFor = null;
      });
  }

  function openForm(action) {
    if (state.busy) return;
    state.action = action;
    state.pendingRequestId = newRequestId();
    setError("");
    var form = byId("task-deadline-form");
    var kind = byId("task-deadline-kind");
    var etaGroup = byId("task-deadline-eta-group");
    var blockerGroup = byId("task-deadline-blocker-group");
    var message = byId("task-deadline-message");
    if (kind) kind.value = action;
    if (etaGroup) etaGroup.style.display = action === "eta" ? "block" : "none";
    if (blockerGroup) blockerGroup.style.display = action === "blocker" ? "block" : "none";
    var eta = byId("task-deadline-eta");
    if (eta) {
      eta.required = action === "eta";
      if (action === "eta" && !eta.value) {
        var now = new Date();
        eta.value = now.getFullYear() + "-" + String(now.getMonth() + 1).padStart(2, "0") +
          "-" + String(now.getDate()).padStart(2, "0") + "T" +
          String(now.getHours()).padStart(2, "0") + ":" + String(now.getMinutes()).padStart(2, "0");
      }
    }
    if (message) message.value = "";
    if (form) form.style.display = "block";
    if (action === "blocker") loadBlockerTasks().then(function () {
      var select = byId("task-deadline-blocker");
      if (select) select.focus();
    });
    if (eta && action === "eta") eta.focus();
  }

  function closeForm() {
    var form = byId("task-deadline-form");
    if (form) form.style.display = "none";
    state.action = null;
    state.pendingRequestId = null;
    var message = byId("task-deadline-message");
    if (message) message.value = "";
  }

  function setBusy(busy) {
    state.busy = !!busy;
    var form = byId("task-deadline-form");
    if (form) {
      form.querySelectorAll("button, input, select, textarea").forEach(function (node) {
        node.disabled = !!busy;
      });
    }
    var actions = byId("task-deadline-actions");
    if (actions) {
      actions.querySelectorAll("[data-gb-deadline-action]").forEach(function (node) {
        node.disabled = !!busy || isClosedStatus(state.task && state.task.status) ||
          !(state.task && state.task.assignee_id);
      });
    }
  }

  function refreshAfterChange() {
    var taskId = state.taskId;
    if (!taskId) return;
    if (typeof window.htmx !== "undefined" && window.htmx.trigger) {
      window.htmx.trigger(document.body, "taskCreated");
    }
    if (window.GBTasksDeadlineResponse) window.GBTasksDeadlineResponse.load(taskId);
  }

  function submitForm(event) {
    if (event && typeof event.preventDefault === "function") event.preventDefault();
    if (state.busy || !state.taskId || !state.action) return;
    var kind = state.action;
    var etaField = byId("task-deadline-eta");
    var blockerField = byId("task-deadline-blocker");
    var messageField = byId("task-deadline-message");
    var etaValue = etaField ? etaField.value : "";
    if (kind === "eta") {
      var parsed = etaValue ? new Date(etaValue) : null;
      if (!parsed || isNaN(parsed.getTime())) {
        setError(T("tasks-due-date-invalid", "Enter a valid due date."));
        if (etaField) etaField.focus();
        return;
      }
    }
    if (!state.pendingRequestId) state.pendingRequestId = newRequestId();
    var body = {
      request_id: state.pendingRequestId,
      kind: kind,
      message: messageField && messageField.value.trim() ? messageField.value.trim() : null,
      proposed_eta: kind === "eta" && parsed ? parsed.toISOString() : null,
      blocker_task_id: kind === "blocker" && blockerField && blockerField.value ? blockerField.value : null,
      reminder_id: state.deadline && state.deadline.latest_owner_reminder_id
        ? state.deadline.latest_owner_reminder_id : null,
      expected_updated_at: state.task && state.task.updated_at ? state.task.updated_at : null,
    };
    setBusy(true);
    setError("");
    fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/deadline/respond", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json", Accept: "application/json" }),
      body: JSON.stringify(body),
    }).then(function () {
      setBusy(false);
      closeForm();
      if (typeof window.showToast === "function") {
        window.showToast(T("tasks-deadline-saved", "Response recorded"), "success");
      }
      refreshAfterChange();
    }).catch(function (error) {
      setBusy(false);
      setError(errorText(error));
      if (typeof window.showToast === "function") {
        window.showToast(errorText(error), "error");
      }
    });
  }

  function reviewEta(responseId, decision) {
    if (state.busy || !state.taskId || !responseId || !decision) return;
    setBusy(true);
    setError("");
    fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/deadline/eta/approve", {
      method: "POST",
      headers: authHeaders({ "Content-Type": "application/json", Accept: "application/json" }),
      body: JSON.stringify({
        response_id: responseId,
        decision: decision,
        expected_updated_at: state.task && state.task.updated_at ? state.task.updated_at : null,
      }),
    }).then(function () {
      setBusy(false);
      if (typeof window.showToast === "function") {
        window.showToast(T("tasks-deadline-eta-reviewed", "ETA reviewed"), "success");
      }
      refreshAfterChange();
    }).catch(function (error) {
      setBusy(false);
      setError(errorText(error));
      if (typeof window.showToast === "function") {
        window.showToast(errorText(error), "error");
      }
    });
  }

  function bind() {
    var section = byId("task-deadline-section");
    if (!section || section.dataset.gbDeadlineBound === "1") return;
    section.dataset.gbDeadlineBound = "1";
    section.addEventListener("click", function (event) {
      var actionButton = event.target && event.target.closest
        ? event.target.closest("[data-gb-deadline-action]") : null;
      if (actionButton) {
        event.preventDefault();
        openForm(actionButton.getAttribute("data-gb-deadline-action"));
        return;
      }
      var reviewButton = event.target && event.target.closest
        ? event.target.closest("[data-gb-deadline-review]") : null;
      if (reviewButton) {
        event.preventDefault();
        reviewEta(
          reviewButton.getAttribute("data-response-id"),
          reviewButton.getAttribute("data-gb-deadline-review")
        );
      }
    });
    var cancel = byId("task-deadline-cancel");
    if (cancel) cancel.addEventListener("click", function () { closeForm(); setError(""); });
    var form = byId("task-deadline-form");
    if (form) form.addEventListener("submit", submitForm);
  }

  function load(taskId) {
    bind();
    if (!taskId) return Promise.resolve();
    state.taskId = String(taskId);
    state.seq += 1;
    var seq = state.seq;
    if (state.blockerTasksLoadedFor !== state.taskId) {
      state.blockerTasksLoadedFor = null;
      var select = byId("task-deadline-blocker");
      if (select) select.innerHTML = '<option value="">' +
        esc(T("tasks-deadline-blocker-unselected", "Not a dependency blocker")) + "</option>";
    }
    closeForm();
    setError("");
    var section = byId("task-deadline-section");
    if (section) section.style.display = "block";
    var summary = byId("task-deadline-summary");
    if (summary) summary.textContent = T("xrm-loading", "Loading…");
    var history = byId("task-deadline-history");
    if (history) history.textContent = "";
    return fetchJson("/api/tasks/" + encodeURIComponent(state.taskId) + "/deadline", {
      headers: authHeaders({ Accept: "application/json" }),
    }).then(function (body) {
      if (seq !== state.seq) return;
      state.task = body.task || {};
      state.deadline = body.deadline || {};
      render();
    }).catch(function (error) {
      if (seq !== state.seq) return;
      state.task = null;
      state.deadline = {};
      if (summary) summary.textContent = "";
      var actions = byId("task-deadline-actions");
      if (actions) {
        actions.querySelectorAll("[data-gb-deadline-action]").forEach(function (button) {
          button.disabled = true;
        });
      }
      setError(errorText(error));
    });
  }

  function clear() {
    state.seq += 1;
    state.taskId = null;
    state.task = null;
    state.deadline = {};
    closeForm();
    setError("");
    var section = byId("task-deadline-section");
    if (section) section.style.display = "none";
  }

  window.GBTasksDeadlineResponse = {
    load: load,
    clear: clear,
    submit: submitForm,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})(typeof window !== "undefined" ? window : globalThis, document);
