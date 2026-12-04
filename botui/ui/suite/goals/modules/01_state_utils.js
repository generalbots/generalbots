
(function (app) {
  "use strict";


  const state = {
    currentView: "dashboard",
    objectives: [],
    selectedObjective: null,
    filters: {
      status: "all",
      owner: "all",
      period: "current",
    },
  };


  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function formatDate(dateString) {
    if (!dateString) return "Not set";
    try {
      const date = new Date(dateString);
      return gbFormatDate(date);
    } catch {
      return dateString;
    }
  }

  function humanizeText(value) {
    if (value === null || value === undefined) return "";
    if (typeof value === "number" || typeof value === "boolean") return String(value);
    if (Array.isArray(value)) {
      return value.map((entry) => humanizeText(entry)).filter(Boolean).join(", ");
    }
    if (typeof value === "object") {
      return Object.keys(value)
        .filter((key) => value[key] !== null && value[key] !== undefined && value[key] !== "")
        .map((key) => {
          const label = key.replace(/[_-]+/g, " ").replace(/^\w/, (c) => c.toUpperCase());
          return `${label}: ${humanizeText(value[key])}`;
        })
        .join(" \u00b7 ");
    }
    const text = String(value).trim();
    if (text.startsWith("{") || text.startsWith("[")) {
      try {
        return humanizeText(JSON.parse(text));
      } catch {
      }
    }
    return text;
  }

  function showNotification(message, type) {
    message = humanizeText(message);
    if (typeof window.showNotification === "function") {
      window.showNotification(message, type);
    } else if (typeof window.GBAlerts !== "undefined") {
      if (type === "success") window.GBAlerts.success("Goals", message);
      else if (type === "error") window.GBAlerts.error("Goals", message);
      else window.GBAlerts.info("Goals", message);
    } else {
      gbLog.debug(`[${type}] ${message}`);
    }
  }

  Object.assign(app, { state, escapeHtml, formatDate, humanizeText, showNotification });
})(window.__gbGoals = window.__gbGoals || {});
