"use strict";

/* #4841 — server transport, time preview and worker wiring for scheduled
 * workbook reports. Kept out of 57_reporting_schedule.js so the form module
 * stays inside the project file-size limit. */
(function () {
  var C = window.SheetReportingCore;
  var t = C.t;
  var LIST_ENDPOINT = "/api/sheet/report-schedules";
  var reportClient = null;
  var reportClientInit = null;

  function cookieTransport() {
    var session = window.GBSession;
    if (session && typeof session.fetchCookie === "function") {
      return session.fetchCookie.bind(session);
    }
    var security = window.GBSecurity;
    if (security && typeof security.fetchCookie === "function") {
      return security.fetchCookie.bind(security);
    }
    return null;
  }

  function requestJson(endpoint, options) {
    var transport = cookieTransport();
    if (!transport) return Promise.reject(new Error(t("sheet-rpt-sched-load-failed",
      "Could not reach the server.")));
    var init = Object.assign({ credentials: "same-origin" }, options || {});
    init.headers = Object.assign({ Accept: "application/json" }, init.headers || {});
    if (init.body != null && typeof init.body !== "string") {
      init.body = JSON.stringify(init.body);
    }
    if (init.body != null) {
      init.headers["Content-Type"] = init.headers["Content-Type"] || "application/json";
    }
    return Promise.resolve(transport(endpoint, init)).then(function (response) {
      if (!response) throw new Error("network unavailable");
      var parse = typeof response.json === "function"
        ? Promise.resolve(response.json()).catch(function () { return {}; })
        : Promise.resolve({});
      return parse.then(function (body) {
        var payload = body && typeof body === "object" ? body : {};
        if (response.ok === false) {
          var error = new Error(payload.error || ("HTTP " + response.status));
          error.code = payload.code;
          error.status = response.status;
          throw error;
        }
        return payload;
      });
    });
  }

  function normalizePolicy(raw) {
    var item = raw && raw.schedule ? raw.schedule : (raw || {});
    var recipients = item.recipients;
    var recipientList = item.recipientList;
    if (!recipientList && Array.isArray(recipients)) recipientList = recipients.join(", ");
    return {
      id: String(item.id || ""),
      name: String(item.name || "").trim(),
      sourceRange: String(item.sourceRange || item.source_range || item.range || "").trim().toUpperCase(),
      format: String(item.format || "PDF").trim().toUpperCase(),
      frequency: String(item.frequency || "daily").trim().toLowerCase(),
      dayOfWeek: item.dayOfWeek != null ? Number(item.dayOfWeek)
        : (item.day_of_week != null ? Number(item.day_of_week) : 1),
      dayOfMonth: item.dayOfMonth != null ? Number(item.dayOfMonth)
        : (item.day_of_month != null ? Number(item.day_of_month) : 1),
      timeOfDay: String(item.timeOfDay || item.time_of_day || item.time || "09:00"),
      timezone: String(item.timezone || item.timeZone || "UTC"),
      recipientList: String(recipientList || "").trim(),
      enabled: item.enabled !== false,
      ownerId: String(item.ownerId || item.owner_id || "").trim(),
      createdBy: String(item.createdBy || item.created_by || item.ownerId || "").trim(),
      acl: item.acl && typeof item.acl === "object" ? item.acl : {},
      skippedPolicy: String(item.skippedPolicy || item.skipped_policy || "skip"),
      repeatedPolicy: String(item.repeatedPolicy || item.repeated_policy || "first"),
      nextRunMs: item.nextRunMs != null ? Number(item.nextRunMs)
        : (item.next_run_ms != null ? Number(item.next_run_ms) : null),
      nextRunAt: String(item.nextRunAt || item.next_run_at || ""),
      nextRunLocal: String(item.nextRunLocal || item.next_run_local || ""),
      lastRunStatus: String(item.lastRunStatus || item.last_run_status || ""),
    };
  }

  function loadPolicies(sheetId) {
    var sheet = String(sheetId || C.sheetId() || "current");
    return requestJson(LIST_ENDPOINT + "?id=" + encodeURIComponent(sheet), { method: "GET" })
      .then(function (body) {
        var list = Array.isArray(body) ? body
          : (body && Array.isArray(body.schedules) ? body.schedules : []);
        return list.map(normalizePolicy);
      });
  }

  function savePolicy(policy) {
    var payload = {
      id: policy.id || undefined,
      sheet_id: C.sheetId(),
      name: policy.name,
      source_range: policy.sourceRange,
      format: policy.format,
      frequency: policy.frequency,
      time_of_day: policy.timeOfDay,
      day_of_week: policy.dayOfWeek,
      day_of_month: policy.dayOfMonth,
      timezone: policy.timezone,
      recipients: policy.recipientList,
      enabled: Boolean(policy.enabled),
      skipped_policy: policy.skippedPolicy,
      repeated_policy: policy.repeatedPolicy,
      owner_id: policy.ownerId,
    };
    return requestJson(LIST_ENDPOINT, { method: "POST", body: payload }).then(function (body) {
      return { ok: true, policy: normalizePolicy(body) };
    }).catch(function (error) {
      return { ok: false, error: error && error.message ? error.message : "request failed",
        code: error && error.code ? error.code : null };
    });
  }

  function deletePolicy(id) {
    var payload = { id: id, sheet_id: C.sheetId() };
    return requestJson(LIST_ENDPOINT, { method: "DELETE", body: payload }).then(function () {
      return { ok: true };
    }).catch(function (error) {
      return { ok: false, error: error && error.message ? error.message : "request failed",
        code: error && error.code ? error.code : null };
    });
  }

  function tick(sheetId, nowMs) {
    var payload = {};
    if (sheetId) payload.sheet_id = sheetId;
    if (typeof nowMs === "number" && isFinite(nowMs)) payload.now_ms = nowMs;
    return requestJson(LIST_ENDPOINT + "/tick", { method: "POST", body: payload });
  }

  function timezoneList() {
    try {
      if (typeof Intl !== "undefined" && typeof Intl.supportedValuesOf === "function") {
        var zones = Intl.supportedValuesOf("timeZone");
        if (Array.isArray(zones) && zones.length) return zones;
      }
    } catch (error) { /* fall back to common zones */ }
    return [
      "UTC", "America/Sao_Paulo", "America/New_York", "America/Chicago",
      "America/Denver", "America/Los_Angeles", "Europe/London", "Europe/Paris",
      "Europe/Berlin", "Europe/Lisbon", "Asia/Tokyo", "Asia/Singapore",
      "Asia/Kolkata", "Australia/Sydney",
    ];
  }

  function browserTimezone() {
    try {
      if (typeof Intl !== "undefined" && Intl.DateTimeFormat) {
        var zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
        if (zone) return zone;
      }
    } catch (error) { /* default below */ }
    return "UTC";
  }

  function ensureReportClient() {
    if (reportClient) return reportClient;
    var factory = window.GBSheetReportClient;
    if (!factory || typeof factory.createWorker !== "function") return null;
    var workerUrl = window.GBSheetReportWorkerUrl || "/suite/sheet/js/sheet-report-worker.js";
    try {
      reportClient = factory.createWorker({ workerUrl: workerUrl, revision: 1 });
      var wasmUrl = window.GB_SHEET_REPORT_WASM_URL || "/suite/sheet/js/sheet-report.wasm";
      reportClientInit = reportClient.init(wasmUrl);
    } catch (error) {
      reportClient = null;
    }
    return reportClient;
  }

  function previewOccurrence(policy, nowMs, onDone) {
    var now = typeof nowMs === "number" ? nowMs : Date.now();
    var rules = window.GBSheetReportRules;
    var sync = rules && typeof rules.previewOccurrence === "function"
      ? rules.previewOccurrence(policy || {}, now)
      : { ok: false, error: "worker-unavailable" };
    if (typeof onDone === "function") {
      var client = ensureReportClient();
      if (client) {
        client.preview(policy || {}, now, 1, onDone);
      } else {
        onDone({ outcome: sync, source: "fallback", executed: false });
      }
    } else {
      ensureReportClient();
    }
    return sync;
  }

  if (window.GBSheetReportRules && typeof window.preview_report_occurrence !== "function") {
    window.preview_report_occurrence = function (policy, nowMs) {
      return window.GBSheetReportRules.previewOccurrence(policy || {}, nowMs);
    };
  }

  window.SheetReportingScheduleServer = {
    LIST_ENDPOINT: LIST_ENDPOINT,
    hasTransport: function () { return Boolean(cookieTransport()); },
    normalizePolicy: normalizePolicy,
    loadPolicies: loadPolicies,
    savePolicy: savePolicy,
    deletePolicy: deletePolicy,
    tick: tick,
    timezoneList: timezoneList,
    browserTimezone: browserTimezone,
    ensureReportClient: ensureReportClient,
    previewOccurrence: previewOccurrence,
    reportClient: function () { return ensureReportClient(); },
    reportClientInit: function () { return reportClientInit; },
  };
})();
