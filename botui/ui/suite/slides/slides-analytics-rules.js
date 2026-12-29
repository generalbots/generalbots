"use strict";
/*
 * #4853 — browser-side mirror of the shared Rust `summarize_slide_counts`.
 *
 * The Rust function in botslides/src/analytics/counts.rs is the authority and
 * compiles to WASM (botslides-analytics-wasm). This dependency-free script is
 * the worker/native fallback and implements the same deterministic
 * `gb-slide-counts-v1` text protocol over pre-aggregated counts and stable
 * slide IDs only. It never accepts or emits session IDs, event IDs, emails,
 * tokens, actor IDs or IP addresses, and summarizing never records a view.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesAnalyticsRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-slide-counts-v1";
  var PROTOCOL_VERSION = 1;
  var MAX_SLIDES = 1024;
  var MAX_ID_CHARS = 128;
  var MAX_COUNT = 1000000000000;

  function refusal(code) {
    return {
      ok: false, status: "refused", refused: true, code: code, error: code,
      available: false, verified: false, empty: false, disabled: false,
      unavailable: false, opens: null, sessions: null, views: null,
      slideEntries: null, rows: [], perSlide: [], slides: []
    };
  }
  function statusOf(raw) {
    var value = String(raw == null ? "" : raw).trim().toLowerCase();
    if (value === "ready" || value === "ok" || value === "enabled") return "ready";
    if (value === "empty") return "empty";
    if (value === "disabled" || value === "off" || value === "measurement-disabled") return "disabled";
    if (value === "unavailable" || value === "error") return "unavailable";
    return "";
  }
  function isCount(value) {
    return typeof value === "number" && isFinite(value) &&
      Math.floor(value) === value && value >= 0 && value <= MAX_COUNT;
  }
  function pickCount(object, names, fallback) {
    for (var i = 0; i < names.length; i += 1) {
      if (object && object[names[i]] !== undefined && object[names[i]] !== null) {
        return object[names[i]];
      }
    }
    return fallback;
  }
  function escapeField(value) {
    return String(value == null ? "" : value)
      .replace(/%/g, "%25").replace(/\t/g, "%09")
      .replace(/\n/g, "%0A").replace(/\r/g, "%0D");
  }
  function protocolStatus(raw) {
    var value = String(raw == null ? "" : raw).trim();
    if (value === "ready" || value === "ok") return "ready";
    if (value === "empty") return "empty";
    if (value === "disabled" || value === "off") return "disabled";
    if (value === "unavailable" || value === "error") return "unavailable";
    return "";
  }
  function unescapeField(value) {
    return String(value || "").replace(/%(?:0A|0D|09|25)/g, function (match) {
      return { "%0A": "\n", "%0D": "\r", "%09": "\t", "%25": "%" }[match];
    });
  }
  function parseUnsigned(raw) {
    if (!/^\d+$/.test(String(raw == null ? "" : raw))) return null;
    var value = Number(raw);
    return Number.isSafeInteger(value) && value <= MAX_COUNT ? value : null;
  }
  function validId(id) {
    return typeof id === "string" && id.length > 0 && id.length <= MAX_ID_CHARS &&
      !/[\t\r\n\u0000-\u001f\u007f]/.test(id);
  }

  function sanitizeAggregate(input) {
    if (!input || typeof input !== "object" || Array.isArray(input)) {
      throw { code: "malformed-encoding" };
    }
    var rawStatus = input.status;
    if (rawStatus === undefined && input.disabled === true) rawStatus = "disabled";
    if (rawStatus === undefined && input.measurement_enabled === false) rawStatus = "disabled";
    if (rawStatus === undefined && input.unavailable === true) rawStatus = "unavailable";
    if (rawStatus === undefined) rawStatus = "ready";
    var status = statusOf(rawStatus);
    if (!status) throw { code: "malformed-status" };
    var source = Array.isArray(input.slides) ? input.slides :
      (Array.isArray(input.perSlide) ? input.perSlide :
        (Array.isArray(input.rows) ? input.rows : []));
    if (source.length > MAX_SLIDES) throw { code: "slide-limit" };
    var slides = [];
    for (var i = 0; i < source.length; i += 1) {
      var item = source[i];
      if (!item || typeof item !== "object") throw { code: "malformed-slide" };
      var orderRaw = pickCount(item, ["order", "slide_index", "slideIndex", "index"], i);
      var entriesRaw = pickCount(item, ["entries", "slideEntries", "slide_entries", "entered"], 0);
      var sessionsRaw = pickCount(item, ["sessions", "uniqueSessions", "slide_sessions"], 0);
      if (!isCount(orderRaw) || orderRaw >= MAX_SLIDES ||
          !isCount(entriesRaw) || !isCount(sessionsRaw)) {
        throw { code: "malformed-slide" };
      }
      var idRaw = pickCount(item, ["slide_id", "slideId", "id"], "");
      var id = typeof idRaw === "string" ? idRaw : "";
      if (!validId(id)) throw { code: "malformed-slide" };
      slides.push({
        slide_id: id,
        order: orderRaw,
        entries: entriesRaw,
        sessions: sessionsRaw
      });
    }
    var opens = pickCount(input, ["opens", "views", "openCount", "totalOpens"], 0);
    var sessions = pickCount(input, ["sessions", "sessionCount", "totalSessions"], 0);
    var entriesFallback = slides.reduce(function (sum, row) { return sum + row.entries; }, 0);
    var slideEntries = pickCount(input,
      ["slideEntries", "slide_entries", "totalSlideEntries"], entriesFallback);
    if (!isCount(opens) || !isCount(sessions) || !isCount(slideEntries)) {
      throw { code: "inconsistent-counts" };
    }
    if (input.slideCount !== undefined && input.slideCount !== null &&
        (!isCount(input.slideCount) || input.slideCount !== slides.length)) {
      throw { code: "inconsistent-counts" };
    }
    return {
      status: status,
      opens: opens,
      sessions: sessions,
      slide_entries: slideEntries,
      slides: slides
    };
  }

  function validate(input) {
    if (input.slides.length > MAX_SLIDES) return refusal("slide-limit");
    if (input.status === "disabled" || input.status === "unavailable") {
      if (input.opens !== 0 || input.sessions !== 0 ||
          input.slide_entries !== 0 || input.slides.length !== 0) {
        return refusal("inconsistent-counts");
      }
      return {
        ok: true, status: input.status, refused: false, available: false, verified: false,
        empty: false, disabled: input.status === "disabled",
        unavailable: input.status === "unavailable",
        opens: 0, sessions: 0, views: 0, slideEntries: 0,
        rows: [], perSlide: [], slides: []
      };
    }
    if (input.sessions > input.opens) return refusal("inconsistent-counts");
    var seenOrders = Object.create(null);
    var seenIds = Object.create(null);
    var totalEntries = 0;
    for (var i = 0; i < input.slides.length; i += 1) {
      var row = input.slides[i];
      if (!validId(row.slide_id)) return refusal("malformed-slide");
      if (row.order >= input.slides.length || seenOrders[row.order]) {
        return refusal("duplicate-order");
      }
      if (seenIds[row.slide_id]) return refusal("duplicate-slide");
      seenOrders[row.order] = true;
      seenIds[row.slide_id] = true;
      if (row.sessions > input.sessions || row.sessions > row.entries) {
        return refusal("inconsistent-counts");
      }
      totalEntries += row.entries;
    }
    if (totalEntries !== input.slide_entries) return refusal("inconsistent-counts");
    if (input.status === "empty" &&
        (input.opens !== 0 || input.sessions !== 0 || input.slide_entries !== 0)) {
      return refusal("inconsistent-counts");
    }
    if (input.status === "ready" && input.opens === 0 && input.slide_entries !== 0) {
      return refusal("inconsistent-counts");
    }
    var rows = input.slides.slice().sort(function (a, b) { return a.order - b.order; })
      .map(function (row) {
        return {
          slide_id: row.slide_id, slideId: row.slide_id, slide_index: row.order,
          order: row.order, entries: row.entries, sessions: row.sessions
        };
      });
    var empty = input.opens === 0 && input.slide_entries === 0 && input.sessions === 0;
    var status = empty && input.status === "ready" ? "empty" : input.status;
    return {
      ok: true, status: status, refused: false,
      available: true, verified: true, empty: empty,
      disabled: false, unavailable: false,
      opens: input.opens, views: input.opens, sessions: input.sessions,
      slideEntries: input.slide_entries,
      rows: rows, perSlide: rows, slides: rows
    };
  }

  function encodeRequest(input) {
    var clean;
    try { clean = sanitizeAggregate(input); } catch (error) {
      throw error && error.code ? error : { code: "malformed-encoding" };
    }
    var rows = clean.slides.slice().sort(function (a, b) { return a.order - b.order; });
    var out = HEADER + "\n";
    out += "S\t" + clean.status + "\n";
    out += "T\t" + clean.opens + "\t" + clean.sessions + "\t" +
      clean.slide_entries + "\t" + rows.length + "\n";
    rows.forEach(function (row) {
      out += "L\t" + row.order + "\t" + row.entries + "\t" + row.sessions +
        "\t" + escapeField(row.slide_id) + "\n";
    });
    return out;
  }

  function decodeRequest(text) {
    var lines = String(text || "").split("\n");
    if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
    if (lines.shift() !== HEADER) return { error: "unsupported-protocol" };
    if (!lines.length) return { error: "malformed-status" };
    var statusFields = lines.shift().split("\t");
    if (statusFields.length !== 2 || statusFields[0] !== "S") return { error: "malformed-status" };
    var status = protocolStatus(statusFields[1]);
    if (!status) return { error: "malformed-status" };
    if (!lines.length) return { error: "malformed-totals" };
    var totals = lines.shift().split("\t");
    if (totals.length !== 5 || totals[0] !== "T") return { error: "malformed-totals" };
    var opens = parseUnsigned(totals[1]);
    var sessions = parseUnsigned(totals[2]);
    var slideEntries = parseUnsigned(totals[3]);
    var slideCount = parseUnsigned(totals[4]);
    if (opens === null || sessions === null || slideEntries === null || slideCount === null) {
      return { error: "malformed-totals" };
    }
    if (slideCount > MAX_SLIDES) return { error: "slide-limit" };
    if (lines.length !== slideCount) return { error: "malformed-slide" };
    var slides = [];
    for (var i = 0; i < slideCount; i += 1) {
      var fields = lines[i].split("\t");
      if (fields.length !== 5 || fields[0] !== "L") return { error: "malformed-slide" };
      var order = parseUnsigned(fields[1]);
      var entries = parseUnsigned(fields[2]);
      var rowSessions = parseUnsigned(fields[3]);
      if (order === null || entries === null || rowSessions === null || order >= MAX_SLIDES) {
        return { error: "malformed-slide" };
      }
      var slideId = unescapeField(fields[4]);
      if (!validId(slideId)) return { error: "malformed-slide" };
      slides.push({
        slide_id: slideId, order: order, entries: entries, sessions: rowSessions
      });
    }
    return { status: status, opens: opens, sessions: sessions,
      slide_entries: slideEntries, slides: slides };
  }

  function encodeSummary(summary) {
    return encodeRequest({
      status: summary.status,
      opens: summary.opens,
      sessions: summary.sessions,
      slideEntries: summary.slideEntries,
      slides: summary.rows
    });
  }

  function summarize(input) {
    var clean;
    try { clean = sanitizeAggregate(input); } catch (error) {
      return refusal(error && error.code ? error.code : "malformed-encoding");
    }
    return validate(clean);
  }

  function summarizeText(text) {
    var decoded = decodeRequest(text);
    if (decoded && decoded.error) return "refused\t" + decoded.error + "\n";
    var result = validate(decoded);
    if (!result.ok) return "refused\t" + result.code + "\n";
    return encodeSummary(result);
  }

  function outcomeFromText(text) {
    var raw = String(text || "");
    if (raw.indexOf("refused\t") === 0) {
      var code = raw.slice(8).trim().split("\n")[0] || "malformed-encoding";
      return refusal(code);
    }
    var decoded = decodeRequest(raw);
    if (decoded && decoded.error) return refusal(decoded.error);
    return validate(decoded);
  }

  var api = {
    PROTOCOL_HEADER: HEADER,
    PROTOCOL_VERSION: PROTOCOL_VERSION,
    sanitizeAggregate: sanitizeAggregate,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeSummary: encodeSummary,
    summarize: summarize,
    summarizeText: summarizeText,
    outcomeFromText: outcomeFromText,
    refusal: refusal
  };
  api.summarize_slide_counts = summarize;
  api.summarize_slide_counts_text = summarizeText;
  return api;
});
