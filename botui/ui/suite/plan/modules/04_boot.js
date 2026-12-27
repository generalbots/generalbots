
(function (app) {
  "use strict";
  if (app._modules && app._modules.boot) return;
  const {
    Store,
    View,
    initViewTabs,
    initAuth,
    ensureServerPlan,
    wireToolbar,
    bindPlanCommentsBadge,
  } = app;

  function serverReady(id) {
    if (!id || app._disposed) return;
    if (typeof bindPlanCommentsBadge === "function") bindPlanCommentsBadge();
    if (!app._collabReady) {
      app._collabReady = true;
      if (typeof app.initCollab === "function") app.initCollab();
    }
  }

  function boot() {
    if (app._booted || app._disposed) return;
    app._booted = true;
    Store.load();
    if (typeof app.render === "function") {
      app._unsubscribers.push(Store.subscribe(app.render));
    }
    if (typeof initViewTabs === "function") initViewTabs();
    if (typeof initAuth === "function") initAuth();
    if (typeof wireToolbar === "function") wireToolbar();
    if (typeof app.wireNewTaskDraftToolbar === "function") app.wireNewTaskDraftToolbar();
    if (typeof app.ensureMoveToolbar === "function") app.ensureMoveToolbar();
    if (typeof app.renderEmptyState === "function") app.renderEmptyState();
    if (Store.loadState === "ready" && typeof app.render === "function") app.render();
    window.PlanStore = Store;
    window.PlanView = View;
    // An unreadable local plan is recovered, never replaced: do not create a
    // server plan behind a failed read.
    if (window.i18n && typeof window.i18n.translatePage === "function") {
      try { window.i18n.translatePage(app.root || document); } catch (_) { /* i18n optional */ }
    }
    if (Store.loadState === "ready") {
      const startServer = typeof app.bootstrapServerPlan === "function"
        ? app.bootstrapServerPlan
        : ensureServerPlan;
      const creation = typeof startServer === "function"
        ? Promise.resolve(startServer())
        : Promise.resolve(null);
      creation.then(function (id) {
        if (app._disposed) return;
        if (id) serverReady(id);
        if (typeof app.renderServerState === "function") app.renderServerState();
      }).catch(function () {
        if (app._disposed) return;
        if (typeof app.markServerError === "function") app.markServerError(0);
        else Store.serverState = "unavailable";
        if (typeof app.renderServerState === "function") app.renderServerState();
      });
    }
  }

  // Desktop windows inject plan.html after the document is already complete,
  // so DOMContentLoaded will not fire again. The last Plan module calls
  // scheduleBoot once all modules are present; direct opens still use the
  // real DOMContentLoaded event.
  function scheduleBoot() {
    if (app._booted || app._disposed) return;
    if (document.readyState === "loading") return;
    const node = app.root;
    const late = document.currentScript ||
      (node && typeof node.closest === "function" &&
        node.closest(".window-element, .window-element-glass, .window"));
    if (late) boot();
  }

  function onReady() { boot(); }
  if (document.readyState === "loading" || !document.currentScript) {
    window.addEventListener("DOMContentLoaded", onReady);
    app._cleanup.push(function () { window.removeEventListener("DOMContentLoaded", onReady); });
  }

  app.handleServerPlanReady = serverReady;
  app.boot = boot;
  app.scheduleBoot = scheduleBoot;
  app._modules.boot = true;
  Object.assign(app, { boot, scheduleBoot });
})(window.__gbPlan);
