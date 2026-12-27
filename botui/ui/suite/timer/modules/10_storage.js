"use strict";

// The desktop identity marker includes the workspace, branch and user. Bind a
// window to its opening scope so a delayed tick cannot write after a switch.
(function (window) {
  window.GBTimerStorage = function (t) {
    function report(error, status) {
      var hint = document.getElementById("timerLocalHint");
      var full = error.name === "QuotaExceededError";
      var key = full ? "error-storage-full" : "error-storage-unavailable";
      var message = t(key, full ? "Storage quota exceeded." : "Storage service is unavailable.");
      if (status) status(message);
      if (hint) {
        hint.setAttribute("data-i18n", key);
        hint.textContent = message;
      }
    }
    function identity() {
      return localStorage.getItem("gb-local-identity") || "";
    }
    var scope;
    try { scope = identity(); } catch (error) { report(error); }

    function scoped(key) {
      if (scope === undefined || scope !== identity()) throw new Error("Timer scope unavailable");
      // Standalone Timer keeps its existing local keys. Never import these
      // into an authenticated account without evidence of ownership.
      return scope ? key + ":" + encodeURIComponent(scope) : key;
    }
    function read(key) {
      try { return localStorage.getItem(scoped(key)); }
      catch (error) { report(error); return undefined; }
    }
    function write(key, value, status) {
      try { localStorage.setItem(scoped(key), value); return true; }
      catch (error) { report(error, status); return false; }
    }
    function routines(key) {
      var raw = read(key);
      // An empty list means the user removed the defaults. Only a missing
      // key in a fresh scope gets the deterministic starter set.
      if (raw !== null || !scope) return raw;
      var defaults = [
        { id: "focus-25", name: t("timer-mode-focus", "Focus"), totalSeconds: 1500 },
        { id: "break-5", name: t("timer-mode-short-break", "Short Break"), totalSeconds: 300 },
        { id: "test-1", name: t("timer-quick-test", "Quick test"), totalSeconds: 60 }
      ];
      raw = JSON.stringify(defaults);
      write(key, raw);
      return raw;
    }
    function notificationsEnabled() {
      var denied = typeof Notification !== "undefined" && Notification.permission === "denied";
      var warning = document.getElementById("timerNotificationsDenied");
      if (warning) warning.hidden = !denied;
      if (typeof Notification === "undefined" || Notification.permission === "default" || denied) return false;
      try {
        if (scope !== identity()) return false;
        if (typeof window.gbDesktopNotificationsEnabled === "function") {
          return window.gbDesktopNotificationsEnabled();
        }
        return localStorage.getItem("gb-desktop-notifications") !== "false";
      } catch (error) { report(error); return false; }
    }
    return { read: read, write: write, routines: routines, notificationsEnabled: notificationsEnabled };
  };
})(window);
