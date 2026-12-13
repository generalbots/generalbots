(function () {
  "use strict";
  var _I = window.__GBSharedInternal || {};
  var escapeHtml = _I.escapeHtml;
  var storeGet = _I.storeGet;
  var copyText = _I.copyText;
  var printHtml = _I.printHtml;
  var format = _I.format;
  var token = _I.token;
  var isAuthenticated = _I.isAuthenticated;
  var headers = _I.headers;
  var isDesktop = _I.isDesktop;
  var download = _I.download;
  var saveBlob = _I.saveBlob;

  _I = window.__GBSharedInternal = window.__GBSharedInternal || {};
  ["escapeHtml","storeGet","copyText","printHtml","format","read","runtimeToken","token","isAuthenticated","headers","isDesktop","tauriInvoke","absoluteUrl","notify","anchorDownload","reportSaved","download","saveBlob"].forEach(function (k) {
    if (_I[k] == null) {
      try { if (typeof eval(k) !== "undefined") _I[k] = eval(k); } catch (_e) { window.gbLogError ? gbLogError(_e, "js") : console.error("js", _e); }
    }
  });
  escapeHtml = escapeHtml || _I.escapeHtml;
  storeGet = storeGet || _I.storeGet;
  copyText = copyText || _I.copyText;
  printHtml = printHtml || _I.printHtml;
  format = format || _I.format;
  token = token || _I.token;
  isAuthenticated = isAuthenticated || _I.isAuthenticated;
  headers = headers || _I.headers;
  isDesktop = isDesktop || _I.isDesktop;
  download = download || _I.download;
  saveBlob = saveBlob || _I.saveBlob;

  function suiteLocale() {
    try {
      return (window.i18n && typeof window.i18n.getLocale === "function" && window.i18n.getLocale()) ||
        localStorage.getItem("gb-locale") ||
        navigator.language ||
        "en";
    } catch (e) {
      return "en";
    }
  }

  function toDate(value) {
    if (window.GBDateTime && typeof window.GBDateTime.toDate === "function") {
      return window.GBDateTime.toDate(value);
    }
    if (typeof value === "string" && /^\d{4}-\d{2}-\d{2}$/.test(value.trim())) {
      var parts = value.trim().split("-");
      return new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]), 12, 0, 0, 0);
    }
    return value instanceof Date ? value : new Date(value);
  }

  function resolveLocale(opts) {
    if (opts && opts.locale) return opts.locale;
    return suiteLocale();
  }

  function intlDateTime(value, opts, kind) {
    var date = toDate(value);
    if (!date || isNaN(date.getTime())) return "";
    var o = opts ? Object.assign({}, opts) : {};
    var loc = o.locale;
    delete o.locale;
    var hasOpts = Object.keys(o).length > 0;
    if (!hasOpts && !loc) {
      if (window.GBDateTime) {
        if (kind === "time") return window.GBDateTime.formatTime(date);
        if (kind === "datetime") return window.GBDateTime.formatDateTime(date);
        return window.GBDateTime.formatDate(date);
      }
      if (kind === "time") o = { hour: "2-digit", minute: "2-digit" };
      else if (kind === "datetime") o = { year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit" };
      else o = { year: "numeric", month: "2-digit", day: "2-digit" };
    } else if (!hasOpts) {
      if (kind === "time") o = { hour: "2-digit", minute: "2-digit" };
      else if (kind === "datetime") o = { year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit" };
      else o = { year: "numeric", month: "2-digit", day: "2-digit" };
    }
    try {
      return new Intl.DateTimeFormat(loc || suiteLocale(), o).format(date);
    } catch (e) {
      if (kind === "time") return date.toTimeString().slice(0, 5);
      if (kind === "datetime") return date.toDateString() + " " + date.toTimeString().slice(0, 5);
      return date.toDateString();
    }
  }

  function gbFormatDate(value, opts) {
    return intlDateTime(value, opts, "date");
  }

  function gbFormatTime(value, opts) {
    return intlDateTime(value, opts, "time");
  }

  function gbFormatDateTime(value, opts) {
    if (opts && Object.keys(opts).length > 0) return intlDateTime(value, opts, "datetime");
    var date = toDate(value);
    if (!date || isNaN(date.getTime())) return "";
    if (window.GBDateTime) return window.GBDateTime.formatDateTime(date);
    return intlDateTime(value, opts, "datetime");
  }

  function gbFormatNumber(value, opts, locale) {
    var n = typeof value === "number" ? value : Number(value);
    if (!isFinite(n)) return String(value == null ? "" : value);
    var loc = locale || (opts && opts.locale) || suiteLocale();
    var o = opts ? Object.assign({}, opts) : {};
    delete o.locale;
    try {
      return new Intl.NumberFormat(loc, o).format(n);
    } catch (e) {
      return String(n);
    }
  }

  function gbFormatCurrency(value, currency, locale) {
    var n = typeof value === "number" ? value : Number(value);
    if (!isFinite(n)) n = 0;
    var loc = locale || suiteLocale();
    var cur = currency || "USD";
    try {
      return new Intl.NumberFormat(loc, { style: "currency", currency: cur }).format(n);
    } catch (e) {
      return String(n);
    }
  }

  var _F = window.__GBSharedInternal = window.__GBSharedInternal || {};
  ["suiteLocale","toDate","resolveLocale","intlDateTime","gbFormatDate","gbFormatTime","gbFormatDateTime","gbFormatNumber","gbFormatCurrency"].forEach(function (k) {
    try { if (typeof eval(k) !== "undefined") _F[k] = eval(k); } catch (_e) {   }
  });

  function gbDebugEnabled() {
    try {
      var v = localStorage.getItem("gb-debug");
      if (v == null) v = localStorage.getItem("GB_DEBUG");
      return v === "1" || v === "true" || v === "on" || v === "yes";
    } catch (e) {
      return false;
    }
  }
  var gbLog = {
    debug: function () {
      if (!gbDebugEnabled()) return;
      if (console && console.debug) return console.debug.apply(console, arguments);
      if (console && console.log) return console.log.apply(console, arguments);
    },
    info: function () {
      if (console && console.info) return console.info.apply(console, arguments);
      if (console && console.log) return console.log.apply(console, arguments);
    },
    warn: function () {
      if (console && console.warn) return console.warn.apply(console, arguments);
    },
    error: function () {
      if (console && console.error) return console.error.apply(console, arguments);
    },
    isDebugEnabled: gbDebugEnabled,
  };

  var reportedAt = {};
  var REPORT_WINDOW_MS = 30000;

  function gbLogError(error, context) {
    var where = context || "unknown";
    var message = error && error.message ? error.message : String(error);
    var now = Date.now();
    var repeated = false;
    try {
      repeated = reportedAt[where] && now - reportedAt[where] < REPORT_WINDOW_MS;
      reportedAt[where] = now;
    } catch (e) {
      repeated = false;
    }
    if (!repeated) gbLog.error("[gb] " + where + ": " + message, error);
    try {
      if (window.ErrorReporter && window.ErrorReporter.report) {
        window.ErrorReporter.report(
          error instanceof Error ? error : new Error(message),
          { context: where, repeated: repeated }
        );
      }
    } catch (e) {
      gbLog.debug("gbLogError: reporter unavailable", e);
    }
    return error;
  }

  var html = { escape: escapeHtml };
  var auth = { token: token, isAuthenticated: isAuthenticated, headers: headers };
  var downloadKit = { download: download, saveBlob: saveBlob, isDesktop: isDesktop };

  window.GBHtml = window.GBHtml || html;
  window.GBShared = {
    html: html,
    auth: auth,
    download: download,
    saveBlob: saveBlob,
    storeGet: storeGet,
    log: gbLog,
  };
  window.gbLog = gbLog;
  window.gbLogError = window.gbLogError || gbLogError;
  window.gbStoreGet = storeGet;
  window.gbCopyText = copyText;
  window.gbFormat = format;
  window.gbFormatDate = gbFormatDate;
  window.gbFormatTime = gbFormatTime;
  window.gbFormatDateTime = gbFormatDateTime;
  window.gbFormatNumber = gbFormatNumber;
  window.gbFormatCurrency = gbFormatCurrency;
  window.gbPrintHtml = printHtml;
  window.GBShared.copyText = copyText;
  window.GBShared.format = format;
  window.GBShared.printHtml = printHtml;
  window.GBShared.formatDate = gbFormatDate;
  window.GBShared.formatTime = gbFormatTime;
  window.GBShared.formatDateTime = gbFormatDateTime;
  window.GBShared.formatNumber = gbFormatNumber;
  window.GBShared.formatCurrency = gbFormatCurrency;
  window.GBDownload = window.GBDownload || downloadKit;
  window.GBAuth = Object.assign(window.GBAuth || {}, auth);
  if (typeof window.escapeHtml !== "function") window.escapeHtml = escapeHtml;
})();
