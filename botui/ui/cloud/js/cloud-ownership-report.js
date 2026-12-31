/* #4225 — Ownership check report controller for Cloud.
 * Plain <script> module (also CommonJS-exported for offline tests). Keeps
 * keyboard focus on the refresh control, announces the refreshed status in
 * the polite live region and never builds HTML from server strings.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBOwnershipReport = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function t(key, fallback) {
    if (typeof window !== "undefined" && typeof window.gbT === "function") {
      var value = window.gbT(key, fallback);
      if (value && value !== key) return value;
    }
    return fallback;
  }

  function findStatus(root) {
    if (!root || typeof root.querySelector !== "function") return null;
    return root.querySelector("[role='status'][aria-live='polite']") ||
      root.querySelector("#scope-counts");
  }

  function announce(root, message) {
    var status = findStatus(root);
    if (!status) return false;
    status.textContent = message || t("cloud-ownership-refreshed", "Ownership summary updated.");
    return true;
  }

  function setBusy(root, busy) {
    if (!root || typeof root.setAttribute !== "function") return;
    root.setAttribute("aria-busy", busy ? "true" : "false");
  }

  function restoreFocus(button) {
    if (button && typeof button.focus === "function") {
      try { button.focus({ preventScroll: true }); } catch (_) { button.focus(); }
    }
  }

  function initOwnershipReport(doc) {
    var documentRef = doc || (typeof document !== "undefined" ? document : null);
    if (!documentRef || typeof documentRef.querySelector !== "function") return false;
    var report = documentRef.querySelector("[data-cloud-ownership-report]");
    if (!report) return false;
    var button = report.querySelector("button[hx-get]");
    if (button && !button.hasAttribute("aria-controls")) {
      button.setAttribute("aria-controls", "scope-counts");
    }
    var manualRefresh = false;
    function finishFocus() {
      // An automatic load or a delayed response must not steal keyboard focus.
      if (manualRefresh && !report.hidden &&
          (documentRef.activeElement === button || documentRef.activeElement === documentRef.body)) {
        restoreFocus(button);
      }
      manualRefresh = false;
    }
    if (typeof documentRef.addEventListener === "function") {
      documentRef.addEventListener("htmx:beforeRequest", function (event) {
        if (event && event.target === button) {
          manualRefresh = documentRef.activeElement === button;
          setBusy(report, true);
        }
      });
      documentRef.addEventListener("htmx:afterSwap", function (event) {
        var target = event && event.target;
        if (target && (target.id === "scope-counts" || target === report)) {
          setBusy(report, false);
          announce(documentRef.querySelector("#scope-counts") || report);
          finishFocus();
        }
      });
      documentRef.addEventListener("htmx:responseError", function (event) {
        if (event && event.target === button) {
          setBusy(report, false);
          announce(report, t("cloud-ownership-error", "Could not load ownership summary."));
          finishFocus();
        }
      });
    }
    return true;
  }

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", function () { initOwnershipReport(document); }, { once: true });
    } else {
      initOwnershipReport(document);
    }
  }

  return {
    initOwnershipReport: initOwnershipReport,
    announce: announce,
    setBusy: setBusy,
    restoreFocus: restoreFocus
  };
});
