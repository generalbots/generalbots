// #3211 — person picker and create affordance for the Tasks app.
//
// The edit modal used to expose a free-text `<input id="task-edit-assignee"
// placeholder="UUID of the assignee">`: the operator had to know a UUID. This
// module turns both the edit and the create modal into a person picker backed
// by the suite's existing user directory (`GET /api/directory/users`, which
// returns `users.id` — the column `tasks.assignee_id` references) and adds the
// missing "New task" flow.

(function () {
  "use strict";

  var USERS_URL = "/api/directory/users";
  var MAX_OPTIONS = 200;
  var state = { users: null, loading: null, error: null };

  function T(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function byId(id) {
    return document.getElementById(id);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function headers() {
    return typeof authHeaders === "function" ? authHeaders({}) : {};
  }

  function personLabel(user) {
    var name = user.username || user.email || "";
    if (user.username && user.email) return user.username + " · " + user.email;
    return name;
  }

  function normalise(payload) {
    var rows = payload && Array.isArray(payload.users) ? payload.users : [];
    return rows
      .filter(function (row) {
        return row && typeof row.id === "string" && row.id;
      })
      .map(function (row) {
        return { id: row.id, label: personLabel(row), email: row.email || "" };
      })
      .sort(function (a, b) {
        return a.label.localeCompare(b.label);
      })
      .slice(0, MAX_OPTIONS);
  }

  // Loads the directory once; a failure is cached so a broken endpoint is not
  // hammered every time a modal opens.
  function loadUsers() {
    if (state.users) return Promise.resolve(state.users);
    if (state.loading) return state.loading;
    state.loading = fetch(USERS_URL, { headers: headers() })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (payload) {
        state.users = normalise(payload);
        return state.users;
      })
      .catch(function (error) {
        state.error = error;
        state.users = [];
        return state.users;
      })
      .then(function (users) {
        state.loading = null;
        return users;
      });
    return state.loading;
  }

  // Renders the picker. `currentId` is kept even when the directory is
  // unavailable, so opening and saving the modal never silently unassigns.
  function render(select, users, currentId) {
    if (!select) return;
    var parts = ['<option value="">' + esc(T("tasks-assignee-unassigned", "Unassigned")) + "</option>"];
    var known = false;
    users.forEach(function (user) {
      if (user.id === currentId) known = true;
      parts.push(
        '<option value="' + esc(user.id) + '">' + esc(user.label) + "</option>",
      );
    });
    if (currentId && !known) {
      parts.push(
        '<option value="' + esc(currentId) + '">' +
          esc(T("tasks-assignee-unknown", "Assigned user")) +
          "</option>",
      );
    }
    select.innerHTML = parts.join("");
    select.value = currentId || "";
    select.disabled = users.length === 0 && state.error !== null;
    mountCapacity(select, users);
  }

  // #4111 — the picker previews each person's remaining week before anything
  // is saved. Mounting only reads and renders: it never issues an assignment.
  function mountCapacity(select, users) {
    if (!window.GBTasksCapacityView || !select) return;
    var editing = typeof TasksState !== "undefined" ? TasksState.editingTaskId : null;
    window.GBTasksCapacityView.mount(select, {
      users: users || [],
      kind: select.id === "task-edit-assignee" ? "edit" : "create",
      taskId: select.id === "task-edit-assignee" ? editing : null,
    });
  }

  function hint(text) {
    var element = byId("task-create-assignee-hint");
    if (element) element.textContent = text || "";
  }

  function dueHint(text) {
    var element = byId("task-create-due-hint");
    if (element) element.textContent = text || "";
  }

  function directoryUnavailable() {
    return state.error !== null && (!state.users || state.users.length === 0);
  }

  // Called by editTask() (tasks-scoped-decisions.js) once the task is loaded.
  function setAssigneePicker(selectId, currentId) {
    var select = byId(selectId);
    if (!select) return;
    render(select, state.users || [], currentId || "");
    loadUsers().then(function (users) {
      render(byId(selectId), users, currentId || "");
    });
  }

  function openTaskCreate() {
    var modal = byId("task-create-modal");
    if (!modal) return;
    var title = byId("task-create-title");
    if (title) title.value = "";
    hint("");
    dueHint("");
    if (window.GBTasksDeadline && typeof window.GBTasksDeadline.resetForm === "function") {
      window.GBTasksDeadline.resetForm("task-create-due", "task-create-all-day");
    } else {
      var due = byId("task-create-due");
      var allDay = byId("task-create-all-day");
      if (due) {
        due.type = "datetime-local";
        due.value = "";
      }
      if (allDay) allDay.checked = false;
    }
    var select = byId("task-create-assignee");
    render(select, state.users || [], "");
    if (window.GBTasksCapacityView) {
      window.GBTasksCapacityView.invalidate();
      window.GBTasksCapacityView.setEstimate("task-create-assignee", null);
      window.GBTasksCapacityView.refresh("task-create-assignee");
    }
    modal.style.display = "flex";
    if (title) title.focus();
    loadUsers().then(function (users) {
      render(byId("task-create-assignee"), users, "");
      if (directoryUnavailable()) {
        hint(T("tasks-assignee-directory-unavailable", "The person list is unavailable; the task will be created unassigned."));
      }
    });
  }

  function closeTaskCreate() {
    var modal = byId("task-create-modal");
    if (modal) modal.style.display = "none";
    var follow = window.__gbTaskMailFollowup;
    if (follow) {
      window.__gbTaskMailFollowup = null;
      var banner = modal ? modal.querySelector(".gb-mail-followup-review") : null;
      if (banner) banner.remove();
    }
  }

  function submitTaskCreate() {
    var titleInput = byId("task-create-title");
    var select = byId("task-create-assignee");
    var dueInput = byId("task-create-due");
    var allDayInput = byId("task-create-all-day");
    var button = byId("task-create-submit");
    var title = titleInput ? titleInput.value.trim() : "";
    hint("");
    dueHint("");
    if (dueInput) dueInput.removeAttribute("aria-invalid");
    if (select) select.removeAttribute("aria-invalid");
    if (!title) {
      hint(T("tasks-new-task-title-required", "Give the task a title."));
      if (titleInput) titleInput.focus();
      return;
    }
    var assignee = select ? select.value : "";
    var payload = { title: title };
    if (window.__gbTaskMailFollowup && window.GBMailFollowup) {
      payload.description = window.GBMailFollowup.contextDescription(window.__gbTaskMailFollowup);
    }
    if (assignee) payload.assignee_id = assignee;
    var due = dueInput ? dueInput.value : "";
    if (due) {
      var allDay = !!(allDayInput && allDayInput.checked);
      var deadlineFields = window.GBTasksDeadline && typeof window.GBTasksDeadline.payload === "function"
        ? window.GBTasksDeadline.payload(due, allDay)
        : { due_date: serializeDueInput(due, allDay ? "date" : "instant") };
      if (!deadlineFields) {
        if (dueInput) {
          dueInput.setAttribute("aria-invalid", "true");
          dueInput.focus();
        }
        dueHint(T("tasks-due-date-invalid", "Enter a valid due date."));
        return;
      }
      Object.assign(payload, deadlineFields);
    }
    if (window.GBTasksCapacityView) {
      var estimate = window.GBTasksCapacityView.estimateValue("task-create-assignee");
      if (estimate !== null) payload.estimated_hours = estimate;
    }

    if (button) button.disabled = true;
    fetch("/api/tasks", {
      method: "POST",
      headers: jsonHeaders(),
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        return response.json().then(function (body) {
          return { ok: response.ok, body: body };
        });
      })
      .then(function (result) {
        if (!result.ok || (result.body && result.body.error)) {
          var helper = window.GBTasksDeadline;
          var field = helper && typeof helper.fieldOf === "function" ? helper.fieldOf(result) : "";
          if (field === "due_date") {
            if (dueInput) {
              dueInput.setAttribute("aria-invalid", "true");
              dueInput.focus();
            }
            dueHint(helper.errorMessage(result, ""));
            return;
          }
          if (field === "assignee_id") {
            if (select) {
              select.setAttribute("aria-invalid", "true");
              select.focus();
            }
            hint(helper.errorMessage(result, ""));
            return;
          }
          var fallback = T("tasks-new-task-failed", "Could not create the task");
          var message = helper && typeof helper.errorMessage === "function"
            ? helper.errorMessage(result, fallback)
            : (fallback + ((result.body && result.body.error) ? ": " + result.body.error : ""));
          hint(message);
          return;
        }
        closeTaskCreate();
        toast(T("tasks-new-task-created", "Task created"), "success");
        if (window.GBTasksCapacityView) window.GBTasksCapacityView.invalidate();
        if (typeof htmx !== "undefined" && htmx.trigger) {
          htmx.trigger(document.body, "taskCreated");
        }
        if (result.body && result.body.task && typeof selectTask === "function") {
          selectTask(result.body.task.id);
        }
      })
      .catch(function () {
        hint(T("tasks-new-task-failed", "Could not create the task"));
      })
      .then(function () {
        if (button) button.disabled = false;
      });
  }

  function jsonHeaders() {
    return typeof authHeaders === "function"
      ? authHeaders({ "Content-Type": "application/json" })
      : { "Content-Type": "application/json" };
  }

  function toast(message, kind) {
    if (typeof showToast === "function") showToast(message, kind);
  }

  window.setAssigneePicker = setAssigneePicker;
  window.openTaskCreate = openTaskCreate;
  window.closeTaskCreate = closeTaskCreate;
  window.submitTaskCreate = submitTaskCreate;

  function applyMailFollowupPayload(payload) {
    if (!payload || !payload.fromMail) return;
    var token = String(payload.actionId || payload.fromMail) + ":" + String(payload.title || "");
    if (window.__gbTaskFollowupApplied === token) return;
    window.__gbTaskFollowupApplied = token;
    window.__gbTaskMailFollowup = payload;
    window.setTimeout(function () {
      openTaskCreate();
      var title = byId("task-create-title");
      if (title) title.value = payload.title || "Follow-up from email";
      var start = String(payload.start || "").slice(0, 16);
      var due = byId("task-create-due");
      var allDay = byId("task-create-all-day");
      if (due && /^\d{4}-\d{2}-\d{2}/.test(start)) due.value = start;
      if (allDay && /^\d{4}-\d{2}-\d{2}$/.test(start)) allDay.checked = true;
      var form = byId("task-create-form");
      if (form && window.GBMailFollowup && typeof window.GBMailFollowup.attachReview === "function") {
        window.GBMailFollowup.attachReview(form, payload, "task");
      }
    }, 80);
  }

  function applyMailFollowup() {
    try {
      var params = new URLSearchParams(window.location.search);
      if (!params.has("from_mail")) return;
      applyMailFollowupPayload({
        app: "tasks", action: "task", actionId: "",
        fromMail: params.get("from_mail") || "",
        title: params.get("title") || "Follow-up from email",
        start: params.get("start") || "", attachments: []
      });
    } catch (_) {}
  }

  function init() {
    // Pre-fetch so the first modal open is instant; a failure only disables
    // the picker (the hint explains it) and never blocks the forms.
    loadUsers();
    applyMailFollowup();
    if (window.GBMailFollowup && typeof window.GBMailFollowup.onReady === "function") {
      window.GBMailFollowup.onReady("tasks", applyMailFollowupPayload);
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();
