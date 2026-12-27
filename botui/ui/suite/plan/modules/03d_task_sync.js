(function (app) {
  "use strict";
  if (app._modules && app._modules.sync) return;
  const { Store, isServerPlanId, authHeaders, $, clamp } = app;

  const PLAN_SYNC_TIMEOUT_MS = 15000;

  function markAllSaved() {
    const statusEl = $("#saveStatus");
    if (!statusEl) return;
    statusEl.setAttribute("data-i18n", "plan-status-all-saved");
    statusEl.textContent = window.gbT ? window.gbT("plan-status-all-saved", "All saved") : "All saved";
    statusEl.removeAttribute("data-state");
  }

  function markSyncFailed(status) {
    const statusEl = $("#saveStatus");
    if (!statusEl) return;
    const message = window.gbT
      ? window.gbT("plan-status-sync-failed", "Not saved — changes are kept here. Check your connection and try again.")
      : "Not saved — changes are kept here. Check your connection and try again.";
    statusEl.removeAttribute("data-i18n");
    statusEl.textContent = status ? message + " (" + status + ")" : message;
    statusEl.setAttribute("data-state", "error");
    if (status === 401 || status === 403) {
      Store.serverErrorStatus = status;
      Store.serverState = status === 401 ? "unauthenticated" : "forbidden";
    } else if (!status) {
      Store.serverErrorStatus = 0;
      Store.serverState = "unavailable";
    }
    if (!status || status === 401 || status === 403) {
      if (typeof app.renderServerState === "function") app.renderServerState();
    }
  }

  function taskPayload(planId, task) {
    return {
      plan_id: planId,
      task_id: task.id,
      title: task.title,
      status: task.status,
      priority: task.priority,
      assignee: typeof task.assignee === "string" ? task.assignee : "",
      start: task.start || null,
      end: task.end || null,
      progress: clamp(parseInt(task.progress, 10) || 0, 0, 100),
      tags: task.tags || []
    };
  }

  function postPlanTask(url, payload, headers) {
    const init = {
      method: "POST",
      headers: headers || authHeaders(),
      credentials: "same-origin",
      body: JSON.stringify(payload)
    };
    let timer = null;
    let controller = null;
    const stop = function () {
      if (timer !== null && typeof clearTimeout === "function") clearTimeout(timer);
      timer = null;
    };
    if (typeof AbortController !== "undefined" && typeof setTimeout === "function") {
      controller = new AbortController();
      init.signal = controller.signal;
      timer = setTimeout(function () { controller.abort(); }, PLAN_SYNC_TIMEOUT_MS);
    }
    return fetch(url, init).then(function (response) {
      stop();
      if (!response) return Promise.reject(Object.assign(new Error("rejected"), { status: 0 }));
      if (!response.ok) return Promise.reject(Object.assign(new Error("rejected"), { status: response.status }));
      if (typeof response.json !== "function") {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status }));
      }
      let parsed;
      try {
        parsed = response.json();
      } catch (error) {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status, cause: error }));
      }
      return Promise.resolve(parsed).then(function (data) {
        return { response: response, data: data };
      }, function (error) {
        return Promise.reject(Object.assign(new Error("malformed-response"), { status: response.status, cause: error }));
      });
    }).catch(function (error) {
      stop();
      if (error && typeof error.status === "number") return Promise.reject(error);
      return Promise.reject(Object.assign(new Error("network"), { status: 0, cause: error }));
    });
  }

  function serverTaskFromResponse(data, mode, task) {
    if (!data || typeof data !== "object" || data.ok !== true) return null;
    const serverTask = data.task;
    if (!serverTask || typeof serverTask !== "object" || Array.isArray(serverTask)) return null;
    if (typeof serverTask.id !== "string" || !serverTask.id.trim()) return null;
    if (mode !== "create" && task && serverTask.id !== task.id) return null;
    return serverTask;
  }

  function rewriteDependency(entry, oldId, newId) {
    if (typeof entry === "string") return entry === oldId ? newId : entry;
    if (!entry || typeof entry !== "object") return entry;
    const copy = Object.assign({}, entry);
    let changed = false;
    ["id", "task_id", "predecessor_id", "depends_on"].forEach(function (key) {
      if (copy[key] === oldId) {
        copy[key] = newId;
        changed = true;
      }
    });
    return changed ? copy : entry;
  }

  function reconcileTaskIdentity(oldId, serverTask) {
    if (!serverTask || typeof serverTask !== "object") return null;
    const serverId = typeof serverTask.id === "string" ? serverTask.id : "";
    if (!serverId.trim() || !Store.data || !Array.isArray(Store.data.tasks)) return null;
    const tasks = Store.data.tasks;
    let index = oldId ? tasks.findIndex(function (task) { return task.id === oldId; }) : -1;
    if (index < 0) index = tasks.findIndex(function (task) { return task.id === serverId; });
    const previous = index >= 0 ? tasks[index] : {};
    const next = Object.assign({}, previous, serverTask);
    next.id = serverId;
    if (Array.isArray(serverTask.depends)) next.depends = serverTask.depends.slice();
    else if (Array.isArray(serverTask.depends_on) && serverTask.depends_on.length) next.depends = serverTask.depends_on.slice();
    else if (!Array.isArray(next.depends)) next.depends = [];
    if (index >= 0) tasks[index] = next;
    else tasks.push(next);
    const renamed = Boolean(oldId && oldId !== serverId);
    if (renamed) {
      tasks.forEach(function (task) {
        if (Array.isArray(task.depends)) {
          task.depends = task.depends.map(function (entry) { return rewriteDependency(entry, oldId, serverId); });
        }
      });
    }
    Store.notify();
    if (renamed && typeof app.renameTaskIdentity === "function") app.renameTaskIdentity(oldId, serverId);
    if (renamed && window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
      window.GBCollab.send("plan_update", { content: JSON.stringify(Object.assign({ type: "task" }, next)) });
    }
    return next;
  }

  function syncTaskToBackend(task, mode, options) {
    const opts = options || {};
    if (!isServerPlanId(Store.data.id)) {
      const creation = typeof app.ensureServerPlan === "function"
        ? app.ensureServerPlan()
        : Promise.resolve(null);
      return creation.then(function (id) {
        if (!id) {
          const status = Store.serverErrorStatus || 0;
          markSyncFailed(status);
          if (typeof opts.onError === "function") opts.onError(status);
          return null;
        }
        return syncTaskToBackend(task, mode, options);
      }).catch(function (error) {
        console.error("plan task sync failed", error);
        markSyncFailed(0);
        if (typeof opts.onError === "function") opts.onError(0, error);
        return null;
      });
    }
    const url = mode === "create" ? "/api/plan/task" : "/api/plan/task/update";
    return postPlanTask(url, taskPayload(Store.data.id, task), authHeaders()).then(function (result) {
      const serverTask = serverTaskFromResponse(result.data, mode, task);
      if (!serverTask) {
        throw Object.assign(new Error("application-refused"), { status: result.response.status });
      }
      const reconciled = reconcileTaskIdentity(task.id, serverTask);
      if (!reconciled) {
        throw Object.assign(new Error("malformed-response"), { status: result.response.status });
      }
      markAllSaved();
      if (typeof opts.onSuccess === "function") opts.onSuccess(reconciled);
      return reconciled;
    }).catch(function (error) {
      const status = error && typeof error.status === "number" ? error.status : 0;
      console.error("plan task sync failed", error);
      markSyncFailed(status);
      if (typeof opts.onError === "function") opts.onError(status, error);
      return null;
    });
  }

  function syncTaskDelete(taskId) {
    if (!isServerPlanId(Store.data.id) || typeof taskId !== "string" || !taskId.trim()) {
      return Promise.resolve(true);
    }
    return postPlanTask("/api/plan/task/delete", {
      plan_id: Store.data.id,
      task_id: taskId
    }, authHeaders()).then(function (result) {
      if (!result || !result.data || result.data.ok !== true) {
        throw Object.assign(new Error("application-refused"), {
          status: result && result.response ? result.response.status : 0
        });
      }
      markAllSaved();
      return true;
    }).catch(function (error) {
      const status = error && typeof error.status === "number" ? error.status : 0;
      markSyncFailed(status);
      return false;
    });
  }

  app._modules.sync = true;
  Object.assign(app, {
    markAllSaved,
    markSyncFailed,
    taskPayload,
    postPlanTask,
    serverTaskFromResponse,
    reconcileTaskIdentity,
    syncTaskToBackend,
    syncTaskDelete
  });
})(window.__gbPlan);
