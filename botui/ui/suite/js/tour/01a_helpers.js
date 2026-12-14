(function (window) {
  "use strict";

  /*
   * Permission helpers and app launch for the guided tour (#3606).
   *
   * `stepPermitted` keeps a role-gated step out of the suggestion and out of
   * the step sequence for every account that cannot see it. `launchApp` opens
   * the app through the same window manager entry the launcher uses, so Help
   * can resume a skipped walkthrough in an app that is currently closed.
   */
  var T = window.__GBTour;
  if (!T || T.stepPermitted) return;

  function appSpec(appId) {
    var apps = window.APPS_REGISTRY || [];
    for (var i = 0; i < apps.length; i += 1) {
      if (apps[i] && apps[i].id === appId) return apps[i];
    }
    return null;
  }

  function canSeeAdminApps() {
    var wm = window.__GBWindowManager || window.WindowManager || {};
    return typeof wm.canSeeAdminApps === "function" && wm.canSeeAdminApps();
  }

  function stepPermitted(step) {
    if (!step) return false;
    var role = step.requiresRole || step.role || "";
    var needsAdmin = step.admin === true || role === "admin" ||
      (Array.isArray(role) && role.indexOf("admin") !== -1);
    if (needsAdmin && !canSeeAdminApps()) return false;
    if (typeof step.permitted === "function") {
      try {
        return step.permitted() !== false;
      } catch (e) {
        return false;
      }
    }
    return true;
  }

  function launchApp(appId) {
    var wm = window.WindowManager;
    if (!wm || typeof wm.launchFromMenu !== "function") return false;
    var spec = appSpec(appId);
    var hxGet = (spec && (spec.hxGet || spec.url)) || ("/suite/" + appId + "/" + appId + ".html");
    wm.launchFromMenu(appId, (spec && spec.title) || appId, hxGet);
    return true;
  }

  T.appSpec = appSpec;
  T.stepPermitted = stepPermitted;
  T.launchApp = launchApp;
})(window);
