(function (window) {
  "use strict";

  var T = window.__GBTour;
  if (!T) return;

  var api = {
    define: T.define,
    start: T.start,
    resume: function (appId, options) {
      var merged = options || {};
      merged.force = true;
      merged.resume = true;
      return T.start(appId, merged);
    },
    restart: function (appId, options) {
      var merged = options || {};
      merged.force = true;
      merged.restart = true;
      return T.start(appId, merged);
    },
    autoStart: T.autoStart,
    autoStartIfOpen: T.autoStartIfOpen,
    next: T.next,
    prev: T.prev,
    skip: T.skip,
    skipApp: T.skipApp,
    close: T.close,
    status: T.status,
    progress: T.progress,
    isComplete: T.isComplete,
    isSuppressed: T.isSuppressed,
    availability: T.availability,
    access: T.access,
    launchApp: T.launchApp,
    launchTour: T.launchTour,
    suggest: T.suggest,
    reset: T.reset,
    current: T.current,
    definitionIds: T.definitionIds,
  };

  if (typeof window.__GBTourBoot === "function") window.__GBTourBoot(api);
  else window.GBTour = api;
})(window);
