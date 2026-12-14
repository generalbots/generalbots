"use strict";
/*
 * #3605 — data for the desktop activity view.
 *
 * The panel never starts a job and never invents an id: every row is an
 * existing job returned by an endpoint that scopes the row to the caller's
 * branch/owner. Actions only address the same id, so a row cannot create a
 * duplicate job or reach another account's job.
 */
(function (window) {
  var A = window.GBActivity = window.GBActivity || {};

  A.FILTER_KEY = "gb-activity-filter";
  A.POLL_MS = 15000;
  A.BADGE_MS = 60000;
  A.PANEL_ID = "gb-activity-panel";
  A.state = {
    jobs: [],
    filter: "all",
    loading: false,
    error: "",
    opened: false,
    timer: null
  };

  A.T = function (key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  };

  A.esc = function (s) {
    return String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  };

  A.num = function (value) {
    var parsed = Number(value);
    return isFinite(parsed) && parsed > 0 ? parsed : 0;
  };

  A.norm = function (value) {
    return String(value == null ? "" : value).trim().toLowerCase();
  };

  A.activeStatus = function (status) {
    return status === "queued" || status === "running" || status === "scheduled" ||
      status === "paused" || status === "pending" || status === "cancelling";
  };

  A.failedStatus = function (status) {
    return status === "failed" || status === "dead_letter" || status === "reauth";
  };

  A.activeJob = function (item) {
    return A.activeStatus(item.status) || item.cancelRequested;
  };

  A.action = function (id, url, extra) {
    return Object.assign({ id: id, method: "POST", url: url, body: {} }, extra || {});
  };

  A.job = function (source, id, fields) {
    if (id == null || id === "") return null;
    var status = A.norm(fields.status) || "unknown";
    var actions = (fields.actions || []).slice();
    if (fields.app && !actions.some(function (a) { return a.id === "open"; })) {
      actions = actions.concat([A.action("open")]);
    }
    return {
      key: source + ":" + String(id),
      source: source,
      id: String(id),
      app: fields.app || null,
      title: fields.title || A.T("activity-untitled", "Background work"),
      status: status,
      stage: fields.stage || A.T("activity-stage-" + status, status),
      updatedAt: fields.updatedAt || "",
      progress: fields.progress || { known: false, percent: null, label: "" },
      close: fields.close || "background",
      actions: actions,
      cancelRequested: false
    };
  };

  function mapTransfer(raw) {
    var status = A.norm(raw.status);
    var direction = A.norm(raw.direction) === "import" ? "import" : "export";
    var total = A.num(raw.total_items);
    var done = A.num(raw.processed_items);
    var percent = total > 0 ? Math.min(100, Math.round(done * 100 / total)) : null;
    var base = "/api/external-drives/transfers/" + encodeURIComponent(raw.job_id);
    var actions = [];
    if (status === "paused") actions.push(A.action("resume", base + "/resume"));
    else if (A.activeStatus(status) && status !== "scheduled") actions.push(A.action("cancel", base + "/cancel"));
    if (A.failedStatus(status) || raw.dead_letter) actions.push(A.action("retry", base + "/retry"));
    return A.job("transfers", raw.job_id, {
      app: "integrations",
      title: (direction === "import" ? A.T("activity-direction-import", "Import") : A.T("activity-direction-export", "Export")) +
        (raw.source ? " · " + raw.source : ""),
      status: status,
      updatedAt: raw.updated_at || raw.last_run_at || raw.created_at || "",
      progress: {
        known: percent !== null,
        percent: percent,
        label: percent !== null
          ? A.T("activity-progress-items", "{done} of {total}", { done: done, total: total })
          : ""
      },
      close: "background",
      actions: actions
    });
  }

  function mapAutomation(raw) {
    var status = A.norm(raw.status);
    var actions = [];
    if (A.activeStatus(status) && status !== "scheduled") {
      actions.push(A.action("cancel", "/api/automations/runs/" + encodeURIComponent(raw.id) + "/cancel"));
    }
    return A.job("automations", raw.id, {
      app: "automations",
      title: raw.result_summary || A.T("activity-automation-run", "Automation run"),
      status: status,
      updatedAt: raw.finished_at || raw.started_at || raw.created_at || "",
      close: "background",
      actions: actions
    });
  }

  function mapTranslation(raw) {
    var run = A.norm(raw.run_state || raw.state || "");
    var status = run || A.norm(raw.status) || "draft";
    var actions = [];
    if (run === "queued" || run === "running") {
      actions.push(A.action("cancel", "/api/translation/jobs/" + encodeURIComponent(raw.id) + "/cancel"));
    }
    if (run === "failed") {
      actions.push(A.action("retry", "/api/translation/jobs/" + encodeURIComponent(raw.id) + "/translate"));
    }
    return A.job("translation", raw.id, {
      app: "translation",
      title: raw.title || A.T("activity-translation-job", "Translation"),
      status: status,
      updatedAt: raw.updated_at || raw.created_at || "",
      progress: run ? { known: false, percent: null, label: "" } : { known: true, percent: 100, label: "" },
      close: "background",
      actions: actions
    });
  }

  function mapMigration(raw) {
    var event = A.norm(raw.event) || "dry-run";
    var totals = raw.totals || {};
    var total = A.num(totals.total);
    var done = A.num(totals.imported) + A.num(totals.skipped) + A.num(totals.failed);
    var percent = total > 0 ? Math.min(100, Math.round(done * 100 / total)) : null;
    return A.job("migration", raw.import_id, {
      app: "migration",
      title: raw.bot_name || A.T("activity-migration-import", "Import"),
      status: event === "applied" ? "completed" : "running",
      stage: event === "applied" ? A.T("activity-stage-applied", "Imported") : A.T("activity-stage-dry-run", "Dry run"),
      updatedAt: raw.recorded_at || "",
      progress: {
        known: percent !== null,
        percent: percent,
        label: percent !== null
          ? A.T("activity-progress-items", "{done} of {total}", { done: done, total: total })
          : ""
      },
      close: "stops",
      actions: []
    });
  }

  function mapVision(raw) {
    var status = A.norm(raw.status);
    return A.job("vision", raw.id, {
      app: "vision",
      title: raw.file_name || A.T("activity-vision-job", "Document analysis"),
      status: status,
      updatedAt: raw.created_at || raw.updated_at || "",
      progress: raw.page_count
        ? { known: false, percent: null, label: A.T("activity-progress-pages", "{count} pages", { count: raw.page_count }) }
        : { known: false, percent: null, label: "" },
      close: "server-restart",
      actions: []
    });
  }

  function mapEtl(raw) {
    var status = A.norm(raw.status);
    if (status === "success") status = "completed";
    var actions = [];
    if (A.failedStatus(status) || status === "completed" || status === "pending") {
      actions.push(A.action("retry", "/api/integrations/etl/" + encodeURIComponent(raw.id) + "/run"));
    }
    return A.job("connectors", raw.id, {
      app: "integrations",
      title: raw.name || A.T("activity-connector-job", "Connector import"),
      status: status,
      updatedAt: raw.last_run || "",
      close: "background",
      actions: actions
    });
  }

  A.ADAPTERS = [
    {
      id: "transfers",
      labelKey: "activity-source-transfers",
      label: "Imports & exports",
      url: "/api/external-drives/transfers?limit=20",
      items: function (data) { return data.transfers || []; },
      map: mapTransfer,
      close: "background"
    },
    {
      id: "automations",
      labelKey: "activity-source-automations",
      label: "Automations",
      url: "/api/automations/runs",
      items: function (data) { return data.runs || []; },
      map: mapAutomation,
      close: "background"
    },
    {
      id: "translation",
      labelKey: "activity-source-translation",
      label: "Translation",
      url: "/api/translation/jobs?limit=20",
      items: function (data) { return data.drafts || []; },
      map: mapTranslation,
      close: "background"
    },
    {
      id: "migration",
      labelKey: "activity-source-migration",
      label: "Migration",
      url: "/api/migration/imports",
      items: function (data) { return data.imports || []; },
      map: mapMigration,
      close: "stops"
    },
    {
      id: "vision",
      labelKey: "activity-source-vision",
      label: "Document analysis",
      url: "/api/vision/layout/jobs",
      items: function (data) { return data.items || []; },
      map: mapVision,
      close: "server-restart"
    },
    {
      id: "connectors",
      labelKey: "activity-source-connectors",
      label: "Connectors",
      url: "/api/integrations/etl",
      items: function (data) { return data.jobs || []; },
      map: mapEtl,
      close: "background"
    }
  ];

  A.dedupe = function (list) {
    var seen = {};
    return list.filter(function (item) {
      if (!item || seen[item.key]) return false;
      seen[item.key] = true;
      return true;
    });
  };

  A.mergeResults = function (previous, results) {
    var next = [];
    results.forEach(function (result) {
      if (result.jobs === null) {
        var denied = result.error && (result.error.status === 401 || result.error.status === 403);
        if (!denied) {
          next = next.concat(previous.filter(function (item) { return item.source === result.source; }));
        }
        return;
      }
      result.jobs.forEach(function (item) {
        var old = previous.filter(function (prev) { return prev.key === item.key; })[0];
        if (old && old.cancelRequested && item.status !== "cancelled") {
          item.cancelRequested = true;
        }
        next.push(item);
      });
    });
    return A.dedupe(next).sort(function (a, b) {
      var aActive = A.activeJob(a) ? 0 : 1;
      var bActive = A.activeJob(b) ? 0 : 1;
      if (aActive !== bActive) return aActive - bActive;
      return String(b.updatedAt).localeCompare(String(a.updatedAt));
    });
  };

  A.filterJobs = function (jobs, filter) {
    return filter === "all" ? jobs.slice() : jobs.filter(function (item) { return item.source === filter; });
  };

  A.closeNote = function (item) {
    if (item.close === "stops") {
      return A.T("activity-close-stops", "Stops if you close this window. Open the app to start it again.");
    }
    if (item.close === "server-restart") {
      return A.T("activity-close-server", "Runs on the server; a restart drops it and it must be started again.");
    }
    return A.T("activity-close-background", "Keeps running if you close this window.");
  };

  A.sourceLabel = function (id) {
    var adapter = A.ADAPTERS.filter(function (a) { return a.id === id; })[0];
    return adapter ? A.T(adapter.labelKey, adapter.label) : id;
  };

  A.timeText = function (value) {
    try {
      if (window.gbFormatDateTime) return window.gbFormatDateTime(new Date(value));
      return new Date(value).toLocaleString();
    } catch (e) { return value; }
  };

  A.cancelOutcome = function (payload) {
    if (!payload) return "requested";
    if (payload.cancelled === true) return "confirmed";
    if (payload.status === "cancelled") return "confirmed";
    if (payload.job && A.norm(payload.job.state) === "cancelled") return "confirmed";
    return "requested";
  };
})(window);
