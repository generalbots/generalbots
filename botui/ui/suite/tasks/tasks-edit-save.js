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
  const body = result && result.body;
  const detail = body && (body.error || body.message);
  if (detail && typeof detail === "string") return detail;
  if (result && result.status) return fallback + " (" + result.status + ")";
  return fallback;
}

function readTaskResponse(response) {
  return response.text().then((text) => {
    let body = null;
    if (text) {
      try {
        body = JSON.parse(text);
      } catch (error) {
        if (response.ok) throw new Error("Invalid task response");
      }
    }
    return { ok: !!response.ok, status: response.status || 0, body: body };
  });
}

function fetchTaskForEdit(taskId) {
  return fetch(`/api/tasks/${taskId}`, {
    credentials: "same-origin",
    headers: authHeaders({ Accept: "application/json" }),
  }).then(readTaskResponse).then((result) => {
    if (!result.ok) throw new Error(taskEditErrorText(result, "Could not confirm the latest task"));
    const task = result.body && (result.body.task || result.body);
    if (!task || typeof task !== "object" || !task.id) {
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

function latestOwnerAndDue(latest) {
  const owner = latest && latest.assignee_id ? String(latest.assignee_id) : decisionsT(
    "tasks-assignee-unassigned",
    "Unassigned",
  );
  const due = latest && latest.due_date ? String(latest.due_date) : "—";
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
      throw new Error(taskEditErrorText(result, "Failed to save task"));
    }
    const task = result.body && result.body.task;
    if (!task || typeof task !== "object" || !task.id) {
      throw new Error("Invalid task response");
    }
    if (!isSameTaskEdit(taskId, instance)) return false;
    TasksState.editingTaskRevision = task.updated_at || TasksState.editingTaskRevision;
    showToast(window.gbT("tasks-save-saved", "Task saved"), "success");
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
  const dueKind = allDayField && allDayField.checked ? "date" : "instant";
  const assignee = document.getElementById("task-edit-assignee").value.trim();
  const parent = document.getElementById("task-edit-parent").value.trim();
  const estimate = window.GBTasksCapacityView
    ? window.GBTasksCapacityView.estimateValue("task-edit-assignee")
    : null;

  const payload = {
    title: title || undefined,
    description: description ? description : null,
    priority: priorityIdx === "" ? null : priorityValues[parseInt(priorityIdx, 10)] || null,
    assignee_id: assignee ? assignee : null,
    due_date: due ? serializeDueInput(due, dueKind) : null,
    parent_id: parent ? parent : null,
    estimated_hours: estimate !== null ? estimate : undefined,
  };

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

  const run = fetchTaskForEdit(taskId).then((latest) => {
    if (!isSameTaskEdit(taskId, instance)) return false;
    if (revision && latest.updated_at && String(latest.updated_at) !== String(revision)) {
      return resolveEditConflict(latest, taskId, instance, payload);
    }
    const expected = latest.updated_at || revision;
    if (!expected) throw new Error("Task revision unavailable");
    TasksState.editingTaskRevision = expected;
    return sendTaskEdit(taskId, instance, payload, expected);
  }).catch((error) => {
    if (!isSameTaskEdit(taskId, instance)) return false;
    if (error && error.conflict) {
      return fetchTaskForEdit(taskId).then((latest) => {
        if (!isSameTaskEdit(taskId, instance)) return false;
        showEditConflict(latest);
        showToast(window.gbT("tasks-save-failed", "Failed to save task"), "error");
        return false;
      }).catch(() => {
        if (isSameTaskEdit(taskId, instance)) {
          showEditConflict(null);
          showToast(window.gbT("tasks-save-failed", "Failed to save task"), "error");
        }
        return false;
      });
    }
    if (error && error.conflict) return false;
    showEditError((error && error.message) || "Failed to save task");
    showToast(
      window.gbT("tasks-save-failed-reason", "Failed to save task: {error}", {
        error: (error && error.message) || "Failed to save task",
      }),
      "error",
    );
    console.error("[TASK] saveTaskEdit error:", error);
    return false;
  }).then((value) => {
    finish();
    return value;
  });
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
