function authHeaders(extra) {
  var base = Object.assign({}, extra || {});
  if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
    try { base = window.GBShared.auth.headers(base); } catch (_error) { /* keep base */ }
  }
  if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
    try { base = window.GBSecurity.buildAuthHeaders(base); } catch (_error) { /* keep base */ }
  } else {
    var token = window.GBSession && typeof window.GBSession.token === "string"
      ? window.GBSession.token : "";
    if (token && !base.Authorization) base.Authorization = "Bearer " + token;
  }
  var hasCsrf = Object.keys(base).some(function (key) { return key.toLowerCase() === "x-csrf-token"; });
  if (!hasCsrf) {
    var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) base["X-CSRF-Token"] = decodeURIComponent(match[1]);
  }
  return base;
}
function decisionsT(key, fallback, params) {
  return window.gbT ? window.gbT(key, fallback, params) : fallback;
}
function selectDecision(element, value) {
  document.getElementById("window-tasks").querySelectorAll(".decision-option").forEach((opt) => {
    opt.classList.remove("selected");
  }, 100);
  element.classList.add("selected");
  TasksState.selectedDecision = value;
  addAgentLog("info", `[DECISION] Selected: ${value}`);
}
function setDecisionError(message) {
  const section = document.getElementById("window-tasks").querySelector(".decision-required-section");
  if (!section) return;
  let region = section.querySelector(".decision-error");
  if (!region) {
    region = document.createElement("div");
    region.className = "decision-error";
    region.setAttribute("role", "status");
    region.setAttribute("aria-live", "polite");
    section.appendChild(region);
  }
  region.textContent = message;
}
function clearDecisionError() {
  const section = document.getElementById("window-tasks").querySelector(".decision-required-section");
  const region = section ? section.querySelector(".decision-error") : null;
  if (region) region.remove();
}
function updateScopedTask(taskId, patch, removed) {
  if (!taskId) return;
  const id = String(taskId);
  if (typeof TasksState !== "undefined" && TasksState) {
    if (!Array.isArray(TasksState.tasks)) TasksState.tasks = [];
    TasksState.tasks = removed
      ? TasksState.tasks.filter((item) => String(item && item.id) !== id)
      : TasksState.tasks.map((item) => String(item && item.id) === id ? Object.assign({}, item, patch || {}) : item);
    if (removed && String(TasksState.selectedTaskId || "") === id) {
      TasksState.selectedTaskId = null;
      TasksState.selectedDecision = null;
    }
  }
  const root = document.getElementById("window-tasks") || document;
  const card = root && root.querySelector ? root.querySelector('.task-card[data-task-id="' + id + '"]') : null;
  if (card && removed && card.parentNode) card.parentNode.removeChild(card);
  if (card && !removed && patch && patch.status) {
    const cls = isDoneStatus(patch.status) ? "complete" : patch.status;
    const badge = card.querySelector(".task-card-status");
    if (badge) { badge.textContent = patch.status; badge.className = "task-card-status " + cls; }
    card.classList.remove("todo", "in-progress", "paused", "blocked", "complete", "completed", "running", "active");
    card.classList.add(cls);
  }
  const list = document.getElementById("task-list");
  const url = list && list.getAttribute ? (list.getAttribute("data-gb-list-url") || list.getAttribute("hx-get")) : "";
  if (typeof window.loadTaskList === "function") {
    try { window.loadTaskList(url || "/api/ui/tasks?filter=all", { resetOffset: false }); } catch (_error) { /* keep local state */ }
  }
  if (window.htmx && typeof window.htmx.trigger === "function") {
    try { window.htmx.trigger(document.body, "taskCreated"); } catch (_error) { /* best effort */ }
  } else if (document.body && typeof document.body.dispatchEvent === "function" && typeof window.CustomEvent === "function") {
    try { document.body.dispatchEvent(new window.CustomEvent("taskCreated", { bubbles: true })); } catch (_error) { /* best effort */ }
  }
}
function submitDecision() {
  const selectedOption = document.getElementById("window-tasks").querySelector(".decision-option.selected");
  if (!selectedOption) {
    showToast(decisionsT("tasks-decision-option-required", "Please select an option"), "warning");
    return;
  }
  const value = TasksState.selectedDecision;
  const taskId = TasksState.selectedTaskId;
  addAgentLog("accent", `[AGENT] Applying decision: ${value}`);
  addAgentLog("info", `[TASK] Resuming task #${taskId}...`);
  clearDecisionError();
  fetch(`/api/tasks/${taskId}/decide`, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: JSON.stringify({ decision: value }),
  })
    .then((response) => {
      if (!response.ok) {
        throw new Error(
          decisionsT("tasks-decision-http-error", "Request failed ({status})", { status: response.status }),
        );
      }
      return response.json();
    })
    .then((result) => {
      if (!result || !result.success) {
        const detail = (result && result.error) || decisionsT("tasks-decision-unknown-error", "Unknown error");
        throw new Error(detail);
      }
      TasksState.selectedDecision = null;
      showToast(decisionsT("tasks-decision-applied", "Decision applied successfully"), "success");
      addAgentLog("success", `[OK] Decision applied, task resuming`);
      clearDecisionError();
      const nextTask = (result && result.task) || { status: "running" };
      const decisionSection = document.getElementById("window-tasks").querySelector(
        ".decision-required-section",
      );
      if (decisionSection) decisionSection.style.display = "none";
      updateScopedTask(taskId, nextTask, false);
    })
    .catch((error) => {
      const detail = (error && error.message) || decisionsT("tasks-decision-unknown-error", "Unknown error");
      // Failure keeps the decision section visible and usable so the user can retry.
      setDecisionError(
        decisionsT("tasks-decision-failed-retry", "Decision could not be applied: {error}. Please try again.", { error: detail }),
      );
      showToast(decisionsT("tasks-decision-failed", "Failed to apply decision"), "error");
      addAgentLog("error", `[ERROR] Failed to apply decision: ${detail}`);
    });
}
function showDecisionRequired(decision) {
  addAgentLog("warning", `[ALERT] Decision required: ${decision.title}`);
  showToast(`Decision required: ${decision.title}`, "warning");
}
function toggleProgressLog() {
  const stepList = document.getElementById("window-tasks").querySelector(".step-list");
  const toggle = document.getElementById("window-tasks").querySelector(".progress-log-toggle");
  if (stepList.style.display === "none") {
    stepList.style.display = "flex";
    toggle.textContent = "Collapse";
  } else {
    stepList.style.display = "none";
    toggle.textContent = "Expand";
  }
}
function updateStepProgress(taskId, step) {
  if (taskId !== TasksState.selectedTaskId) return;
  const stepItems = document.getElementById("window-tasks").querySelectorAll(".step-item");
  stepItems.forEach((item, index) => {
    if (index < step.index) {
      item.classList.remove("active", "pending");
      item.classList.add("completed");
      item.querySelector(".step-icon").textContent = "✓";
    } else if (index === step.index) {
      item.classList.remove("completed", "pending");
      item.classList.add("active");
      item.querySelector(".step-icon").textContent = "●";
      item.querySelector(".step-name").textContent = step.name;
      item.querySelector(".step-detail").textContent = step.detail;
      item.querySelector(".step-time").textContent = "Now";
    } else {
      item.classList.remove("completed", "active");
      item.classList.add("pending");
      item.querySelector(".step-icon").textContent = "○";
    }
  }, 100);
}
function addAgentLog(level, message) {
  if (TasksState.agentLogPaused) return;
  const log = document.getElementById("agent-log");
  if (!log) return;
  const now = new Date();
  const timestamp = now.toTimeString().split(" ")[0].substring(0, 8);
  const line = document.createElement("div");
  line.className = `activity-line ${level}`;
  line.innerHTML = `
        <span class="activity-timestamp">${timestamp}</span>
        <span class="activity-message">${message}</span>
    `;
  log.insertBefore(line, log.firstChild);
  while (log.children.length > 100) {
    log.removeChild(log.lastChild);
  }
}
function scrollAgentLogToBottom() {
  const log = document.getElementById("agent-log");
  if (log) {
    log.scrollTop = 0;  
  }
}
function clearAgentLog() {
  const log = document.getElementById("agent-log");
  if (log) {
    log.innerHTML = "";
    addAgentLog("info", "[SYSTEM] Log cleared");
  }
}
function toggleAgentLogPause() {
  TasksState.agentLogPaused = !TasksState.agentLogPaused;
  const pauseBtn = document.getElementById("window-tasks").querySelector(".agent-activity-btn:last-child");
  if (pauseBtn) {
    pauseBtn.textContent = TasksState.agentLogPaused ? "Resume" : "Pause";
  }
  addAgentLog(
    "info",
    TasksState.agentLogPaused ? "[SYSTEM] Log paused" : "[SYSTEM] Log resumed",
  );
}
function editTask(taskId) {
  if (!taskId) return;
  // #4313 — each open is a distinct editor instance; a late GET from a
  // previously opened task must never overwrite the newer draft.
  const openInstance = (TasksState.editingTaskInstance || 0) + 1;
  TasksState.editingTaskInstance = openInstance;
  TasksState.editingTaskId = taskId;
  TasksState.editingTaskRevision = "";
  TasksState.savingTaskEdit = false;
  TasksState.editingSaveToken = null;
  if (typeof setTaskEditBusy === "function") setTaskEditBusy(false);
  if (typeof clearEditFeedback === "function") clearEditFeedback();
  fetch(`/api/tasks/${taskId}`, {
    credentials: "same-origin",
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => {
      if (!response.ok) throw new Error("Failed to load task (" + response.status + ")");
      return response.json();
    })
    .then((data) => {
      if (TasksState.editingTaskInstance !== openInstance ||
        String(TasksState.editingTaskId || "") !== String(taskId)) return;
      const task = data.task || data;
      if (!task) {
        showToast("Task not found", "error");
        return;
      }
      TasksState.editingTaskId = task.id || taskId;
      document.getElementById("task-edit-id").value = task.id || taskId;
      document.getElementById("task-edit-title").value = task.title || "";
      document.getElementById("task-edit-description").value =
        task.description || "";
      const actualHoursField = document.getElementById("task-edit-actual-hours");
      if (actualHoursField) {
        actualHoursField.value = task.actual_hours == null ? "" : String(task.actual_hours);
      }
      document.getElementById("task-edit-priority").value = priorityToIndex(
        task.priority,
      );
      if (window.GBTasksDeadline) {
        window.GBTasksDeadline.applyToForm(task, "task-edit-due", "task-edit-all-day");
      } else {
        const dueField = document.getElementById("task-edit-due");
        const allDayField = document.getElementById("task-edit-all-day");
        const dueKind =
          typeof window.GBDateTime !== "undefined" && window.GBDateTime.kindOf
            ? window.GBDateTime.kindOf(task.due_date)
            : task.due_date
              ? "instant"
              : "";
        if (allDayField) allDayField.checked = dueKind === "date";
        if (dueField) {
          dueField.type = dueKind === "date" ? "date" : "datetime-local";
          dueField.value =
            dueKind === "date"
              ? toDateInput(task.due_date)
              : task.due_date
                ? toDatetimeLocal(task.due_date)
                : "";
        }
      }
      // #3211 — person picker, not a raw UUID field.
      setAssigneePicker("task-edit-assignee", task.assignee_id || "");
      // #4111 — the revision guards the save: a task changed elsewhere must not
      // be overwritten without confirmation. The estimate feeds the preview.
      TasksState.editingTaskRevision = task.updated_at || "";
      if (window.GBTasksCapacityView) {
        window.GBTasksCapacityView.setEstimate("task-edit-assignee", task.estimated_hours == null ? null : task.estimated_hours);
        window.GBTasksCapacityView.refresh("task-edit-assignee");
      }
      document.getElementById("task-edit-parent").value = task.parent_id || "";
      const done = isDoneStatus(task.status);
      document.getElementById("task-edit-complete-btn").style.display = done
        ? "none"
        : "";
      document.getElementById("task-edit-reopen-btn").style.display = done
        ? ""
        : "none";
      document.getElementById("task-edit-modal").style.display = "flex";
    })
    .catch((error) => {
      if (TasksState.editingTaskInstance !== openInstance ||
        String(TasksState.editingTaskId || "") !== String(taskId)) return;
      showToast("Failed to load task", "error");
      console.error("[TASK] editTask error:", error);
    });
}
function closeTaskEditor() {
  const modal = document.getElementById("task-edit-modal");
  if (modal) modal.style.display = "none";
  const conflict = document.getElementById("task-edit-conflict");
  if (conflict) conflict.remove();
  // Invalidate any in-flight preflight/save from this editor instance so a
  // late response cannot close or mutate the next draft (#4313).
  TasksState.editingTaskInstance = (TasksState.editingTaskInstance || 0) + 1;
  TasksState.editingTaskId = null;
  TasksState.editingTaskRevision = "";
  TasksState.savingTaskEdit = false;
  TasksState.editingSaveToken = null;
  const saveButton = document.getElementById("task-edit-save-btn");
  if (saveButton) {
    saveButton.disabled = false;
    saveButton.setAttribute("aria-busy", "false");
  }
}
function completeTaskFromEditor() {
  const taskId =
    TasksState.editingTaskId ||
    document.getElementById("task-edit-id").value;
  if (taskId) completeTask(taskId);
}
function reopenTaskFromEditor() {
  const taskId =
    TasksState.editingTaskId ||
    document.getElementById("task-edit-id").value;
  if (taskId) reopenTask(taskId);
}
function deleteTaskFromEditor() {
  const taskId =
    TasksState.editingTaskId ||
    document.getElementById("task-edit-id").value;
  if (taskId) deleteTask(taskId);
}
function completeTask(taskId) {
  if (!taskId) return;
  fetch(`/api/tasks/${taskId}/complete`, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => response.json())
    .then((result) => {
      if (result.error) {
        showToast("Failed to complete task: " + result.error, "error");
        return;
      }
      showToast("Task completed", "success");
      closeTaskEditor();
      updateScopedTask(taskId, (result && result.task) || { status: "completed" }, false);
      if (TasksState.selectedTaskId === taskId) {
        loadTaskDetails(taskId);
      }
    })
    .catch((error) => {
      showToast("Failed to complete task", "error");
      console.error("[TASK] completeTask error:", error);
    });
}
function reopenTask(taskId) {
  if (!taskId) return;
  fetch(`/api/tasks/${taskId}/reopen`, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => response.json())
    .then((result) => {
      if (result.error) {
        showToast("Failed to reopen task: " + result.error, "error");
        return;
      }
      showToast("Task reopened", "success");
      closeTaskEditor();
      updateScopedTask(taskId, (result && result.task) || { status: "todo" }, false);
      if (TasksState.selectedTaskId === taskId) {
        loadTaskDetails(taskId);
      }
    })
    .catch((error) => {
      showToast("Failed to reopen task", "error");
      console.error("[TASK] reopenTask error:", error);
    });
}
async function deleteTask(taskId) {
  if (!taskId) return;
  const ok = typeof gbConfirm === "function"
    ? await gbConfirm("Delete this task? This cannot be undone.", "Delete task")
    : (window.GBModal && typeof window.GBModal.confirm === "function"
      ? await new Promise((r) => window.GBModal.confirm("Delete this task? This cannot be undone.", "Delete task", () => r(true), () => r(false)))
      : false);
  if (!ok) {
    return;
  }
  fetch(`/api/tasks/${taskId}`, {
    method: "DELETE",
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => response.json())
    .then((result) => {
      if (result.error) {
        showToast("Failed to delete task: " + result.error, "error");
        return;
      }
      showToast("Task deleted", "success");
      closeTaskEditor();
      const wasSelected = String(TasksState.selectedTaskId || "") === String(taskId);
      updateScopedTask(taskId, null, true);
      if (wasSelected && typeof deselectTask === "function") deselectTask();
    })
    .catch((error) => {
      showToast("Failed to delete task", "error");
      console.error("[TASK] deleteTask error:", error);
    });
}
function isDoneStatus(status) {
  return ["done", "complete", "completed", "resolved"].includes(status);
}
function priorityToIndex(priority) {
  if (typeof priority === "number" && !Number.isNaN(priority)) {
    return String(Math.max(0, Math.min(3, priority)));
  }
  const map = {
    low: "0",
    medium: "1",
    normal: "1",
    high: "2",
    critical: "3",
    urgent: "3",
  };
  return map[String(priority || "").toLowerCase()] || "1";
}
