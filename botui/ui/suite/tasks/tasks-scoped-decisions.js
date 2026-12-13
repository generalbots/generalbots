
function authHeaders(extra) {
  if (window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
    return window.GBShared.auth.headers(extra);
  }
  return Object.assign({}, extra || {});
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
      showToast(decisionsT("tasks-decision-applied", "Decision applied successfully"), "success");
      addAgentLog("success", `[OK] Decision applied, task resuming`);
      clearDecisionError();

      const decisionSection = document.getElementById("window-tasks").querySelector(
        ".decision-required-section",
      );
      if (decisionSection) {
        decisionSection.style.display = "none";
      }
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

  fetch(`/api/tasks/${taskId}`, {
    headers: authHeaders({ "Content-Type": "application/json" }),
  })
    .then((response) => response.json())
    .then((data) => {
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
      document.getElementById("task-edit-priority").value = priorityToIndex(
        task.priority,
      );
      const dueField = document.getElementById("task-edit-due");
      const allDayField = document.getElementById("task-edit-all-day");
      const dueKind =
        typeof window.GBDateTime !== "undefined" && window.GBDateTime.kindOf
          ? window.GBDateTime.kindOf(task.due_date)
          : task.due_date
            ? "instant"
            : "";
      if (allDayField) allDayField.checked = dueKind === "date";
      if (allDayField && !allDayField.dataset.gbBound) {
        allDayField.dataset.gbBound = "1";
        allDayField.addEventListener("change", syncDueInputKind);
      }
      if (dueField) {
        dueField.type = dueKind === "date" ? "date" : "datetime-local";
        dueField.value =
          dueKind === "date"
            ? toDateInput(task.due_date)
            : task.due_date
              ? toDatetimeLocal(task.due_date)
              : "";
      }
      // #3211 — person picker, not a raw UUID field.
      setAssigneePicker("task-edit-assignee", task.assignee_id || "");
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
      showToast("Failed to load task", "error");
      console.error("[TASK] editTask error:", error);
    });
}

function closeTaskEditor() {
  const modal = document.getElementById("task-edit-modal");
  if (modal) modal.style.display = "none";
  TasksState.editingTaskId = null;
}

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

  const payload = {
    title: title || undefined,
    description: description ? description : null,
    priority: priorityIdx === "" ? null : priorityValues[parseInt(priorityIdx, 10)] || null,
    assignee_id: assignee ? assignee : null,
    due_date: due ? serializeDueInput(due, dueKind) : null,
    parent_id: parent ? parent : null,
  };

  fetch(`/api/tasks/${taskId}`, {
    method: "PATCH",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: JSON.stringify(payload),
  })
    .then((response) => response.json())
    .then((result) => {
      if (result.error) {
        showToast("Failed to save task: " + result.error, "error");
        return;
      }
      showToast("Task saved", "success");
      closeTaskEditor();
      htmx.trigger(document.body, "taskCreated");
      if (TasksState.selectedTaskId === taskId) {
        loadTaskDetails(taskId);
      }
    })
    .catch((error) => {
      showToast("Failed to save task", "error");
      console.error("[TASK] saveTaskEdit error:", error);
    });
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
      htmx.trigger(document.body, "taskCreated");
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
      htmx.trigger(document.body, "taskCreated");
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
      if (TasksState.selectedTaskId === taskId) {
        deselectTask();
      }
      htmx.trigger(document.body, "taskCreated");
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

function toDatetimeLocal(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n) => String(n).padStart(2, "0");
  return (
    `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` +
    `T${pad(d.getHours())}:${pad(d.getMinutes())}`
  );
}

// A date-only deadline ("2026-12-31") names a day, not an instant. Building it
// from local components keeps the same day in every time zone; `toISOString()`
// would move it to the previous day west of UTC.
function toDateInput(value) {
  if (!value) return "";
  if (typeof window.GBDateTime !== "undefined" && window.GBDateTime.dateOnly) {
    return window.GBDateTime.dateOnly(value);
  }
  const d = new Date(value);
  if (Number.isNaN(d.getTime())) return "";
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function syncDueInputKind() {
  const field = document.getElementById("task-edit-due");
  const allDay = document.getElementById("task-edit-all-day");
  if (!field || !allDay) return;
  if (allDay.checked) {
    const day = field.value ? toDateInput(field.value) : toDateInput(new Date());
    field.type = "date";
    field.value = day;
    return;
  }
  const previous = field.value;
  field.type = "datetime-local";
  if (previous && previous.length === 10) field.value = previous + "T09:00";
}

function serializeDueInput(value, kind) {
  if (typeof window.GBDateTime !== "undefined" && window.GBDateTime.fromInputValue) {
    return window.GBDateTime.fromInputValue(value, kind);
  }
  if (kind === "date") return toDateInput(value);
  const d = new Date(value);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

