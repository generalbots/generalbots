function escapeProgressText(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;")
    .replace(/>/g, "&gt;").replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function errorFloatingProgress(errorMessage) {
  updateDetailTerminal(null, errorMessage, "error");
}
function updateActivityMetrics(activity) {
  if (!activity) return;
  gbLog.debug("[Tasks] Activity update:", activity);
}

function logFinalStats(activity) {
  if (!activity) return;
  let stats = "Generation complete";
  if (activity.files_created)
    stats += ` - ${activity.files_created.length} files`;
  if (activity.bytes_processed)
    stats += ` - ${Math.round(activity.bytes_processed / 1024)}KB`;
  gbLog.debug("[Tasks]", stats);
}

function addLLMStreamOutput(text) {
  const terminal = document.getElementById("floating-llm-terminal");
  if (!terminal) return;

  const line = document.createElement("div");
  line.className = "llm-output";
  line.textContent = text;
  terminal.appendChild(line);
  terminal.scrollTop = terminal.scrollHeight;

  while (terminal.children.length > 100) {
    terminal.removeChild(terminal.firstChild);
  }
}

function updateProgressUI(data) {
  const progressBar = document.getElementById("window-tasks").querySelector(".result-progress-bar");
  const resultDiv = document.getElementById("intent-result");

  if (data.total_steps && data.current_step) {
    const percent = Math.round((data.current_step / data.total_steps) * 100);

    if (progressBar) {
      progressBar.style.width = `${percent}%`;
    }

    if (resultDiv && data.message) {
      resultDiv.innerHTML = `
        <div class="result-card">
          <div class="result-message">${escapeProgressText(data.message)}</div>
          <div class="result-progress">
            <div class="result-progress-bar" style="width: ${percent}%"></div>
          </div>
          <div style="margin-top:8px;font-size: var(--id-text-xs);color:var(--id-gray-400);">
            Step ${escapeProgressText(data.current_step)}/${escapeProgressText(data.total_steps)} (${percent}%)
          </div>
        </div>
      `;
    }
  }
}

function setupEventListeners() {
  var tasksWindow = getTasksWindow();
  if (!tasksWindow) return;
  tasksWindow.querySelectorAll(".status-pill").forEach((pill) => {
    if (!tasksBindOnce(pill, "filter-click")) return;
    pill.addEventListener("click", function (e) {
      e.preventDefault();
      const filter = this.dataset.filter;
      setActiveFilter(filter, this);
    }, 100);
  }, 100);

  const searchInput = tasksWindow.querySelector(".topbar-search-input");
  if (searchInput && tasksBindOnce(searchInput, "search-input")) {
    searchInput.addEventListener(
      "input",
      debounce(function (e) {
        searchTasks(e.target.value);
      }, 300),
    );
  }

  tasksWindow.querySelectorAll(".topbar-nav-item").forEach((item) => {
    if (!tasksBindOnce(item, "nav-click")) return;
    item.addEventListener("click", function () {
      document
        .querySelectorAll(".topbar-nav-item")
        .forEach((i) => i.classList.remove("active"));
      this.classList.add("active");
    }, 100);
  }, 100);

  const logToggle = tasksWindow.querySelector(".progress-log-toggle");
  if (logToggle && tasksBindOnce(logToggle, "log-toggle")) {
    logToggle.addEventListener("click", toggleProgressLog);
  }
}

if (!window.TasksRuntime) window.TasksRuntime = { windowEl: null, setupListeners: null, initRetries: 0, bound: new WeakMap() };
window.TasksRuntime.setupListeners = setupEventListeners;

function setupKeyboardShortcuts() {
var tasksWindow = getTasksWindow();
if (tasksWindow && tasksBindOnce(tasksWindow, "keydown")) {
  tasksWindow.addEventListener("keydown", function (e) {
    if (e.key === "Escape") {
      deselectTask();
    }

    if ((e.metaKey || e.ctrlKey) && e.key === "k") {
      e.preventDefault();
      document.getElementById("window-tasks").querySelector(".topbar-search-input")?.focus();
    }

    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      navigateTasks(e.key === "ArrowDown" ? 1 : -1);
    }

    if (
      e.key === "Enter" &&
      document.getElementById("window-tasks").querySelector(".decision-option.selected")
    ) {
      submitDecision();
    }

    if (e.key >= "1" && e.key <= "5" && !e.target.matches("input, textarea")) {
      const pills = document.getElementById("window-tasks").querySelectorAll(".status-pill");
      const index = parseInt(e.key) - 1;
      if (pills[index]) {
        pills[index].click();
      }
    }
  }, 100);
  }
}


function selectTask(taskId) {
  TasksState.selectedTaskId = taskId;

  var tasksRoot = getTasksWindow();
  if (tasksRoot) {
    tasksRoot.querySelectorAll(".task-card").forEach((card) => {
      card.classList.toggle("selected", card.dataset.taskId == taskId);
    });
  }

  loadTaskDetails(taskId);

  const pending = findPendingManifest(taskId);
  if (pending) {
    gbLog.debug(
      "[selectTask] Found pending manifest for task:",
      taskId,
      "from key:",
      pending.key,
    );
    setTimeout(() => {
      renderManifestProgress(taskId, pending.manifest, 0, false);
    }, 300);
  }
}

function deselectTask() {
  TasksState.selectedTaskId = null;
  if (window.GBTasksDeadlineResponse) window.GBTasksDeadlineResponse.clear();
  document.getElementById("window-tasks").querySelectorAll(".task-card").forEach((card) => {
    card.classList.remove("selected");
  }, 100);
}

function navigateTasks(direction) {
  const cards = Array.from(document.getElementById("window-tasks").querySelectorAll(".task-card"));
  if (cards.length === 0) return;

  const currentIndex = cards.findIndex((c) => c.classList.contains("selected"));
  let newIndex;

  if (currentIndex === -1) {
    newIndex = direction === 1 ? 0 : cards.length - 1;
  } else {
    newIndex = currentIndex + direction;
    if (newIndex < 0) newIndex = cards.length - 1;
    if (newIndex >= cards.length) newIndex = 0;
  }

  const taskId = cards[newIndex].dataset.taskId;
  selectTask(taskId);
  cards[newIndex].scrollIntoView({ behavior: "smooth", block: "nearest" }, 100);
}

function setActiveFilter(filter, button) {
  TasksState.currentFilter = filter;

  document.getElementById("window-tasks").querySelectorAll(".status-pill").forEach((pill) => {
    pill.classList.remove("active");
  }, 100);
  button.classList.add("active");

  addAgentLog("info", `[FILTER] Showing ${filter} tasks`);
}

function searchTasks(query) {
  if (query.length > 0) {
    addAgentLog("info", `[SEARCH] Searching: "${query}"`);
  }

  const cards = document.getElementById("window-tasks").querySelectorAll(".task-card");
  cards.forEach((card) => {
    const title =
      card.querySelector(".task-card-title")?.textContent.toLowerCase() || "";
    const subtitle =
      card.querySelector(".task-card-subtitle")?.textContent.toLowerCase() ||
      "";
    const matches =
      title.includes(query.toLowerCase()) ||
      subtitle.includes(query.toLowerCase());
    card.style.display = matches || query === "" ? "block" : "none";
  }, 100);
}


function loadTaskDetails(taskId) {
  if (!taskId) {
    console.warn("[LOAD] No task ID provided");
    return;
  }

  if (TasksState.loadingTaskId === taskId) {
    gbLog.debug("[LOAD] Already loading task:", taskId);
    return;
  }

  addAgentLog("info", `[LOAD] Loading task #${taskId} details`);
  TasksState.loadingTaskId = taskId;
  if (window.GBTasksDeadlineResponse) window.GBTasksDeadlineResponse.load(taskId);

  const emptyState = document.getElementById("detail-empty");
  const detailContent = document.getElementById("task-detail-content");

  if (!detailContent) {
    console.error("[LOAD] task-detail-content element not found");
    TasksState.loadingTaskId = null;
    return;
  }

  if (emptyState) emptyState.style.display = "none";
  detailContent.style.display = "block";

  requestAnimationFrame(() => {
    if (typeof htmx !== "undefined" && htmx.ajax) {
      htmx
        .ajax("GET", `/api/tasks/${taskId}`, {
          target: "#task-detail-content",
          swap: "innerHTML",
        })
        .then(() => {
          TasksState.loadingTaskId = null;
        })
        .catch(() => {
          TasksState.loadingTaskId = null;
        }, 100);
    } else {
      console.error("[LOAD] HTMX not available");
      TasksState.loadingTaskId = null;
    }
  }, 100);
}

function updateTaskCard(task) {
  const card = document.getElementById("window-tasks").querySelector(`[data-task-id="${task.id}"]`);
  if (!card) return;

  const progressFill = card.querySelector(".task-progress-fill");
  const progressPercent = card.querySelector(".task-progress-percent");
  const progressSteps = card.querySelector(".task-progress-steps");

  if (progressFill) progressFill.style.width = `${task.progress}%`;
  if (progressPercent) progressPercent.textContent = `${task.progress}%`;
  if (progressSteps)
    progressSteps.textContent = `${task.currentStep}/${task.totalSteps} steps`;

  const statusBadge = card.querySelector(".task-card-status");
  if (statusBadge) {
    statusBadge.className = `task-card-status ${task.status}`;
    statusBadge.textContent = formatStatus(task.status);
  }
}

function updateTaskDetail(task) {
  const detailTitle = document.getElementById("window-tasks").querySelector(".task-detail-title");
  if (detailTitle) detailTitle.textContent = task.title;
}

function updateTaskCardFromPoll(taskId, task) {
  const card = document.getElementById("window-tasks").querySelector(`[data-task-id="${taskId}"]`);
  if (!card) return;

  const taskList = document.getElementById("task-list");
  if (
    taskList &&
    (taskList.classList.contains("htmx-swapping") ||
      taskList.classList.contains("htmx-settling"))
  ) {
    return;
  }

  const progressFill = card.querySelector(".task-progress-fill");
  const progressPercent = card.querySelector(".task-progress-percent");
  if (progressFill && task.progress !== undefined) {
    progressFill.style.width = `${task.progress}%`;
  }
  if (progressPercent && task.progress !== undefined) {
    progressPercent.textContent = `${Math.round(task.progress)}%`;
  }

  const statusBadge = card.querySelector(".task-card-status");
  if (statusBadge && task.status) {
    const oldStatus = statusBadge.className
      .split(" ")
      .find((c) => c !== "task-card-status");
    if (oldStatus) statusBadge.classList.remove(oldStatus);
    statusBadge.classList.add(task.status);
    statusBadge.textContent = formatStatus(task.status);
  }
}

function addTaskCardToList(taskId, title, status) {
  const taskList = document.getElementById("task-list");
  if (!taskList) return;

  if (taskList.querySelector(`[data-task-id="${taskId}"]`)) {
    return;
  }

  if (
    taskList.classList.contains("htmx-swapping") ||
    taskList.classList.contains("htmx-settling")
  ) {
    gbLog.debug("[TASK] Skipping card insert - list is being swapped");
    return;
  }

  const statusClass = status || "running";
  const statusText =
    formatStatus(status) ||
    (window.gbT ? window.gbT("tasks-status-running", "Running") : "Running");

  const cardHtml = `
    <div class="task-card ${statusClass}" data-task-id="${taskId}" onclick="selectTask('${taskId}')">
      <div class="task-card-header">
        <span class="task-card-icon">${window.GBIcons ? window.GBIcons.html("clipboard", 16) : ""}</span>
        <span class="task-card-title">${escapeHtml(title)}</span>
      </div>
      <div class="task-card-meta">
        <span class="task-card-status ${statusClass}">${statusText}</span>
        <span class="task-card-priority">medium</span>
      </div>
      <div class="task-card-progress">
        <div class="task-progress-bar">
          <div class="task-progress-fill" style="width: 0%"></div>
        </div>
        <span class="task-progress-percent">0%</span>
      </div>
      <div class="task-card-actions">
        <button class="task-action-btn" title="Edit" onclick="event.stopPropagation(); editTask('${taskId}')">${window.GBIcons ? window.GBIcons.html("pencil", 14) : ""}</button>
        <button class="task-action-btn" title="Complete" onclick="event.stopPropagation(); completeTask('${taskId}')">${window.GBIcons ? window.GBIcons.html("check", 14) : ""}</button>
        <button class="task-action-btn" title="Delete" onclick="event.stopPropagation(); deleteTask('${taskId}')">${window.GBIcons ? window.GBIcons.html("trash", 14) : ""}</button>
      </div>
    </div>
  `;

  taskList.insertAdjacentHTML("afterbegin", cardHtml);
}

function updateTaskCardStatus(taskId, status) {
  const card = document.getElementById("window-tasks").querySelector(`[data-task-id="${taskId}"]`);
  if (!card) return;

  const taskList = document.getElementById("task-list");
  if (
    taskList &&
    (taskList.classList.contains("htmx-swapping") ||
      taskList.classList.contains("htmx-settling"))
  ) {
    return;
  }

  const statusBadge = card.querySelector(".task-card-status");
  if (statusBadge) {
    statusBadge.className = `task-card-status ${status}`;
    statusBadge.textContent = formatStatus(status);
  }

  if (status === "completed") {
    const progressFill = card.querySelector(".task-progress-fill");
    const progressPercent = card.querySelector(".task-progress-percent");
    if (progressFill) progressFill.style.width = "100%";
    if (progressPercent) progressPercent.textContent = "100%";
  }
}
