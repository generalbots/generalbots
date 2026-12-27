"use strict";

/* #4743 — shared review copy/formatting helpers split from fraud-review.js. */
(function (window) {
  var CONSEQUENCES = {
    approve: "Releases the transaction; it leaves the review queue.",
    block: "Blocks the transaction and keeps it in the queue for audit.",
    dismiss: "Closes the review as a false positive and records the reason."
  };

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function isReadOnly() {
    if (window.__GB_READ_ONLY__ === true) return true;
    var user = window.gbCurrentUser || {};
    var role = String(user.role || user.user_role || "").toLowerCase();
    return role === "viewer" || role === "read_only" || role === "readonly" || role === "guest";
  }

  function decisionLabel(decision) {
    if (decision === "approve") return t("fraud-review-state-approved", "Approved");
    if (decision === "block") return t("fraud-review-state-blocked", "Blocked");
    if (decision === "dismiss") return t("fraud-review-state-dismissed", "Dismissed");
    return t("fraud-review-state-pending", "Pending review");
  }

  function riskLabel(event) {
    if (event.risk_score == null || event.risk_score === "") {
      return t("fraud-evidence-unavailable", "Unavailable");
    }
    return String(event.risk_score);
  }

  function ageLabel(dateStr) {
    if (!dateStr) return t("fraud-evidence-unavailable", "Unavailable");
    var date = new Date(dateStr);
    if (isNaN(date.getTime())) return String(dateStr);
    var minutes = Math.max(0, Math.floor((Date.now() - date.getTime()) / 60000));
    if (minutes < 60) return t("fraud-age-minutes", "{count} min", { count: String(minutes) });
    var hours = Math.floor(minutes / 60);
    if (hours < 24) return t("fraud-age-hours", "{count} h", { count: String(hours) });
    return t("fraud-age-days", "{count} d", { count: String(Math.floor(hours / 24)) });
  }

  window.GBFraudReviewUtils = {
    CONSEQUENCES: CONSEQUENCES,
    t: t,
    esc: esc,
    isReadOnly: isReadOnly,
    decisionLabel: decisionLabel,
    riskLabel: riskLabel,
    ageLabel: ageLabel
  };
})(window);
