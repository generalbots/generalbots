
(function (app) {
  "use strict";
  const {
    Store,
    View,
    render,
    initViewTabs,
    initAuth,
    wireToolbar,
    connectCurrentPlan,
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
    connectCurrentPlan();
  });
})(window.__gbPlan);
