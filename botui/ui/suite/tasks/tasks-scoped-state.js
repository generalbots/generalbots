/* =============================================================================
   TASKS APP JAVASCRIPT
   Automated Intelligent Task Management Interface
   ============================================================================= */

// =============================================================================
// STATE MANAGEMENT
// =============================================================================

// Prevent duplicate declaration when script is reloaded via HTMX
if (typeof TasksState === "undefined") {
  var TasksState = {
    selectedTaskId: null, // No task selected initially
    currentFilter: "complete",
    tasks: [],
    wsConnection: null,
    agentLogPaused: false,
    selectedItemType: "task", // task, goal, pending, scheduler, monitor
    loadingTaskId: null, // Prevent multiple simultaneous loads
    editingTaskId: null, // Task currently open in the edit modal
  };
}

// #2940 — HTMX re-evaluates these classic scripts each time the Tasks window
// is recreated. Keep cross-script state on a guarded namespace: a top-level
// const/let would throw "Identifier 'tasksWindow' has already been declared"
// on the second evaluation.
if (!window.TasksRuntime) {
  window.TasksRuntime = {
    windowEl: null,
    setupListeners: null,
    initRetries: 0,
    bound: new WeakMap(),
  };
}
if (!window.TasksRuntime.bound) window.TasksRuntime.bound = new WeakMap();

function getTasksWindow() {
  window.TasksRuntime.windowEl = document.getElementById("window-tasks");
  return window.TasksRuntime.windowEl;
}

// Bind once per element and purpose so re-initialisation cannot stack
// duplicate listeners on the same DOM node.
function tasksBindOnce(el, key) {
  if (!el) return false;
  var seen = window.TasksRuntime.bound.get(el);
  if (!seen) {
    seen = {};
    window.TasksRuntime.bound.set(el, seen);
  }
  if (seen[key]) return false;
  seen[key] = true;
  return true;
}

// #2934 — the only registered stats route returns an HTMX HTML fragment
// (botserver/crates/bottasks/src/lib.rs:55), not JSON. Parse the fragment so
// the filter pills render real numbers without a fetch/parse failure.
function parseTaskStatsFragment(html) {
  var stats = {};
  if (typeof DOMParser === "undefined" || typeof html !== "string") return stats;
  var doc = new DOMParser().parseFromString(html, "text/html");
  var root = doc.querySelector(".task-stats");
  if (!root) return stats;
  var keys = {
    all: "total",
    active: "active",
    done: "completed",
    overdue: "overdue",
    "due soon": "due_soon",
  };
  var nodes = root.querySelectorAll(".stat");
  for (var i = 0; i < nodes.length; i++) {
    var value = nodes[i].querySelector("b");
    if (!value) continue;
    var raw = (value.textContent || "").trim();
    if (!/^\d+$/.test(raw)) continue;
    var label = ((nodes[i].textContent || "").replace(raw, "")).trim().toLowerCase();
    var key = keys[label];
    if (key) stats[key] = Number(raw);
  }
  return stats;
}
window.parseTaskStatsFragment = parseTaskStatsFragment;

// Quick-intent result escaping/URL validation lives in the shared helper
// tasks-intent-security.js (loaded before this file).

// =============================================================================
// INITIALIZATION
// =============================================================================

// #2940 — HTMX can evaluate script tags after the first timer fires. Wait for
// the listener module to register before calling across script boundaries.
function scheduleTasksInit() {
  var rt = window.TasksRuntime;
  var w = getTasksWindow();
  if (!w || !w.querySelector(".tasks-app")) return;
  if (tasksBindOnce(w, "boot-afterSwap")) {
    w.addEventListener("htmx:afterSwap", function (evt) {
      var current = getTasksWindow();
      if (evt.detail.target && evt.detail.target.id === "main-content" && current && current.querySelector(".tasks-app")) {
        gbLog.debug("[Tasks] Detected tasks app loaded via HTMX, initializing...");
        scheduleTasksInit();
      }
    });
  }
  if (typeof rt.setupListeners !== "function") {
    if (rt.initRetries++ < 40) setTimeout(scheduleTasksInit, 50);
    return;
  }
  rt.initRetries = 0;
  initTasksApp();
}

// Every tasks module is a parser-blocking script on this page, so wait for the
// parse to finish before opening the socket: a `connected` frame delivered mid
// parse used to call helpers (addAgentLog, updateDetailTerminal, ...) that were
// not defined yet. The HTMX path already fires after its own swap.
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", scheduleTasksInit);
} else {
  setTimeout(scheduleTasksInit, 100);
}

function initTasksApp() {
  // Only init WebSocket if not already connected
  if (!TasksState.wsConnection || TasksState.wsConnection.readyState !== WebSocket.OPEN) {
    initWebSocket();
  } else {
    gbLog.debug("[Tasks] WebSocket already connected, skipping init");
  }
  if (typeof window.TasksRuntime.setupListeners !== "function") return;
  window.TasksRuntime.setupListeners();
  setupKeyboardShortcuts();
  setupIntentInputHandlers();
  setupHtmxListeners();
  if (typeof scrollAgentLogToBottom === "function") scrollAgentLogToBottom();
  gbLog.debug("[Tasks] Initialized");
}

// Helper to find pending manifest by normalized ID
function findPendingManifest(taskId) {
  if (!taskId) return null;
  const normalizedId = String(taskId).toLowerCase().trim();

  // Lookup using normalized ID (all storage now uses normalized keys)
  if (pendingManifestUpdates.has(normalizedId)) {
    return {
      key: normalizedId,
      manifest: pendingManifestUpdates.get(normalizedId),
    };
  }
  return null;
}

function setupHtmxListeners() {
  // Listen for HTMX content swaps to apply pending manifest updates
var tasksWindow = getTasksWindow();
if (tasksWindow && tasksBindOnce(tasksWindow, "detail-afterSwap")) {
  tasksWindow.addEventListener("htmx:afterSwap", function (evt) {
    const target = evt.detail.target;
    if (
      target &&
      (target.id === "task-detail-content" ||
        target.closest("#task-detail-content"))
    ) {
      gbLog.debug("[HTMX] Task detail content loaded, checking for pending manifest updates", "\n  selectedTaskId:", TasksState.selectedTaskId, "\n  pending keys:", Array.from(pendingManifestUpdates.keys()));
      // Check if there's a pending manifest update for the selected task
      const pending = findPendingManifest(TasksState.selectedTaskId);
      if (pending) {
        gbLog.debug("[HTMX] Applying pending manifest for task:", TasksState.selectedTaskId, "from key:", pending.key);
        setTimeout(() => {
          renderManifestProgress(TasksState.selectedTaskId, pending.manifest, 0);
        }, 50);
      } else {
        gbLog.debug("[HTMX] No pending manifest found for selected task");
      }
    }
  }, 100);
  }
}

function setupIntentInputHandlers() {
  const input = document.getElementById("quick-intent-input");
  const btn = document.getElementById("quick-intent-btn");
  var tasksWindow = getTasksWindow();

  if (input && btn && tasksBindOnce(input, "intent-enter")) {
    input.addEventListener("keypress", function (e) {
      if (e.key === "Enter" && input.value.trim()) {
        e.preventDefault();
        htmx.trigger(btn, "click");
      }
    }, 100);
  }

if (tasksWindow && tasksBindOnce(tasksWindow, "intent-beforeRequest")) {
  tasksWindow.addEventListener("htmx:beforeRequest", function (e) {
    if (e.detail.elt.id === "quick-intent-btn") {
      const resultDiv = document.getElementById("intent-result");
      resultDiv.innerHTML = `
        <div class="result-card">
          <div class="result-message">${TasksIntentSecurity.t("tasks-intent-processing", "Processing your request...")}</div>
          <div class="result-progress">
            <div class="result-progress-bar" style="width: 30%"></div>
          </div>
        </div>
      `;
    }
  }, 100);
}

if (tasksWindow && tasksBindOnce(tasksWindow, "intent-afterRequest")) {
  tasksWindow.addEventListener("htmx:afterRequest", function (e) {
    if (e.detail.elt.id === "quick-intent-btn") {
      const resultDiv = document.getElementById("intent-result");
      try {
        const response = JSON.parse(e.detail.xhr.responseText);

        // Handle async task creation (status 202 Accepted)
        if (response.status === "running" && response.task_id) {
          // Clear input immediately
          document.getElementById("quick-intent-input").value = "";

          // Select the task to show progress in detail panel
          setTimeout(() => {
            selectTask(response.task_id);
          }, 500);

          // Clear result div - progress is shown in floating panel
          resultDiv.innerHTML = "";

          // Trigger task list refresh to show new task
          htmx.trigger(document.body, "taskCreated");

          // Start polling for task status
          startTaskPolling(response.task_id);

          return;
        }

        // Handle completed task (legacy sync response)
        if (response.success) {
          TasksIntentSecurity.renderResult(resultDiv, response);

          document.getElementById("quick-intent-input").value = "";
          htmx.trigger(document.body, "taskCreated");
        } else {
          TasksIntentSecurity.renderResult(resultDiv, response);
        }
      } catch (err) {
        const card = document.createElement("div");
        card.className = "result-card";
        const message = document.createElement("div");
        message.className = "result-message result-error";
        message.textContent =
          "✗ " +
          TasksIntentSecurity.t("tasks-intent-failed", "Failed to process response");
        card.appendChild(message);
        resultDiv.innerHTML = "";
        resultDiv.appendChild(card);
      }
    }
  }, 100);
}

  // Save intent text before submit for progress display
  if (input && tasksBindOnce(input, "intent-input")) {
    input.addEventListener("input", function () {
      input.setAttribute("data-last-intent", input.value);
    }, 100);
  }
}

// Task polling for async task creation
if (typeof activePollingTaskId === "undefined") {
  var activePollingTaskId = null;
  var pollingInterval = null;
}

function startTaskPolling(taskId) {
  // Stop any existing polling
  stopTaskPolling();

  activePollingTaskId = taskId;
  let pollCount = 0;
  const maxPolls = 180; // 3 minutes at 1 second intervals

  gbLog.debug(`[POLL] Starting polling for task ${taskId}`);

  pollingInterval = setInterval(async () => {
    pollCount++;

    if (pollCount > maxPolls) {
      gbLog.debug(`[POLL] Max polls reached for task ${taskId}`);
      stopTaskPolling();
      errorFloatingProgress("Task timed out");
      return;
    }

    try {
      const response = await fetch(`/api/tasks/${taskId}`, {
        headers: {
          Accept: "application/json",
        },
      }, 100);
      if (!response.ok) {
        console.error(`[POLL] Failed to fetch task status: ${response.status}`);
        return;
      }

      const task = await response.json();
      gbLog.debug(`[POLL] Task ${taskId} status: ${task.status}, progress: ${task.progress || 0}%`);

      // Update progress
      const currentStep = task.current_step || 0;
      const totalSteps = task.total_steps || 100;
      const message = task.status || "Processing...";
      updateFloatingProgressBar(currentStep, totalSteps, message, "poll", null, null);

      // Check if task is complete
      // Update the task card in-place without refreshing entire list
      updateTaskCardFromPoll(taskId, task);

      if (task.status === "completed" || task.status === "complete") {
        stopTaskPolling();
        completeFloatingProgress(task);
        updateFilterCounts(); // Just update counts, not full list
        showToast("Task completed successfully!", "success");
      } else if (task.status === "failed" || task.status === "error") {
        stopTaskPolling();
        errorFloatingProgress(task.error || "Task failed");
        updateFilterCounts(); // Just update counts, not full list
        showToast(task.error || "Task failed", "error");
      }
    } catch (err) {
      console.error(`[POLL] Error polling task ${taskId}:`, err);
    }
  }, 1000); // Poll every 1 second
}

function stopTaskPolling() {
  if (pollingInterval) {
    clearInterval(pollingInterval);
    pollingInterval = null;
  }
  activePollingTaskId = null;
}

// =============================================================================
// WEBSOCKET CONNECTION
// =============================================================================

// Global singleton WebSocket - shared across all task views
// This ensures only ONE WebSocket connection exists for task progress
if (typeof window._taskProgressWsConnection === "undefined") {
  window._taskProgressWsConnection = null;
  window._taskProgressWsHandlers = new Set();
}

function initWebSocket() {
  // Use global singleton to prevent multiple connections
  // Check if global connection already exists and is open/connecting
  if (window._taskProgressWsConnection) {
    const state = window._taskProgressWsConnection.readyState;
    if (state === WebSocket.OPEN || state === WebSocket.CONNECTING) {
      gbLog.debug("[Tasks WS] Global WebSocket already connected/connecting, reusing");
      // Just update local reference
      TasksState.wsConnection = window._taskProgressWsConnection;
      return;
    }
  }

  const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
  const wsUrl = `${protocol}//${window.location.host}/ws/task-progress`;

  gbLog.debug("[Tasks WS] Creating SINGLETON WebSocket connection to:", wsUrl);

  try {
    const ws = new WebSocket(wsUrl);
    window._taskProgressWsConnection = ws;
    TasksState.wsConnection = ws;

    ws.onopen = function () {
      gbLog.debug("[Tasks WS] WebSocket connected successfully (singleton)");
      addAgentLog("info", "[SYSTEM] Connected to task orchestrator");
    };

    ws.onmessage = function (event) {
      gbLog.debug("[Tasks WS] Raw message received:", event.data);
      try {
        const data = JSON.parse(event.data);
        gbLog.debug("[Tasks WS] Parsed message:", data.type, data);
        handleWebSocketMessage(data);

        // Also forward to any registered handlers (e.g., ProgressPanel)
        window._taskProgressWsHandlers.forEach((handler) => {
          try {
            handler(data);
          } catch (e) {
            console.error("[Tasks WS] Handler error:", e);
          }
        }, 100);
      } catch (e) {
        console.error("[Tasks WS] Failed to parse message:", e, event.data);
      }
    };

    ws.onclose = function (event) {
      gbLog.debug("[Tasks WS] WebSocket disconnected, code:", event.code, "reason:", event.reason);
      window._taskProgressWsConnection = null;
      TasksState.wsConnection = null;
      setTimeout(initWebSocket, 5000);
    };

    ws.onerror = function (error) {
      console.error("[Tasks WS] WebSocket error:", error);
    };
  } catch (e) {
    console.error("[Tasks WS] Failed to create WebSocket:", e);
  }
}

// Register a handler to receive WebSocket messages (for ProgressPanel etc.)
function registerTaskProgressHandler(handler) {
  window._taskProgressWsHandlers.add(handler);
  gbLog.debug("[Tasks WS] Registered handler, total:", window._taskProgressWsHandlers.size);
}

// Unregister a handler
function unregisterTaskProgressHandler(handler) {
  window._taskProgressWsHandlers.delete(handler);
  gbLog.debug(
    "[Tasks WS] Unregistered handler, total:",
    window._taskProgressWsHandlers.size,
  );
}
