
(function (app) {
  "use strict";


  const state = {
    currentView: "dashboard",
    objectives: [],
    selectedObjective: null,
    // #3254 — the search box filters the rendered objectives; the value lives
    // here so every render path (sidebar, list table, grid) agrees.
    search: "",
    filters: {
      status: "all",
      owner: "all",
      // "" = every period; the sidebar selector writes `q4-2026` and friends.
      period: "",
      // #3251 — "all" or one of company/department/team/individual; it narrows
      // the objectives request (`objectivesQuery`).
      level: "all",
    },
    objectivesLoaded: false,
    // #3251 — the last `GET /api/goals/alignment/by-level` answer, its id index
    // and the failure flag the by-level view renders.
    hierarchy: null,
    hierarchyIndex: {},
    hierarchyError: "",
  };


  function interpolate(text, params) {
    if (text == null) return text;
    if (!params || typeof params !== "object") return text;
    return Object.keys(params).reduce(function (out, name) {
      const escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
      const value = params[name] == null ? "" : String(params[name]);
      return out.replace(new RegExp("\\{\\s*\\$?\\s*" + escaped + "\\s*\\}", "g"), () => value);
    }, String(text));
  }

  // `params` is forwarded: the catalog stores placeholders such as
  // `{ $count }`, and gbT(key, fallback, params) substitutes them (#3227).
  // Standalone pages can load without gbT; interpolate the fallback too so
  // visible briefing text never keeps raw `{action}` placeholders (#4221).
  function t(key, fallback, params) {
    if (typeof window.gbT === "function") {
      const value = window.gbT(key, fallback, params);
      if (value !== key) return interpolate(value, params);
    }
    return interpolate(fallback, params);
  }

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
    if (!dateString) return t("goals-date-not-set", "Not set");
    try {
      // Keep the raw value: a date-only string ("2026-12-31") must not be
      // turned into a Date first, or it becomes UTC midnight and renders as
      // the previous day west of UTC. gbFormatDate owns that distinction.
      return gbFormatDate(dateString);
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

  // #3254 — every async result goes through the polite status region, so a
  // screen reader hears "Objective created" without sighted feedback.
  function announce(message) {
    const text = humanizeText(message);
    if (!text) return;
    const region = document.getElementById("goals-status");
    if (!region) return;
    region.textContent = "";
    window.setTimeout(function () { region.textContent = text; }, 30);
  }

  function showNotification(message, type) {
    message = humanizeText(message);
    announce(message);
    if (typeof window.showNotification === "function") {
      window.showNotification(message, type);
    } else if (typeof window.GBAlerts !== "undefined") {
      if (type === "success") window.GBAlerts.success("Goals", message);
      else if (type === "error") window.GBAlerts.error("Goals", message);
      else window.GBAlerts.info("Goals", message);
    } else {
      if (window.gbLog && typeof window.gbLog.debug === "function") {
        window.gbLog.debug(`[${type}] ${message}`);
      }
    }
  }

  Object.assign(app, { state, t, escapeHtml, formatDate, humanizeText, announce, showNotification });
})(window.__gbGoals = window.__gbGoals || {});
