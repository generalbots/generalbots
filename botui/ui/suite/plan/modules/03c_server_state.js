(function (app) {
  "use strict";
  if (app._modules && app._modules.serverState) return;
  const { Store, isServerPlanId, authHeaders } = app;
  let planCreation = null;

  function renderServerState() {
    if (typeof app.renderServerState === "function") app.renderServerState();
  }

  function markServerError(status) {
    const code = typeof status === "number" ? status : 0;
    Store.serverErrorStatus = code;
    if (code === 401) Store.serverState = "unauthenticated";
    else if (code === 403) Store.serverState = "forbidden";
    else Store.serverState = "unavailable";
    renderServerState();
  }

  function markServerReady() {
    Store.serverState = "ready";
    Store.serverErrorStatus = 0;
  }

  function planTaskFromServer(task, fallbackId) {
    const value = task && typeof task === "object" ? task : {};
    const depends = Array.isArray(value.depends)
      ? value.depends.slice()
      : (Array.isArray(value.depends_on) ? value.depends_on.slice() : []);
    return {
      id: typeof value.id === "string" && value.id ? value.id : String(fallbackId || ""),
      title: typeof value.title === "string" ? value.title : "",
      status: typeof value.status === "string" ? value.status : "todo",
      priority: typeof value.priority === "string" ? value.priority : "medium",
      assignee: typeof value.assignee === "string" ? value.assignee : "",
      start: typeof value.start === "number" ? value.start : null,
      end: typeof value.end === "number" ? value.end : null,
      progress: typeof value.progress === "number" ? value.progress : 0,
      tags: Array.isArray(value.tags) ? value.tags.slice() : [],
      depends: depends
    };
  }

  function adoptServerPlan(plan) {
    if (!plan || typeof plan !== "object" || !isServerPlanId(plan.id)) return null;
    const taskMap = plan.tasks && typeof plan.tasks === "object" ? plan.tasks : {};
    const tasks = Object.keys(taskMap).map(function (id) {
      return planTaskFromServer(taskMap[id], id);
    });
    const created = Date.parse(plan.created_at);
    Store.data = {
      id: plan.id,
      title: typeof plan.title === "string" && plan.title ? plan.title : Store.data.title,
      tasks: tasks,
      members: Array.isArray(plan.members) ? plan.members.slice() : [],
      createdAt: isNaN(created) ? Date.now() : created
    };
    Store.loadState = "ready";
    Store.firstUse = false;
    markServerReady();
    Store.notify();
    return Store.data.id;
  }

  async function fetchExistingServerPlan() {
    try {
      const res = await fetch("/api/plan", {
        method: "GET",
        headers: authHeaders(),
        credentials: "same-origin",
        cache: "no-store"
      });
      if (res.status === 401 || res.status === 403) {
        markServerError(res.status);
        return { aborted: true, plan: null };
      }
      if (!res.ok) return { aborted: false, plan: null };
      const data = await res.json();
      const plans = data && data.ok && Array.isArray(data.plans) ? data.plans : [];
      return { aborted: false, plan: plans[0] || null };
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "plan.list");
      else console.error("plan list failed", e);
      return { aborted: false, plan: null };
    }
  }

  async function syncLocalTasksToServer() {
    const tasks = Array.isArray(Store.data.tasks) ? Store.data.tasks.slice() : [];
    let failed = 0;
    for (let i = 0; i < tasks.length; i += 1) {
      if (typeof app.syncTaskToBackend !== "function") break;
      const synced = await app.syncTaskToBackend(tasks[i], "create");
      if (!synced) failed += 1;
    }
    return failed;
  }

  async function createServerPlan() {
    try {
      const res = await fetch("/api/plan", {
        method: "POST",
        headers: authHeaders(),
        credentials: "same-origin",
        body: JSON.stringify({ title: Store.data.title || "My Plan" })
      });
      if (!res.ok) {
        markServerError(res.status);
        return null;
      }
      const data = await res.json();
      if (!data || !data.ok || !data.plan || !data.plan.id) {
        markServerError(0);
        return null;
      }
      Store.data.id = data.plan.id;
      markServerReady();
      Store.notify();
      return data.plan.id;
    } catch (e) {
      if (window.gbLogError) window.gbLogError(e, "plan.create");
      else console.error("plan create failed", e);
      markServerError(0);
      return null;
    }
  }

  function ensureServerPlan() {
    if (isServerPlanId(Store.data.id)) {
      markServerReady();
      return Promise.resolve(Store.data.id);
    }
    if (!planCreation) {
      Store.serverState = "checking";
      renderServerState();
      planCreation = createServerPlan().then(function (id) {
        planCreation = null;
        renderServerState();
        return id;
      });
    }
    return planCreation;
  }

  async function bootstrapServerPlan() {
    if (isServerPlanId(Store.data.id)) {
      markServerReady();
      renderServerState();
      return Store.data.id;
    }
    const hasLocalTasks = Array.isArray(Store.data.tasks) && Store.data.tasks.length > 0;
    if (!hasLocalTasks) {
      const found = await fetchExistingServerPlan();
      if (app._disposed) return null;
      if (found && found.aborted) return null;
      if (found && found.plan) {
        const adopted = adoptServerPlan(found.plan);
        if (adopted) {
          renderServerState();
          return adopted;
        }
      }
    }
    const id = await ensureServerPlan();
    if (!id) return null;
    if (hasLocalTasks) await syncLocalTasksToServer();
    renderServerState();
    return id;
  }

  function retryServerConnection() {
    if (Store.loadState !== "ready") return Promise.resolve(null);
    Store.serverState = "checking";
    renderServerState();
    if (isServerPlanId(Store.data.id)) {
      return fetch("/api/plan/" + encodeURIComponent(Store.data.id), {
        headers: authHeaders(),
        credentials: "same-origin",
        cache: "no-store"
      })
        .then(function (res) {
          if (res.status === 401 || res.status === 403) {
            markServerError(res.status);
            return null;
          }
          if (!res || !res.ok) throw new Error("plan-unavailable");
          return res.json().then(function (data) {
            const hasTasks = Array.isArray(Store.data.tasks) && Store.data.tasks.length > 0;
            if (!hasTasks && data && data.ok && data.plan) {
              const adopted = adoptServerPlan(data.plan);
              if (adopted) return adopted;
            }
            markServerReady();
            renderServerState();
            if (typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(Store.data.id);
            return Store.data.id;
          });
        })
        .catch(function () {
          markServerError(0);
          return null;
        });
    }
    return bootstrapServerPlan().then(function (id) {
      if (id && typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(id);
      renderServerState();
      return id;
    });
  }

  app._modules.serverState = true;
  Object.assign(app, {
    createServerPlan,
    ensureServerPlan,
    bootstrapServerPlan,
    adoptServerPlan,
    fetchExistingServerPlan,
    markServerError,
    markServerReady,
    retryServerConnection
  });
})(window.__gbPlan);
