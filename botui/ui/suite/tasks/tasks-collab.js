"use strict";
/* Tasks collab wiring — mounts a "Comments" button on the task detail panel
 * and opens the shared threaded-comments panel (GBCollabComments) anchored to
 * the selected task. resource_type = "task", resource_id = task id. */
(function (window) {
  function mount() {
    var panel = document.getElementById("task-detail-panel");
    if (!panel || panel.__gbcMounted) return;
    panel.__gbcMounted = true;

    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "task-comments-btn";
    btn.textContent = "\uD83D\uDCAC Comments";
    btn.style.cssText =
      "display:block;width:calc(100% - 24px);margin:12px;background:var(--id-ink);color:var(--id-gray-100);" +
      "border:1px solid var(--id-ink);border-radius:6px;padding:8px 12px;font-size:13px;cursor:pointer;text-align:left;";
    btn.addEventListener("click", function () {
      var taskId = window.TasksState && window.TasksState.selectedTaskId;
      if (!taskId) {
        if (window.GBModal && typeof window.GBModal.alert === "function") {
          window.GBModal.alert("Select a task first to comment on it.");
        } else if (typeof window.showToast === "function") {
          window.showToast("Select a task first to comment on it.", "warning");
        } else if (window.GBToasts && typeof window.GBToasts.show === "function") {
          window.GBToasts.show("Tasks", "Select a task first to comment on it.", "warning");
        }
        return;
      }
      window.GBCollabComments.open({
        resourceType: "task",
        resourceId: String(taskId),
        title: "Task #" + taskId + " comments",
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
      share.textContent = "\uD83D\uDD17 Share task";
      share.style.cssText =
        "display:block;width:calc(100% - 24px);margin:0 12px 12px;background:var(--id-surface-solid);color:var(--id-ink);" +
        "border:1px solid var(--id-border);border-radius:6px;padding:8px 12px;font-size:13px;cursor:pointer;text-align:left;";
      share.addEventListener("click", function () {
        var taskId = window.TasksState && window.TasksState.selectedTaskId;
        if (!taskId) return;
        window.GBCollabShare.open({
          resourceType: "task",
          resourceId: String(taskId),
          title: "Share task #" + taskId,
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
