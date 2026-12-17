
(function (app) {
  "use strict";
  if (app._modules && app._modules.serverState) return;
  const { Store, isServerPlanId, authHeaders } = app;
  let planCreation = null;

  function renderServerState() {
    if (typeof app.renderServerState === "function") app.renderServerState();
  }

  async function createServerPlan() {
    try {
      const res = await fetch("/api/plan", {
        method: "POST",
        headers: authHeaders(),
        body: JSON.stringify({ title: Store.data.title || "Meu Plano" })
      });
      if (!res.ok) {
        Store.serverState = "unavailable";
        return null;
      }
      const data = await res.json();
      if (!data || !data.ok || !data.plan || !data.plan.id) {
        Store.serverState = "unavailable";
        return null;
      }
      Store.data.id = data.plan.id;
      Store.serverState = "ready";
      Store.notify();
      return data.plan.id;
    } catch (e) {
      Store.serverState = "unavailable";
      if (window.gbLogError) window.gbLogError(e, "plan.create");
      else console.error("plan create failed", e);
      return null;
    }
  }

  function ensureServerPlan() {
    if (isServerPlanId(Store.data.id)) {
      Store.serverState = "ready";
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

  function retryServerConnection() {
    if (Store.loadState !== "ready") return Promise.resolve(null);
    Store.serverState = "checking";
    renderServerState();
    if (isServerPlanId(Store.data.id)) {
      return fetch("/api/plan/" + encodeURIComponent(Store.data.id), { headers: authHeaders() })
        .then(function (res) {
          if (!res || !res.ok) throw new Error("plan-unavailable");
          Store.serverState = "ready";
          renderServerState();
          if (typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(Store.data.id);
          return Store.data.id;
        })
        .catch(function () {
          Store.serverState = "unavailable";
          renderServerState();
          return null;
        });
    }
    return ensureServerPlan().then(function (id) {
      Store.serverState = id ? "ready" : "unavailable";
      if (id && typeof app.handleServerPlanReady === "function") app.handleServerPlanReady(id);
      renderServerState();
      return id;
    });
  }

  app._modules.serverState = true;
  Object.assign(app, { createServerPlan, ensureServerPlan, retryServerConnection });
})(window.__gbPlan);
