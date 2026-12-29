"use strict";
/*
 * #4841 — shared rules fallback for report-schedule time occurrence preview.
 *
 * Mirrors botsheet-core `report_schedule.rs`: named IANA time zones, DST
 * skipped/repeated wall-time policies and deterministic next-run selection.
 * The browser worker uses the WASM module when available and falls back to
 * these identical rules. Exposes the `gb-sheet-report-time-v1` text protocol
 * so native/WASM/rules exchange the exact same bytes.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSheetReportRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var REQUEST_HEADER = "gb-sheet-report-time-v1";
  var RESPONSE_HEADER = "gb-sheet-report-time-response-v1";
  var DEFAULT_TIMEZONE = "UTC";
  var DEFAULT_SKIPPED = "skip";
  var DEFAULT_REPEATED = "first";
  var MAX_SEARCH_DAYS = 370;
  var formatterCache = Object.create(null);

  function clean(value) {
    return String(value == null ? "" : value).replace(/[\t\r\n]/g, "").slice(0, 128);
  }
  function pick(source, camel, snake) {
    if (source == null) return undefined;
    if (source[camel] !== undefined) return source[camel];
    if (source[snake] !== undefined) return source[snake];
    return undefined;
  }
  function normalizePolicy(policy) {
    var source = policy || {};
    var frequency = String(pick(source, "frequency", "frequency") || "").trim().toLowerCase();
    var timeOfDay = String(
      source.timeOfDay !== undefined ? source.timeOfDay
        : (source.time_of_day !== undefined ? source.time_of_day : (source.time !== undefined ? source.time : "09:00"))
    ).trim();
    var timezone = String(
      source.timezone !== undefined ? source.timezone
        : (source.timeZone !== undefined ? source.timeZone : DEFAULT_TIMEZONE)
    ).trim() || DEFAULT_TIMEZONE;
    var weekday = source.dayOfWeek !== undefined ? Number(source.dayOfWeek)
      : (source.day_of_week !== undefined ? Number(source.day_of_week) : 1);
    if (!Number.isInteger(weekday)) weekday = 1;
    var dayOfMonth = source.dayOfMonth !== undefined ? Number(source.dayOfMonth)
      : (source.day_of_month !== undefined ? Number(source.day_of_month) : 1);
    if (!Number.isInteger(dayOfMonth)) dayOfMonth = 1;
    var skipped = String(
      source.skippedPolicy !== undefined ? source.skippedPolicy
        : (source.skipped_policy !== undefined ? source.skipped_policy : DEFAULT_SKIPPED)
    ).trim().toLowerCase();
    var repeated = String(
      source.repeatedPolicy !== undefined ? source.repeatedPolicy
        : (source.repeated_policy !== undefined ? source.repeated_policy : DEFAULT_REPEATED)
    ).trim().toLowerCase();
    return {
      frequency: frequency,
      time_of_day: timeOfDay,
      day_of_week: weekday,
      day_of_month: dayOfMonth,
      timezone: timezone,
      skipped_policy: skipped || DEFAULT_SKIPPED,
      repeated_policy: repeated || DEFAULT_REPEATED
    };
  }
  function parseTime(raw) {
    var text = String(raw || "").trim();
    if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(text)) return null;
    var parts = text.split(":");
    return { hour: Number(parts[0]), minute: Number(parts[1]) };
  }
  function canonicalTimezone(raw) {
    var name = String(raw == null ? "" : raw).trim() || DEFAULT_TIMEZONE;
    try {
      var resolved = new Intl.DateTimeFormat("en-US", { timeZone: name }).resolvedOptions().timeZone;
      return resolved || name;
    } catch (error) {
      return null;
    }
  }
  function normalizeSkipped(value) {
    var text = String(value || "").trim().toLowerCase();
    return (text === "next" || text === "shift" || text === "next-valid") ? "next" : "skip";
  }
  function normalizeRepeated(value) {
    var text = String(value || "").trim().toLowerCase();
    return (text === "second" || text === "later") ? "second" : "first";
  }
  function validatePolicy(policy) {
    var normalized = normalizePolicy(policy);
    var errors = [];
    if (["daily", "weekly", "monthly"].indexOf(normalized.frequency) < 0) errors.push("invalid-frequency");
    if (!parseTime(normalized.time_of_day)) errors.push("invalid-time");
    if (!canonicalTimezone(normalized.timezone)) errors.push("invalid-timezone");
    if (normalized.day_of_week < 0 || normalized.day_of_week > 6) errors.push("invalid-weekday");
    if (normalized.day_of_month < 1 || normalized.day_of_month > 28) errors.push("invalid-day-of-month");
    var skippedRaw = String(normalized.skipped_policy || "").trim().toLowerCase();
    if (skippedRaw && ["skip", "next", "shift", "next-valid"].indexOf(skippedRaw) < 0) {
      errors.push("invalid-skipped-policy");
    }
    var repeatedRaw = String(normalized.repeated_policy || "").trim().toLowerCase();
    if (repeatedRaw && ["first", "second", "later"].indexOf(repeatedRaw) < 0) {
      errors.push("invalid-repeated-policy");
    }
    return { ok: errors.length === 0, errors: errors, policy: normalized };
  }
  function formatterFor(timezone) {
    if (formatterCache[timezone]) return formatterCache[timezone];
    var formatter = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      year: "numeric", month: "2-digit", day: "2-digit",
      hour: "2-digit", minute: "2-digit", second: "2-digit",
      hourCycle: "h23"
    });
    formatterCache[timezone] = formatter;
    return formatter;
  }
  function wallParts(ms, timezone) {
    var parts = formatterFor(timezone).formatToParts(new Date(ms));
    var out = { year: 0, month: 0, day: 0, hour: 0, minute: 0, second: 0 };
    for (var i = 0; i < parts.length; i += 1) {
      var part = parts[i];
      if (part.type === "year") out.year = Number(part.value);
      else if (part.type === "month") out.month = Number(part.value);
      else if (part.type === "day") out.day = Number(part.value);
      else if (part.type === "hour") out.hour = Number(part.value) % 24;
      else if (part.type === "minute") out.minute = Number(part.value);
      else if (part.type === "second") out.second = Number(part.value);
    }
    return out;
  }
  function utcMs(year, month, day, hour, minute, second) {
    var date = new Date(0);
    date.setUTCFullYear(year, month - 1, day);
    date.setUTCHours(hour, minute, second || 0, 0);
    return date.getTime();
  }
  function offsetAt(ms, timezone) {
    var wall = wallParts(ms, timezone);
    return utcMs(wall.year, wall.month, wall.day, wall.hour, wall.minute, wall.second) - ms;
  }
  function resolveLocal(timezone, year, month, day, hour, minute) {
    var target = utcMs(year, month, day, hour, minute, 0);
    var offsets = {};
    var probes = [target, target - 86400000, target + 86400000];
    probes.forEach(function (probe) { offsets[String(offsetAt(probe, timezone))] = true; });
    Object.keys(offsets).forEach(function (key) {
      offsets[String(offsetAt(target - Number(key), timezone))] = true;
    });
    var valid = [];
    Object.keys(offsets).forEach(function (key) {
      var offset = Number(key);
      var candidate = target - offset;
      var wall = wallParts(candidate, timezone);
      if (wall.year === year && wall.month === month && wall.day === day &&
          wall.hour === hour && wall.minute === minute && wall.second === 0) {
        if (valid.indexOf(candidate) < 0) valid.push(candidate);
      }
    });
    valid.sort(function (a, b) { return a - b; });
    if (valid.length === 1) return { kind: "single", ms: valid[0] };
    if (valid.length > 1) return { kind: "ambiguous", first: valid[0], second: valid[valid.length - 1] };
    return { kind: "gap" };
  }
  function gapEnd(timezone, year, month, day, hour, minute) {
    var base = utcMs(year, month, day, hour, minute, 0);
    for (var minutes = 1; minutes <= 1440; minutes += 1) {
      var probe = new Date(base + minutes * 60000);
      var result = resolveLocal(
        timezone,
        probe.getUTCFullYear(), probe.getUTCMonth() + 1, probe.getUTCDate(),
        probe.getUTCHours(), probe.getUTCMinutes()
      );
      if (result.kind === "single") return result.ms;
      if (result.kind === "ambiguous") return result.first;
    }
    return null;
  }
  function pad(value) { return value < 10 ? "0" + value : String(value); }
  function localIso(ms, timezone) {
    var wall = wallParts(ms, timezone);
    return wall.year + "-" + pad(wall.month) + "-" + pad(wall.day) + "T" +
      pad(wall.hour) + ":" + pad(wall.minute) + ":" + pad(wall.second);
  }
  function dayMatches(policy, year, month, day) {
    if (policy.frequency === "daily") return true;
    var date = new Date(utcMs(year, month, day, 12, 0, 0));
    if (policy.frequency === "weekly") {
      var target = Math.max(0, Math.min(6, policy.day_of_week));
      return date.getUTCDay() === target;
    }
    if (policy.frequency === "monthly") {
      var dom = Math.max(1, Math.min(28, policy.day_of_month));
      return day === dom;
    }
    return false;
  }
  function previewOccurrence(policy, nowMs) {
    var valid = validatePolicy(policy || {});
    if (!valid.ok) return { ok: false, error: valid.errors[0] };
    var normalized = valid.policy;
    var timezone = canonicalTimezone(normalized.timezone);
    var time = parseTime(normalized.time_of_day);
    var now = typeof nowMs === "number" ? nowMs : Number(nowMs);
    if (!isFinite(now)) return { ok: false, error: "invalid-now" };
    var skippedPolicy = normalizeSkipped(normalized.skipped_policy);
    var repeatedPolicy = normalizeRepeated(normalized.repeated_policy);
    var localNow = wallParts(now, timezone);
    var startDay = Date.UTC(localNow.year, localNow.month - 1, localNow.day) / 86400000;
    for (var offset = 0; offset <= MAX_SEARCH_DAYS; offset += 1) {
      var cursor = new Date((startDay + offset) * 86400000);
      var year = cursor.getUTCFullYear();
      var month = cursor.getUTCMonth() + 1;
      var day = cursor.getUTCDate();
      if (!dayMatches(normalized, year, month, day)) continue;
      var resolved = resolveLocal(timezone, year, month, day, time.hour, time.minute);
      if (resolved.kind === "single") {
        if (resolved.ms > now) {
          return {
            ok: true, next_ms: resolved.ms, next_local: localIso(resolved.ms, timezone),
            timezone: timezone, skipped: false, repeated: false,
            skipped_policy: skippedPolicy, repeated_policy: repeatedPolicy
          };
        }
      } else if (resolved.kind === "ambiguous") {
        var chosen = repeatedPolicy === "second" ? resolved.second : resolved.first;
        if (chosen > now) {
          return {
            ok: true, next_ms: chosen, next_local: localIso(chosen, timezone),
            timezone: timezone, skipped: false, repeated: true,
            skipped_policy: skippedPolicy, repeated_policy: repeatedPolicy
          };
        }
      } else if (skippedPolicy === "next") {
        var end = gapEnd(timezone, year, month, day, time.hour, time.minute);
        if (end !== null && end > now) {
          return {
            ok: true, next_ms: end, next_local: localIso(end, timezone),
            timezone: timezone, skipped: true, repeated: false,
            skipped_policy: skippedPolicy, repeated_policy: repeatedPolicy
          };
        }
      }
    }
    return { ok: false, error: "no-occurrence" };
  }
  function encodeRequest(policy, nowMs) {
    var normalized = normalizePolicy(policy);
    var lines = [
      REQUEST_HEADER,
      "FREQUENCY\t" + clean(normalized.frequency),
      "TIME\t" + clean(normalized.time_of_day),
      "DAY_OF_WEEK\t" + normalized.day_of_week,
      "DAY_OF_MONTH\t" + normalized.day_of_month,
      "TIMEZONE\t" + clean(normalized.timezone),
      "NOW_MS\t" + Number(nowMs),
      "SKIPPED_POLICY\t" + clean(normalized.skipped_policy || DEFAULT_SKIPPED),
      "REPEATED_POLICY\t" + clean(normalized.repeated_policy || DEFAULT_REPEATED)
    ];
    return lines.join("\n") + "\n";
  }
  function decodeResponse(text) {
    var lines = String(text == null ? "" : text).split(/\r?\n/);
    if (lines.length === 0 || lines[0] !== RESPONSE_HEADER) {
      return { ok: false, error: "malformed-encoding" };
    }
    var data = {};
    for (var i = 1; i < lines.length; i += 1) {
      if (!lines[i]) continue;
      var split = lines[i].indexOf("\t");
      if (split < 0) return { ok: false, error: "malformed-encoding" };
      data[lines[i].slice(0, split)] = lines[i].slice(split + 1);
    }
    if (data.STATUS === "invalid") {
      return { ok: false, error: data.ERROR || "invalid-policy" };
    }
    if (data.STATUS !== "ok" || !data.NEXT_MS) {
      return { ok: false, error: "malformed-encoding" };
    }
    return {
      ok: true,
      next_ms: Number(data.NEXT_MS),
      next_local: data.NEXT_LOCAL || "",
      timezone: data.TIMEZONE || DEFAULT_TIMEZONE,
      skipped: data.SKIPPED === "true",
      repeated: data.REPEATED === "true",
      skipped_policy: data.SKIPPED_POLICY || DEFAULT_SKIPPED,
      repeated_policy: data.REPEATED_POLICY || DEFAULT_REPEATED
    };
  }
  return {
    REQUEST_HEADER: REQUEST_HEADER,
    RESPONSE_HEADER: RESPONSE_HEADER,
    DEFAULT_TIMEZONE: DEFAULT_TIMEZONE,
    normalizePolicy: normalizePolicy,
    validatePolicy: validatePolicy,
    parseTime: parseTime,
    previewOccurrence: previewOccurrence,
    preview_report_occurrence: previewOccurrence,
    encodeRequest: encodeRequest,
    decodeResponse: decodeResponse
  };
});
