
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
    ensureServerPlan().then(function (id) {
      bindPlanCommentsBadge();
      if (id) initCollab();
    });
  });
})(window.__gbPlan);
