
(function (app) {
  "use strict";
  const {
    Store,
    View,
    render,
    initViewTabs,
    initAuth,
    initCollab,
    ensureServerPlan,
    wireToolbar,
    bindPlanCommentsBadge,
  } = app;

  window.addEventListener("DOMContentLoaded", function () {
    Store.load();
    Store.subscribe(render);
    initViewTabs();
    initAuth();
    wireToolbar();
    render();
    window.PlanStore = Store;
    window.PlanView = View;
    // An unreadable local plan is recovered, never replaced: do not create a
    // server plan behind a failed read.
    if (Store.loadState === "ready") {
      ensureServerPlan().then(function (id) {
        bindPlanCommentsBadge();
        if (id) initCollab();
      });
    }
  });
})(window.__gbPlan);
