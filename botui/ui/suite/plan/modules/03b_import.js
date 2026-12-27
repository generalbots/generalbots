/* #3996 — Plan JSON import is validated off to the side and only committed
 * after an explicit confirmation. A rejected or cancelled import leaves the
 * active plan, its local cache and the pending sync untouched. */
(function (app) {
  "use strict";
  if (app._modules && app._modules.import) return;
  const { DEFAULT_PLAN_ID, STATUSES, PRIORITIES, uid, today, civilDate, Store, isServerPlanId } = app;

  const IMPORT_REASONS = {
    shape: ["plan-import-reason-shape", "it is not a task object"],
    title: ["plan-import-reason-title", "it has no title"],
    id: ["plan-import-reason-id", "its identifier is missing or duplicated"],
    dates: ["plan-import-reason-dates", "its start or end date is not a valid date"],
    range: ["plan-import-reason-range", "its end date is before its start date"],
    progress: ["plan-import-reason-progress", "its progress is not a number from 0 to 100"],
    status: ["plan-import-reason-status", "its status is not one of the board columns"],
    priority: ["plan-import-reason-priority", "its priority is not a known priority"],
    lists: ["plan-import-reason-lists", "its tags or dependencies are not lists"],
  };

  function planImportText(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    const value = String(fallback == null ? key : fallback);
    if (!params || typeof params !== "object") return value;
    return value.replace(/\{\s*([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function planDialog(options) {
    const opts = options || {};
    const host = document.getElementById("plan-modal-container");
    if (!host) {
      if (opts.kind === "confirm" && typeof window.confirm === "function") {
        return Promise.resolve(window.confirm(opts.message));
      }
      if (typeof window.alert === "function") {
        window.alert(opts.message);
        return Promise.resolve(true);
      }
      return Promise.resolve(opts.kind !== "confirm");
    }
    return new Promise(function (resolve) {
      const previous = document.activeElement;
      let settled = false;
      const close = function (result) {
        if (settled) return;
        settled = true;
        host.innerHTML = "";
        document.removeEventListener("keydown", onKey, true);
        if (previous && previous.isConnected && typeof previous.focus === "function") {
          try { previous.focus({ preventScroll: true }); } catch (_) { /* best effort */ }
        }
        resolve(result);
      };
      const onKey = function (event) {
        if (!event || event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        close(opts.kind === "confirm" ? false : true);
      };
      const backdrop = document.createElement("div");
      backdrop.className = "plan-modal-backdrop";
      backdrop.addEventListener("click", function () {
        close(opts.kind === "confirm" ? false : true);
      });
      const dialog = document.createElement("div");
      dialog.className = "plan-modal";
      dialog.setAttribute("role", "dialog");
      dialog.setAttribute("aria-modal", "true");
      const header = document.createElement("div");
      header.className = "plan-modal-header";
      const heading = document.createElement("h3");
      heading.textContent = opts.title || planImportText("plan-import-alert-title", "Plan import");
      header.appendChild(heading);
      const body = document.createElement("div");
      body.className = "plan-modal-body";
      const message = document.createElement("p");
      message.style.whiteSpace = "pre-wrap";
      message.textContent = String(opts.message || "");
      body.appendChild(message);
      const footer = document.createElement("div");
      footer.className = "plan-modal-footer";
      if (opts.kind === "confirm") {
        const cancel = document.createElement("button");
        cancel.type = "button";
        cancel.id = "plan-dialog-cancel";
        cancel.className = "plan-btn plan-btn-secondary";
        cancel.textContent = opts.cancelLabel || planImportText("action-cancel", "Cancel");
        cancel.addEventListener("click", function () { close(false); });
        footer.appendChild(cancel);
      }
      const ok = document.createElement("button");
      ok.type = "button";
      ok.id = "plan-dialog-ok";
      ok.className = "plan-btn plan-btn-primary";
      ok.textContent = opts.okLabel || planImportText("plan-dialog-ok", "OK");
      ok.addEventListener("click", function () { close(true); });
      footer.appendChild(ok);
      dialog.appendChild(header);
      dialog.appendChild(body);
      dialog.appendChild(footer);
      host.innerHTML = "";
      host.appendChild(backdrop);
      host.appendChild(dialog);
      document.addEventListener("keydown", onKey, true);
      if (typeof ok.focus === "function") ok.focus();
    });
  }

  function showPlanImportAlert(message, title) {
    const heading = title || planImportText("plan-import-alert-title", "Plan import");
    if (window.GBModal && typeof window.GBModal.alert === "function") {
      try { return Promise.resolve(window.GBModal.alert(message, heading)); }
      catch (_) { /* fall back to the in-app dialog below */ }
    }
    return planDialog({
      kind: "alert",
      title: heading,
      message: message,
      okLabel: planImportText("plan-dialog-ok", "OK")
    });
  }

  function askConfirm(message, title) {
    const heading = title || planImportText("modal-confirm-title", "Confirm");
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      try {
        return Promise.resolve(window.GBModal.confirm(message, heading)).then(function (answer) {
          return answer === true;
        });
      } catch (_) { /* fall back to the in-app dialog below */ }
    }
    return planDialog({
      kind: "confirm",
      title: heading,
      message: message,
      okLabel: planImportText("action-confirm", "Confirm"),
      cancelLabel: planImportText("action-cancel", "Cancel")
    });
  }

  function isImportTimestamp(value) {
    return typeof value === "number" && Number.isFinite(value);
  }

  function isImportTextList(value) {
    return value === undefined || value === null ||
      (Array.isArray(value) && value.every(function (item) { return typeof item === "string"; }));
  }

  function importTaskIssue(task, seenIds) {
    if (!task || typeof task !== "object" || Array.isArray(task)) return "shape";
    if (typeof task.title !== "string" || !task.title.trim()) return "title";
    if (task.id !== undefined && task.id !== null) {
      if (typeof task.id !== "string" || !task.id.trim()) return "id";
      if (seenIds.indexOf(task.id) >= 0) return "id";
      seenIds.push(task.id);
    }
    if (task.start !== undefined && task.start !== null && !isImportTimestamp(task.start)) return "dates";
    if (task.end !== undefined && task.end !== null && !isImportTimestamp(task.end)) return "dates";
    if (isImportTimestamp(task.start) && isImportTimestamp(task.end) && task.end < task.start) return "range";
    if (task.progress !== undefined && task.progress !== null &&
        !(isImportTimestamp(task.progress) && task.progress >= 0 && task.progress <= 100)) return "progress";
    if (task.status !== undefined && task.status !== null &&
        !STATUSES.some(function (s) { return s.id === task.status; })) return "status";
    if (task.priority !== undefined && task.priority !== null &&
        !PRIORITIES.some(function (p) { return p.id === task.priority; })) return "priority";
    if (!isImportTextList(task.tags) || !isImportTextList(task.depends)) return "lists";
    return null;
  }

  function validatePlanImport(parsed) {
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return { error: "plan-invalid-file" };
    if (!Array.isArray(parsed.tasks)) return { error: "plan-import-error-tasks" };
    const seenIds = [];
    for (let index = 0; index < parsed.tasks.length; index += 1) {
      const issue = importTaskIssue(parsed.tasks[index], seenIds);
      if (issue) return { error: "task", index: index + 1, reason: issue };
    }
    return { tasks: parsed.tasks };
  }

  function importedTask(task) {
    const now = today();
    return {
      id: typeof task.id === "string" && task.id.trim() ? task.id : uid(),
      title: task.title.trim(),
      status: STATUSES.some(function (s) { return s.id === task.status; }) ? task.status : "todo",
      priority: PRIORITIES.some(function (p) { return p.id === task.priority; }) ? task.priority : "medium",
      start: isImportTimestamp(task.start) ? civilDate(task.start) : now,
      end: isImportTimestamp(task.end) ? civilDate(task.end) : now,
      progress: isImportTimestamp(task.progress) ? task.progress : 0,
      assignee: typeof task.assignee === "string" ? task.assignee : "",
      tags: Array.isArray(task.tags) ? task.tags.slice() : [],
      depends: Array.isArray(task.depends) ? task.depends.slice() : []
    };
  }

  function buildImportedPlan(parsed, tasks, previousPlan) {
    const previous = previousPlan || Store.data || {};
    const previousId = typeof previous.id === "string" ? previous.id : "";
    return {
      id: isServerPlanId(previousId) ? previousId : DEFAULT_PLAN_ID,
      title: typeof parsed.title === "string" && parsed.title.trim()
        ? parsed.title
        : (typeof previous.title === "string" ? previous.title : ""),
      tasks: tasks.map(importedTask),
      members: Array.isArray(parsed.members) ? parsed.members.slice() : [],
      createdAt: isImportTimestamp(parsed.createdAt) ? parsed.createdAt : today()
    };
  }

  async function deleteOldServerTasks(planId, previousTasks) {
    if (typeof app.postPlanTask !== "function") return;
    for (let i = 0; i < previousTasks.length; i += 1) {
      const old = previousTasks[i];
      if (!old || typeof old.id !== "string" || !isServerPlanId(old.id)) continue;
      try {
        await app.postPlanTask("/api/plan/task/delete", {
          plan_id: planId,
          task_id: old.id
        }, app.authHeaders ? app.authHeaders() : undefined);
      } catch (_) { /* a missing old task does not block the import */ }
    }
  }

  async function commitImportedPlan(parsed, tasks) {
    const previous = Store.data;
    const previousTasks = previous && Array.isArray(previous.tasks) ? previous.tasks.slice() : [];
    const previousServerId = previous && isServerPlanId(previous.id) ? previous.id : "";
    const candidate = buildImportedPlan(parsed, tasks, previous);
    Store.data = candidate;
    Store.notify();

    const result = { ok: false, saved: false, failed: candidate.tasks.length };
    if (typeof app.ensureServerPlan !== "function") return result;
    let planId = null;
    try {
      planId = await app.ensureServerPlan();
    } catch (_) {
      planId = null;
    }
    if (!planId) return result;
    result.saved = true;
    if (previousServerId && previousServerId === planId) {
      await deleteOldServerTasks(planId, previousTasks);
    }
    const imported = candidate.tasks.slice();
    let failed = 0;
    for (let i = 0; i < imported.length; i += 1) {
      if (typeof app.syncTaskToBackend !== "function") {
        failed += 1;
        continue;
      }
      const synced = await app.syncTaskToBackend(imported[i], "create");
      if (!synced) failed += 1;
    }
    result.failed = failed;
    result.ok = failed === 0;
    return result;
  }

  async function onImportFile(e) {
    const input = e && e.target;
    const file = input && input.files && input.files[0];
    if (!file) {
      if (input) input.value = "";
      return;
    }
    try {
      let text;
      try {
        text = await file.text();
      } catch (_) {
        await showPlanImportAlert(planImportText("plan-import-error-read", "That file could not be read. Choose it again."));
        return;
      }
      let parsed;
      try {
        parsed = JSON.parse(text);
      } catch (_) {
        await showPlanImportAlert(planImportText("plan-import-error-json", "That file is not valid JSON. Choose the corrected file and try again."));
        return;
      }
      const result = validatePlanImport(parsed);
      if (result.error === "task") {
        const reasonSpec = IMPORT_REASONS[result.reason] || IMPORT_REASONS.shape;
        const reason = planImportText(reasonSpec[0], reasonSpec[1]);
        const message = planImportText("plan-import-error-task",
          "Task {index} cannot be imported: {reason}. Fix it and choose the file again.",
          { index: result.index, reason: reason });
        await showPlanImportAlert(message);
        return;
      }
      if (result.error) {
        await showPlanImportAlert(planImportText(result.error, "Invalid plan file."));
        return;
      }
      const confirmed = await askConfirm(
        planImportText("plan-import-confirm",
          "Import {count} task(s)? This replaces the current plan and its {current} task(s). Cancel keeps the current plan.",
          { count: result.tasks.length, current: Store.data && Array.isArray(Store.data.tasks) ? Store.data.tasks.length : 0 }),
        planImportText("plan-import-confirm-title", "Replace the current plan?"));
      if (!confirmed) {
        await showPlanImportAlert(planImportText("plan-import-cancelled", "Import cancelled. The current plan was kept."));
        return;
      }
      const outcome = await commitImportedPlan(parsed, result.tasks);
      if (outcome.ok) {
        await showPlanImportAlert(planImportText("plan-import-success",
          "Plan imported with {count} task(s).", { count: result.tasks.length }));
      } else if (outcome.saved) {
        await showPlanImportAlert(planImportText("plan-import-sync-failed",
          "Plan imported on this device, but {count} task(s) could not be saved to the server.",
          { count: outcome.failed }));
      } else {
        await showPlanImportAlert(planImportText("plan-import-save-failed",
          "Plan imported on this device, but it could not be saved to the server."));
      }
    } catch (error) {
      console.error(error);
      await showPlanImportAlert(planImportText("plan-invalid-file", "Invalid plan file."));
    } finally {
      if (input) input.value = "";
    }
  }

  app._modules.import = true;
  Object.assign(app, {
    onImportFile,
    validatePlanImport,
    planAlert: showPlanImportAlert,
    planConfirm: askConfirm
  });
})(window.__gbPlan);
