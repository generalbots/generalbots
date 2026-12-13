"use strict";
/* #3605 — public facade and start for the desktop activity view. */
(function (window) {
  var A = window.GBActivity = window.GBActivity || {};

  window.GBDesktopActivity = {
    open: A.open,
    close: A.close,
    toggle: A.toggle,
    refresh: A.refresh,
    list: function () { return A.state.jobs.slice(); },
    // Exposed for the offline regression (no DOM, no server) — the panel
    // itself uses the same helpers.
    _test: {
      adapters: A.ADAPTERS,
      normalize: function (adapterId, raw) {
        var adapter = A.ADAPTERS.filter(function (item) { return item.id === adapterId; })[0];
        return adapter ? adapter.map(raw) : null;
      },
      mergeResults: A.mergeResults,
      filterJobs: A.filterJobs,
      cancelOutcome: A.cancelOutcome,
      activeStatus: A.activeStatus,
      closeNote: A.closeNote,
      dedupe: A.dedupe
    }
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", A.start);
  } else {
    A.start();
  }
})(window);
