(function (window) {
  "use strict";

  /*
   * Help actions open the app before they start the walkthrough (#3606).
   *
   * A skipped tour is remembered per account and version. Resume must land on
   * the step that was skipped, so the launcher waits for that step's control
   * before it hands over to the overlay instead of starting against the empty
   * window body. Restart always begins at the first permitted step.
   */
  var T = window.__GBTour;
  if (!T || T.launchTour) return;

  var R = T.runtime;
  var TIMEOUT = 9000;

  function launchState() {
    if (!R.tourLaunch) R.tourLaunch = Object.create(null);
    return R.tourLaunch;
  }

  function resumeIndex(appId, options) {
    if (!options.resume || typeof T.progress !== "function") return 0;
    var record = T.progress(appId);
    if (!record || !(record.index > 0)) return 0;
    return record.index;
  }

  function stepTarget(appId, options) {
    var def = T.definitions[appId];
    var root = T.appRoot(appId);
    if (!def || !root || typeof T.resolveTarget !== "function") return false;
    var permitted = function (step) {
      return typeof T.stepPermitted !== "function" || T.stepPermitted(step);
    };
    var steps = def.steps;
    var index = resumeIndex(appId, options);
    if (index > 0) {
      var step = steps[Math.min(index, steps.length - 1)];
      return !!(permitted(step) && T.resolveTarget(step, root));
    }
    for (var i = 0; i < steps.length; i += 1) {
      if (permitted(steps[i]) && T.resolveTarget(steps[i], root)) return true;
    }
    return false;
  }

  function retry(appId, state) {
    var launches = launchState();
    if (launches[appId] !== state) return;
    if (stepTarget(appId, state.options) && typeof T.start === "function") {
      delete launches[appId];
      T.start(appId, state.options);
      return;
    }
    if (state.elapsed >= TIMEOUT) {
      delete launches[appId];
      /* The app opened but the anchor never appeared: let start() skip to the
       * first step that does exist rather than leave Help looking dead. */
      if (T.appRoot(appId) && typeof T.start === "function") T.start(appId, state.options);
      return;
    }
    state.elapsed += state.delay;
    state.delay = Math.min(Math.round(state.delay * 1.4), 700);
    state.timer = window.setTimeout(function () {
      retry(appId, state);
    }, state.delay);
  }

  function launchTour(appId, options) {
    options = options || {};
    var def = T.definitions[appId];
    if (!def || !def.steps || !def.steps.length) return false;
    var access = typeof T.access === "function" ? T.access(appId) : { ok: true };
    if (!access.ok) return false;
    var launches = launchState();
    if (launches[appId]) return true;
    if (typeof T.launchApp !== "function" || !T.launchApp(appId)) return false;
    var state = { options: options, elapsed: 0, delay: 120, timer: null };
    launches[appId] = state;
    retry(appId, state);
    return true;
  }

  T.launchTour = launchTour;
})(window);
