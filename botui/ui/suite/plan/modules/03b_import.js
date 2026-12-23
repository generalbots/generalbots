
/* #3996 — Plan JSON import is validated off to the side and only committed
 * after an explicit confirmation. A rejected or cancelled import leaves the
 * active plan, its local cache and the pending sync untouched. */
(function (app) {
  "use strict";
  if (app._modules && app._modules.import) return;
  const { DEFAULT_PLAN_ID, STATUSES, PRIORITIES, uid, today, civilDate, Store } = app;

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

  function showPlanImportAlert(message, title) {
    if (window.GBModal && typeof window.GBModal.alert === "function") {
      try { return Promise.resolve(window.GBModal.alert(message, title)); } catch (_) { /* logged below */ }
    }
    if (window.console && typeof window.console.error === "function") window.console.error(message);
    return Promise.resolve();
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

  function buildImportedPlan(parsed, tasks) {
    const previous = Store.data || {};
    return {
      id: DEFAULT_PLAN_ID,
      title: typeof parsed.title === "string" && parsed.title.trim()
        ? parsed.title
        : (typeof previous.title === "string" ? previous.title : ""),
      tasks: tasks.map(importedTask),
      members: Array.isArray(parsed.members) ? parsed.members.slice() : [],
      createdAt: isImportTimestamp(parsed.createdAt) ? parsed.createdAt : today()
    };
  }

  function commitImportedPlan(parsed, tasks) {
    const previous = Store.data;
    const candidate = buildImportedPlan(parsed, tasks);
    try {
      Store.data = candidate;
      Store.notify();
    } catch (error) {
      Store.data = previous;
      if (typeof Store.save === "function") Store.save();
      throw error;
    }
    candidate.tasks.forEach(function (task) { app.syncTaskToBackend(task, "create"); });
    return previous;
  }

  function askImportConfirmation(count) {
    const current = Store.data && Array.isArray(Store.data.tasks) ? Store.data.tasks.length : 0;
    const message = planImportText("plan-import-confirm",
      "Import {count} task(s)? This replaces the current plan and its {current} task(s). Cancel keeps the current plan.",
      { count: count, current: current });
    const title = planImportText("plan-import-confirm-title", "Replace the current plan?");
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      try {
        return Promise.resolve(window.GBModal.confirm(message, title)).then(function (answer) {
          return answer === true;
        });
      } catch (_) { /* a dismissed themed prompt resolves to false below */ }
    }
    return Promise.resolve(false);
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
      if (!(await askImportConfirmation(result.tasks.length))) {
        await showPlanImportAlert(planImportText("plan-import-cancelled", "Import cancelled. The current plan was kept."));
        return;
      }
      commitImportedPlan(parsed, result.tasks);
      await showPlanImportAlert(planImportText("plan-import-success",
        "Plan imported with {count} task(s).", { count: result.tasks.length }));
    } catch (error) {
      console.error(error);
      await showPlanImportAlert(planImportText("plan-invalid-file", "Invalid plan file."));
    } finally {
      if (input) input.value = "";
    }
  }

  app._modules.import = true;
  Object.assign(app, { onImportFile, validatePlanImport });
})(window.__gbPlan);
