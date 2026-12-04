

if (typeof TasksState === "undefined") {
  var TasksState = {
    selectedTaskId: null,  
    currentFilter: "complete",
    tasks: [],
    wsConnection: null,
    agentLogPaused: false,
    selectedItemType: "task",  
    loadingTaskId: null,  
  };
}



(function(){ var __cb = function () {
  if (document.querySelector(".tasks-app")) {
    initTasksApp();
  }
}; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();

document.body.addEventListener("htmx:afterSwap", function (evt) {
  if (evt.detail.target && evt.detail.target.id === "main-content") {
    if (document.querySelector(".tasks-app")) {
      gbLog.debug(
        "[Tasks] Detected tasks app loaded via HTMX, initializing...",
      );
      initTasksApp();
    }
  }
});

function initTasksApp() {
  if (
    !TasksState.wsConnection ||
    TasksState.wsConnection.readyState !== WebSocket.OPEN
  ) {
    initWebSocket();
  } else {
    gbLog.debug("[Tasks] WebSocket already connected, skipping init");
  }
  setupEventListeners();
  setupKeyboardShortcuts();
  setupIntentInputHandlers();
  setupHtmxListeners();
  scrollAgentLogToBottom();
  gbLog.debug("[Tasks] Initialized");
}

function findPendingManifest(taskId) {
  if (!taskId) return null;
  const normalizedId = String(taskId).toLowerCase().trim();

  if (pendingManifestUpdates.has(normalizedId)) {
    return {
      key: normalizedId,
      manifest: pendingManifestUpdates.get(normalizedId),
    };
  }
  return null;
}

function setupHtmxListeners() {
  document.body.addEventListener("htmx:afterSwap", function (evt) {
    const target = evt.detail.target;
    if (
      target &&
      (target.id === "task-detail-content" ||
        target.closest("#task-detail-content"))
    ) {
      gbLog.debug(
        "[HTMX] Task detail content loaded, checking for pending manifest updates",
        "\n  selectedTaskId:",
        TasksState.selectedTaskId,
        "\n  pending keys:",
        Array.from(pendingManifestUpdates.keys()),
      );
      const pending = findPendingManifest(TasksState.selectedTaskId);
      if (pending) {
        gbLog.debug(
          "[HTMX] Applying pending manifest for task:",
          TasksState.selectedTaskId,
          "from key:",
          pending.key,
        );
        setTimeout(() => {
          renderManifestProgress(
            TasksState.selectedTaskId,
            pending.manifest,
            0,
          );
        }, 50);
      } else {
        gbLog.debug("[HTMX] No pending manifest found for selected task");
      }
    }
  });
}

function setupIntentInputHandlers() {
  const input = document.getElementById("quick-intent-input");
  const btn = document.getElementById("quick-intent-btn");

  if (input && btn) {
    input.addEventListener("keypress", function (e) {
      if (e.key === "Enter" && input.value.trim()) {
        e.preventDefault();
        htmx.trigger(btn, "click");
      }
    });
  }

  document.body.addEventListener("htmx:beforeRequest", function (e) {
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
  });

  document.body.addEventListener("htmx:afterRequest", function (e) {
    if (e.detail.elt.id === "quick-intent-btn") {
      const resultDiv = document.getElementById("intent-result");
      try {
        const response = JSON.parse(e.detail.xhr.responseText);

        if (response.status === "running" && response.task_id) {
          document.getElementById("quick-intent-input").value = "";

          setTimeout(() => {
            selectTask(response.task_id);
          }, 500);

          resultDiv.innerHTML = "";

          htmx.trigger(document.body, "taskCreated");

          startTaskPolling(response.task_id);

          return;
        }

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
  });

  if (input) {
    input.addEventListener("input", function () {
      input.setAttribute("data-last-intent", input.value);
    });
  }
}

if (typeof activePollingTaskId === "undefined") {
  var activePollingTaskId = null;
  var pollingInterval = null;
}

function startTaskPolling(taskId) {
  stopTaskPolling();

  activePollingTaskId = taskId;
  let pollCount = 0;
  const maxPolls = 180;  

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
      });
      if (!response.ok) {
        console.error(`[POLL] Failed to fetch task status: ${response.status}`);
        return;
      }

      const task = await response.json();
      gbLog.debug(
        `[POLL] Task ${taskId} status: ${task.status}, progress: ${task.progress || 0}%`,
      );

      const progress = task.progress || 0;
      const currentStep = task.current_step || 0;
      const totalSteps = task.total_steps || 100;
      const message = task.status || "Processing...";
      updateFloatingProgressBar(
        currentStep,
        totalSteps,
        message,
        "poll",
        null,
        null,
      );

      updateTaskCardFromPoll(taskId, task);

      if (task.status === "completed" || task.status === "complete") {
        stopTaskPolling();
        completeFloatingProgress(task);
        updateFilterCounts();  
        showToast("Task completed successfully!", "success");
      } else if (task.status === "failed" || task.status === "error") {
        stopTaskPolling();
        errorFloatingProgress(task.error || "Task failed");
        updateFilterCounts();  
        showToast(task.error || "Task failed", "error");
      }
    } catch (err) {
      console.error(`[POLL] Error polling task ${taskId}:`, err);
    }
  }, 1000);  
}

function stopTaskPolling() {
  if (pollingInterval) {
    clearInterval(pollingInterval);
    pollingInterval = null;
  }
  activePollingTaskId = null;
}


if (typeof window._taskProgressWsConnection === "undefined") {
  window._taskProgressWsConnection = null;
  window._taskProgressWsHandlers = new Set();
}

function initWebSocket() {
  if (window._taskProgressWsConnection) {
    const state = window._taskProgressWsConnection.readyState;
    if (state === WebSocket.OPEN || state === WebSocket.CONNECTING) {
      gbLog.debug(
        "[Tasks WS] Global WebSocket already connected/connecting, reusing",
      );
      TasksState.wsConnection = window._taskProgressWsConnection;
      return;
    }
  }

  const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
  const gbToken =
    window.localStorage.getItem("gb-access-token") ||
    window.sessionStorage.getItem("gb-access-token") ||
    "";
  const gbAuth = gbToken ? "?access_token=" + encodeURIComponent(gbToken) : "";
  const wsUrl = `${protocol}//${window.location.host}/ws/task-progress${gbAuth}`;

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

        window._taskProgressWsHandlers.forEach((handler) => {
          try {
            handler(data);
          } catch (e) {
            console.error("[Tasks WS] Handler error:", e);
          }
        });
      } catch (e) {
        console.error("[Tasks WS] Failed to parse message:", e, event.data);
      }
    };

    ws.onclose = function (event) {
      gbLog.debug(
        "[Tasks WS] WebSocket disconnected, code:",
        event.code,
        "reason:",
        event.reason,
      );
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

function registerTaskProgressHandler(handler) {
  window._taskProgressWsHandlers.add(handler);
  gbLog.debug(
    "[Tasks WS] Registered handler, total:",
    window._taskProgressWsHandlers.size,
  );
}

function unregisterTaskProgressHandler(handler) {
  window._taskProgressWsHandlers.delete(handler);
  gbLog.debug(
    "[Tasks WS] Unregistered handler, total:",
    window._taskProgressWsHandlers.size,
  );
}
