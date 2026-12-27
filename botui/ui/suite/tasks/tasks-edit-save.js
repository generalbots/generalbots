// #4111/#4313 — save the task editor against the revision it was opened with.
//
// Kept out of tasks-scoped-decisions.js (which owns the decision flow) so both
// files stay within the size limit. The capacity view supplies the preview.
// Every submission is bound to the task id + editor instance + opened revision;
// a stale preflight failure never authorizes an unconditional overwrite.

function taskEditInstance() {
  return TasksState.editingTaskInstance || 0;
}

function isSameTaskEdit(taskId, instance) {
  return String(TasksState.editingTaskId || "") === String(taskId) &&
    taskEditInstance() === instance;
}

function setTaskEditBusy(busy) {
  TasksState.savingTaskEdit = !!busy;
  const button = document.getElementById("task-edit-save-btn");
  if (button) {
    button.disabled = !!busy;
    button.setAttribute("aria-busy", busy ? "true" : "false");
  }
}

function taskEditErrorText(result, fallback) {
  if (window.GBTasksDeadline && typeof window.GBTasksDeadline.errorMessage === "function") {
    return window.GBTasksDeadline.errorMessage(result, fallback);
  }
  const body = result && result.body;
  let detail = body && (body.error || body.message || body.detail);
  if (detail && typeof detail === "object") detail = detail.message || detail.error || "";
  if (detail && typeof detail === "string") return detail;
  if (result && result.status) return fallback + " (" + result.status + ")";
  return fallback;
}

function taskResponseOk(response, status) {
  if (response && typeof response.ok === "boolean") return response.ok;
  return status >= 200 && status < 300;
}

function parseTaskResponseText(text, ok) {
  let body = null;
  if (text) {
    try {
      body = JSON.parse(text);
    } catch (error) {
      if (ok) throw new Error("Invalid task response");
    }
  }
  return body;
}

function readTaskResponse(response) {
  const status = (response && response.status) || 0;
  if (response && typeof response.text === "function") {
    return Promise.resolve().then(() => response.text()).then(
      (text) => {
        const ok = taskResponseOk(response, status);
        return { ok: ok, status: status, body: parseTaskResponseText(text, ok) };
      },
      (error) => {
        const ok = taskResponseOk(response, status);
        if (ok) throw error instanceof Error ? error : new Error("Invalid task response");
        return { ok: false, status: status, body: null };
      },
    );
  }
  if (response && typeof response.json === "function") {
    return Promise.resolve().then(() => response.json()).then(
      (body) => ({ ok: taskResponseOk(response, status), status: status, body: body || null }),
      (error) => {
        const ok = taskResponseOk(response, status);
        if (ok) throw error instanceof Error ? error : new Error("Invalid task response");
        return { ok: false, status: status, body: null };
      },
    );
  }
  return Promise.reject(new Error("Invalid task response"));
}

function fetchTaskForEdit(taskId) {
  return fetch(`/api/tasks/${taskId}`, {
    credentials: "same-origin",
    headers: authHeaders({ Accept: "application/json" }),
  }).then(readTaskResponse).then((result) => {
    if (!result.ok) throw new Error(taskEditErrorText(result, "Could not confirm the latest task"));
    const task = result.body && (result.body.task || result.body);
    if (!task || typeof task !== "object" || !task.id || String(task.id) !== String(taskId)) {
      throw new Error("Invalid task response");
    }
    return task;
  });
}

function editFeedback(message, isConflict) {
  const form = document.getElementById("task-edit-form");
  if (!form) return;
  let region = document.getElementById("task-edit-conflict");
  if (!region) {
    region = document.createElement("div");
    region.id = "task-edit-conflict";
    region.className = "status-text task-capacity-error";
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    form.appendChild(region);
  }
  region.classList.toggle("task-capacity-conflict", !!isConflict);
  region.textContent = message;
}

function clearEditFeedback() {
  const conflict = document.getElementById("task-edit-conflict");
  if (conflict) conflict.remove();
}

function taskEditOwnerLabel(id) {
  const select = document.getElementById("task-edit-assignee");
  const options = select && select.options;
  if (!options || !options.length) return "";
  for (let i = 0; i < options.length; i += 1) {
    const option = options[i];
    if (option && String(option.value) === id && option.textContent && option.textContent.trim()) {
      return option.textContent.trim();
    }
  }
  return "";
}

function latestOwnerAndDue(latest) {
  let owner = decisionsT("tasks-assignee-unassigned", "Unassigned");
  if (latest && latest.assignee_id) {
    const id = String(latest.assignee_id);
    owner = (latest.assignee_name && String(latest.assignee_name)) || taskEditOwnerLabel(id) || id;
  }
  const due = window.GBTasksDeadline && typeof window.GBTasksDeadline.describeTaskDeadline === "function"
    ? window.GBTasksDeadline.describeTaskDeadline(latest)
    : (latest && latest.due_date ? String(latest.due_date) : "—");
  return { owner: owner, due: due };
}

function showEditConflict(latest) {
  const info = latestOwnerAndDue(latest);
  editFeedback(
    decisionsT(
      "tasks-capacity-conflict-kept",
      "This task changed since you opened it. Your edits are kept; confirm again to overwrite.",
    ) + " " + decisionsT(
      "tasks-edit-conflict-latest",
      "Latest owner: {owner}; due: {due}",
      { owner: info.owner, due: info.due },
    ),
    true,
  );
}

function setEditFieldInvalid(field, invalid) {
  const id = field === "due_date" ? "task-edit-due" : (field === "assignee_id" ? "task-edit-assignee" : "");
  const element = id ? document.getElementById(id) : null;
  if (!element) return;
  if (invalid) element.setAttribute("aria-invalid", "true");
  else element.removeAttribute("aria-invalid");
}

function clearEditFieldErrors() {
  setEditFieldInvalid("due_date", false);
  setEditFieldInvalid("assignee_id", false);
}

function showEditError(message) {
  editFeedback(
    decisionsT("tasks-edit-conflict-save", "Could not save task: {error}", { error: message }),
    false,
  );
}

function confirmEditConflictWithLatest(latest) {
  const info = latestOwnerAndDue(latest);
  const message = decisionsT(
    "tasks-capacity-conflict",
    "This task changed since you opened it. Your edits are still here; confirm to overwrite.",
  ) + " " + decisionsT(
    "tasks-edit-conflict-latest",
    "Latest owner: {owner}; due: {due}",
    { owner: info.owner, due: info.due },
  );
  const title = decisionsT("tasks-capacity-conflict-title", "Task changed");
  if (typeof gbConfirm === "function") return Promise.resolve(gbConfirm(message, title));
  return Promise.resolve(false);
}

function sendTaskEdit(taskId, instance, payload, expectedRevision) {
  const body = Object.assign({}, payload, { expected_updated_at: expectedRevision });
  return fetch(`/api/tasks/${taskId}`, {
    method: "PATCH",
    credentials: "same-origin",
    headers: authHeaders({ "Content-Type": "application/json", Accept: "application/json" }),
    body: JSON.stringify(body),
  }).then(readTaskResponse).then((result) => {
    if (!result.ok) {
      const bodyValue = result.body || {};
      if (result.status === 409 || bodyValue.error === "conflict" || bodyValue.message === "conflict") {
        const conflict = new Error("conflict");
        conflict.conflict = true;
        throw conflict;
      }
      const failure = new Error(taskEditErrorText(result, "Failed to save task"));
      failure.field = bodyValue.field || "";
      throw failure;
    }
    const task = result.body && result.body.task;
    if (!task || typeof task !== "object" || !task.id || String(task.id) !== String(taskId)) {
      throw new Error("Invalid task response");
    }
    if (!isSameTaskEdit(taskId, instance)) return false;
    TasksState.editingTaskRevision = task.updated_at || TasksState.editingTaskRevision;
    clearEditFieldErrors();
    showToast(decisionsT("tasks-save-saved", "Task saved"), "success");
    if (window.GBTasksCapacityView) window.GBTasksCapacityView.invalidate();
    closeTaskEditor();
    if (typeof htmx !== "undefined" && htmx.trigger) htmx.trigger(document.body, "taskCreated");
    if (TasksState.selectedTaskId === taskId && typeof loadTaskDetails === "function") {
      loadTaskDetails(taskId);
    }
    return true;
  });
}

function resolveEditConflict(latest, taskId, instance, payload) {
  showEditConflict(latest);
  return confirmEditConflictWithLatest(latest).then((overwrite) => {
    if (!overwrite || !isSameTaskEdit(taskId, instance)) return false;
    // Validate the newer revision again before applying the draft over it.
    return fetchTaskForEdit(taskId).then((revalidated) => {
      if (!isSameTaskEdit(taskId, instance)) return false;
      if (String(revalidated.updated_at || "") !== String(latest.updated_at || "")) {
        showEditConflict(revalidated);
        return false;
      }
      const expected = revalidated.updated_at || "";
      if (!expected) throw new Error("Task revision unavailable");
      TasksState.editingTaskRevision = expected;
      return sendTaskEdit(taskId, instance, payload, expected);
    });
  });
}

function saveTaskEdit() {
  if (TasksState.savingTaskEdit) return Promise.resolve(false);
  const taskId = TasksState.editingTaskId || document.getElementById("task-edit-id").value;
  if (!taskId) return Promise.resolve(false);

  const instance = taskEditInstance();
  const revision = TasksState.editingTaskRevision || "";
  const title = document.getElementById("task-edit-title").value.trim();
  const description = document.getElementById("task-edit-description").value.trim();
  const priorityIdx = document.getElementById("task-edit-priority").value;
  // #3211 — `tasks.priority` is a text column ("low".."urgent"); the old code
  // posted the index as a number, which the API rejects, so no edit ever saved.
  const priorityValues = ["low", "medium", "high", "urgent"];
  const dueField = document.getElementById("task-edit-due");
  const allDayField = document.getElementById("task-edit-all-day");
  const due = dueField ? dueField.value : "";
  let deadlineFields = { due_date: null };
  if (due) {
    deadlineFields = window.GBTasksDeadline && typeof window.GBTasksDeadline.payload === "function"
      ? window.GBTasksDeadline.payload(due, !!(allDayField && allDayField.checked))
      : { due_date: serializeDueInput(due, allDayField && allDayField.checked ? "date" : "instant") };
    if (!deadlineFields) {
      setEditFieldInvalid("due_date", true);
      showEditError(decisionsT("tasks-due-date-invalid", "Enter a valid due date."));
      showToast(decisionsT("tasks-due-date-invalid", "Enter a valid due date."), "error");
      if (dueField) dueField.focus();
      return Promise.resolve(false);
    }
  }
  const assignee = document.getElementById("task-edit-assignee").value.trim();
  const parent = document.getElementById("task-edit-parent").value.trim();
  const estimate = window.GBTasksCapacityView
    ? window.GBTasksCapacityView.estimateValue("task-edit-assignee")
    : null;
  const actualHoursField = document.getElementById("task-edit-actual-hours");
  const actualHoursText = actualHoursField ? actualHoursField.value.trim() : "";
  const actualHours = actualHoursText === "" ? null : Number(actualHoursText);
  if (actualHours !== null && (!Number.isFinite(actualHours) || actualHours < 0 || actualHours > 100000)) {
    if (actualHoursField) {
      actualHoursField.setAttribute("aria-invalid", "true");
      actualHoursField.focus();
    }
    showEditError(decisionsT("tasks-actual-hours-invalid", "Enter a valid time from 0 to 100000 hours."));
    return Promise.resolve(false);
  }
  if (actualHoursField) actualHoursField.removeAttribute("aria-invalid");

  const payload = Object.assign({
    title: title || undefined,
    description: description ? description : null,
    priority: priorityIdx === "" ? null : priorityValues[parseInt(priorityIdx, 10)] || null,
    assignee_id: assignee ? assignee : null,
    parent_id: parent ? parent : null,
    estimated_hours: estimate !== null ? estimate : undefined,
    actual_hours: actualHours,
  }, deadlineFields);

  const token = { taskId: taskId, instance: instance };
  TasksState.editingSaveToken = token;
  setTaskEditBusy(true);
  clearEditFeedback();

  const finish = () => {
    if (TasksState.editingSaveToken === token) {
      TasksState.editingSaveToken = null;
      setTaskEditBusy(false);
    }
  };

  const run = (() => {
    let latestBeforeSend = null;
    return fetchTaskForEdit(taskId).then((latest) => {
      if (!isSameTaskEdit(taskId, instance)) return false;
      latestBeforeSend = latest;
      if (!latest.updated_at) throw new Error("Task revision unavailable");
      if (revision && String(latest.updated_at) !== String(revision)) {
        return resolveEditConflict(latest, taskId, instance, payload);
      }
      const expected = String(latest.updated_at);
      TasksState.editingTaskRevision = expected;
      return sendTaskEdit(taskId, instance, payload, expected);
    }).catch((error) => {
      if (!isSameTaskEdit(taskId, instance)) return false;
      if (error && error.conflict) {
        return fetchTaskForEdit(taskId).then((latest) => {
          if (!isSameTaskEdit(taskId, instance)) return false;
          showEditConflict(latest);
          showToast(decisionsT("tasks-save-failed", "Failed to save task"), "error");
          return false;
        }, () => {
          if (isSameTaskEdit(taskId, instance)) {
            showEditConflict(latestBeforeSend);
            showToast(decisionsT("tasks-save-failed", "Failed to save task"), "error");
          }
          return false;
        });
      }
      if (error && error.field) setEditFieldInvalid(error.field, true);
      showEditError((error && error.message) || "Failed to save task");
      showToast(
        decisionsT("tasks-save-failed-reason", "Failed to save task: {error}", {
          error: (error && error.message) || "Failed to save task",
        }),
        "error",
      );
      console.error("[TASK] saveTaskEdit error:", error);
      return false;
    }).then((value) => {
      finish();
      return value;
    }, (error) => {
      finish();
      throw error;
    });
  })();
  return run;
}

function confirmEditConflict() {
  const message = decisionsT(
    "tasks-capacity-conflict",
    "This task changed since you opened it. Your edits are still here; confirm to overwrite.",
  );
  const title = decisionsT("tasks-capacity-conflict-title", "Task changed");
  if (typeof gbConfirm === "function") return Promise.resolve(gbConfirm(message, title));
  return Promise.resolve(false);
}
