// #4111 — save the task editor against the revision it was opened with.
//
// Kept out of tasks-scoped-decisions.js (which owns the decision flow) so both
// files stay within the size limit. The capacity view supplies the preview.
function saveTaskEdit() {
  const taskId = TasksState.editingTaskId || document.getElementById("task-edit-id").value;
  if (!taskId) return;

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

  const send = () => {
    const conflict = document.getElementById("task-edit-conflict");
    if (conflict) conflict.remove();
    fetch(`/api/tasks/${taskId}`, {
      method: "PATCH",
      headers: authHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify(payload),
    })
      .then((response) => response.json())
      .then((result) => {
        if (result.error) {
          showToast(window.gbT("tasks-save-failed-reason", "Failed to save task: {error}", { error: result.error }), "error");
          return;
        }
        showToast(window.gbT("tasks-save-saved", "Task saved"), "success");
        if (window.GBTasksCapacityView) window.GBTasksCapacityView.invalidate();
        closeTaskEditor();
        htmx.trigger(document.body, "taskCreated");
        if (TasksState.selectedTaskId === taskId) {
          loadTaskDetails(taskId);
        }
      })
      .catch((error) => {
        showToast(window.gbT("tasks-save-failed", "Failed to save task"), "error");
        console.error("[TASK] saveTaskEdit error:", error);
      });
  };

  // #4111 — confirm against the revision the editor was opened with. A task
  // changed elsewhere keeps the draft in the modal until the lead confirms.
  const revision = TasksState.editingTaskRevision || "";
  if (!revision) {
    send();
    return;
  }
  fetch(`/api/tasks/${taskId}`, {
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => response.json())
    .then((data) => {
      const latest = (data && (data.task || data)) || {};
      if (latest.updated_at && String(latest.updated_at) !== String(revision)) {
        confirmEditConflict().then((overwrite) => {
          if (overwrite) {
            TasksState.editingTaskRevision = latest.updated_at;
            send();
          } else {
            showEditConflict();
          }
        });
        return;
      }
      send();
    })
    .catch(() => {
      // A failed revision check must not lose the draft.
      send();
    });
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

function showEditConflict() {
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
  region.textContent = decisionsT(
    "tasks-capacity-conflict-kept",
    "This task changed since you opened it. Your edits are kept; confirm again to overwrite.",
  );
}

