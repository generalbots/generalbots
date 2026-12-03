"use strict";
/* Tasks collab wiring — mounts a "Comments" button on the task detail panel
 * and opens the shared threaded-comments panel (GBCollabComments) anchored to
 * the selected task. resource_type = "task", resource_id = task id.
 *
 * #3036 — the panel also mounts the share dialog (GBCollabShare) so the collab
 * grant gate is satisfiable in-app: the server fails closed on
 * GET/POST /api/collab/comments (403 error-collab-owner-only, no silent empty
 * thread), and the share flow bootstraps ownership (ensure_owner) plus grants
 * a colleague by e-mail — after which both owner and collaborator read and
 * post on the same thread. */
(function (window) {
  // #2095 — user-visible strings resolve through the shared catalogue
  // (window.gbT) with the authored English text as fallback. App-prefixed
  // name mirrors the docsT helper (#2091).
  function tasksT(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  // Always the live selection, never a cached/placeholder id.
  function selectedTaskId() {
    return window.TasksState && window.TasksState.selectedTaskId;
  }

  function warnNoSelection() {
    var message = tasksT("tasks-comments-select-task", "Select a task first to comment on it.");
    if (window.GBModal && typeof window.GBModal.alert === "function") {
      window.GBModal.alert(message);
    } else if (typeof window.showToast === "function") {
      window.showToast(message, "warning");
    } else if (window.GBToasts && typeof window.GBToasts.show === "function") {
      window.GBToasts.show(tasksT("tasks-title", "Tasks"), message, "warning");
    }
  }

  function mount() {
    var panel = document.getElementById("task-detail-panel");
    if (!panel || panel.__gbcMounted) return;
    panel.__gbcMounted = true;

    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "task-comments-btn";
    btn.textContent = "\uD83D\uDCAC " + tasksT("tasks-comments-button", "Comments");
    btn.style.cssText =
      "display:block;width:calc(100% - 24px);margin:12px;background:var(--id-ink);color:var(--id-gray-100);" +
      "border:1px solid var(--id-ink);border-radius:var(--id-radius-control);padding:8px 12px;font-size: var(--id-text-xs);cursor:pointer;text-align:left;";
    btn.addEventListener("click", function () {
      var taskId = selectedTaskId();
      if (!taskId) {
        warnNoSelection();
        return;
      }
      window.GBCollabComments.open({
        resourceType: "task",
        resourceId: String(taskId),
        title: tasksT("tasks-comments-title", "Task #{$taskId} comments", { taskId: taskId }),
        notify: function (msg, type) {
          if (typeof window.showToast === "function") window.showToast(msg, type);
        },
      });
    });
    panel.insertBefore(btn, panel.firstChild);

    // #3036 — grant a colleague access from the same panel. Without this the
    // collab comment gate could only be satisfied through a raw API call.
    if (window.GBCollabShare) {
      var share = document.createElement("button");
      share.type = "button";
      share.className = "task-share-btn";
      share.textContent = "\uD83D\uDD17 " + tasksT("tasks-share-button", "Share task");
      share.style.cssText =
        "display:block;width:calc(100% - 24px);margin:0 12px 12px;background:var(--id-surface-solid);color:var(--id-ink);" +
        "border:1px solid var(--id-border);border-radius:var(--id-radius-control);padding:8px 12px;font-size: var(--id-text-xs);cursor:pointer;text-align:left;";
      share.addEventListener("click", function () {
        var taskId = selectedTaskId();
        if (!taskId) return;
        window.GBCollabShare.open({
          resourceType: "task",
          resourceId: String(taskId),
          title: tasksT("tasks-share-title", "Share task #{$taskId}", { taskId: taskId }),
        });
      });
      panel.insertBefore(share, btn.nextSibling);
    }
  }

  // The detail panel may be present at init, or arrive later via HTMX.
  function tryMount() {
    if (document.getElementById("task-detail-panel")) mount();
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", tryMount);
  } else {
    tryMount();
  }
  // Retry a few times in case the tasks app is injected later.
  var attempts = 0;
  var retry = setInterval(function () {
    attempts++;
    if (document.getElementById("task-detail-panel")) { mount(); clearInterval(retry); }
    else if (attempts > 40) { clearInterval(retry); }
  }, 250);
})(window);
