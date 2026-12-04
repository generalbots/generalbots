(function (global) {
  "use strict";

  if (!global || global.__GBOfficePerfLoaded === true) return;
  global.__GBOfficePerfLoaded = true;

  var MAX_AGE_MS = 5 * 60 * 1000;
  var NO_LABEL = "unknown";

  var perf = (typeof global.performance !== "undefined" && global.performance)
    ? global.performance : null;
  var canMark = !!(perf && typeof perf.mark === "function");
  var canMeasure = !!(perf && typeof perf.measure === "function");
  var canEntries = !!(perf && typeof perf.getEntriesByName === "function");
  var canClear = !!(perf && typeof perf.clearMeasures === "function");

  var cycles = Object.create(null);
  var measureSeq = 0;

  function hasOwn(object, key) {
    return Object.prototype.hasOwnProperty.call(object, key);
  }

  var KNOWN_APPS = ("settings about vibe crm campaigns events approvals analytics attendant lists " +
    "templates tasks automations chat terminal preview memory drive editor designer browser canvas " +
    "database desktop player mail meet docs slides paper plan goals project calendar billing products " +
    "research people tickets social compliance tax video jukebox vision fraud integrations plugins hr " +
    "banking pos retail handoff kyc clock clock-widget timeclock o365 learn minutes sheet calculator " +
    "notepad store concierge notes photos timer weather recycle workspace monitoring").split(" ");
  function label(value, maxLength) {
    if (typeof value !== "string" && typeof value !== "number") return NO_LABEL;
    var lower = String(value).trim().toLowerCase();
    if (KNOWN_APPS.indexOf(lower) !== -1) return lower.slice(0, maxLength || 32);
    return NO_LABEL;
  }
  var KNOWN_FORMATS = ("pdf docx xlsx pptx odt ods odp csv html md txt json doc xls ppt rtf epub").split(" ");
  function formatLabel(value) {
    if (typeof value !== "string") return NO_LABEL;
    var lower = value.trim().toLowerCase().replace(/^\./, "");
    return KNOWN_FORMATS.indexOf(lower) !== -1 ? lower : NO_LABEL;
  }

  function sweep(now) {
    for (var key in cycles) {
      if (hasOwn(cycles, key) && now - cycles[key].updatedAt > MAX_AGE_MS) {
        delete cycles[key];
      }
    }
  }

  function cycleFor(appId, now) {
    var key = label(appId, 32);
    sweep(now);
    var cycle = cycles[key];
    if (!cycle) {
      cycle = { updatedAt: now, marks: Object.create(null) };
      cycles[key] = cycle;
    }
    cycle.updatedAt = now;
    return { key: key, cycle: cycle };
  }

  function addMark(appId, stage) {
    if (!canMark) return null;
    var now = Date.now();
    var entry = cycleFor(appId, now);
    if (stage === "open") entry.cycle.marks = Object.create(null);
    var name = "gb.office." + entry.key + "." + stage;
    try {
      perf.mark(name);
    } catch (e) {
      return null;
    }
    entry.cycle.marks[stage] = name;
    if (stage.indexOf("export.") === 0) entry.cycle.marks.export = name;
    return name;
  }

  function duration(startName, endName) {
    if (!startName || !endName || !canMeasure || !canEntries) return null;
    var measureName = startName + "~" + endName + "~" + (measureSeq++);
    try {
      perf.measure(measureName, startName, endName);
      var entries = perf.getEntriesByName(measureName, "measure");
      if (!entries || !entries.length) return null;
      var value = entries[entries.length - 1].duration;
      return typeof value === "number" && isFinite(value) ? value : null;
    } catch (e) {
      return null;
    } finally {
      if (canClear) {
        try { perf.clearMeasures(measureName); } catch (ignored) {   }
      }
    }
  }

  function report() {
    var result = { noPii: true, apps: {} };
    if (!canMeasure || !canEntries) return result;
    sweep(Date.now());
    for (var app in cycles) {
      if (!hasOwn(cycles, app)) continue;
      var marks = cycles[app].marks;
      var open = marks.open || null;
      var first = marks["first-content"] || null;
      var save = marks.save || null;
      var exported = marks.export || null;
      result.apps[app] = {
        openToFirstContent: duration(open, first),
        firstContentToSave: duration(first, save),
        saveToExport: duration(save, exported),
        openToSave: duration(open, save),
        openToExport: duration(open, exported),
        openToSlide: duration(open, marks.slide || null),
        openToRecalc: duration(open, marks.recalc || null)
      };
    }
    return result;
  }

  var api = {
    markOpen: function (appId) { return addMark(appId, "open"); },
    markFirstContent: function (appId) { return addMark(appId, "first-content"); },
    markSave: function (appId) { return addMark(appId, "save"); },
    markSlide: function (appId) { return addMark(appId, "slide"); },
    markRecalc: function (appId) { return addMark(appId, "recalc"); },
    markExport: function (appId, format) {
      return addMark(appId, "export." + formatLabel(format));
    },
    report: report
  };

  if (global.document && typeof global.document.addEventListener === "function") {
    global.document.addEventListener("gb:deep-link", function (event) {
      var detail = event && event.detail;
      if (detail && detail.appId) api.markOpen(detail.appId);
    });
    global.document.addEventListener("gb:office-saved", function (event) {
      var detail = event && event.detail;
      if (detail && detail.appId) api.markSave(detail.appId);
    });
    global.document.addEventListener("gb:office-exported", function (event) {
      var detail = event && event.detail;
      if (detail && detail.appId) api.markExport(detail.appId, detail.format);
    });
    global.document.addEventListener("gb:office-slide", function (event) {
      var detail = event && event.detail;
      if (detail && detail.appId) api.markSlide(detail.appId);
    });
    global.document.addEventListener("gb:office-recalc", function (event) {
      var detail = event && event.detail;
      if (detail && detail.appId) api.markRecalc(detail.appId);
    });
  }

  global.gbPerfSignal = function (appId, stage, format) {
    if (!global.document || typeof global.CustomEvent !== "function") return;
    var names = {
      save: "gb:office-saved", exported: "gb:office-exported",
      export: "gb:office-exported", slide: "gb:office-slide", recalc: "gb:office-recalc"
    };
    var name = names[stage];
    if (!name) return;
    var detail = { appId: label(appId, 32), stage: stage };
    if (stage === "export" || stage === "exported") detail.format = formatLabel(format);
    try {
      global.document.dispatchEvent(new global.CustomEvent(name, { detail: detail }));
    } catch (e) {   }
  };

  global.GBOfficePerf = api;
})(typeof window !== "undefined" ? window : null);
