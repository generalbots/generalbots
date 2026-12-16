"use strict";

/*
 * Analytics — comparable-period arithmetic for the investigation panel
 * (#4105).
 *
 * The chart payload already says what happened. This module answers the next
 * question without a model: take the selected hour, find the same weekday and
 * local hour in the reporting time zone on earlier complete days, and return
 * the median as the typical value, the observed value, the difference, the
 * sample dates and the minimum-history verdict.
 *
 * Rules kept here:
 *  - only complete, present buckets enter the cohort; a partial hour, a missing
 *    bucket and a zero denominator are excluded, never turned into 0;
 *  - matching is by weekday + hour in the reporting zone, so DST offsets do not
 *    move a comparable interval to the wrong weekday;
 *  - a percentage is undefined when the typical value is zero, so it is null —
 *    never Infinity;
 *  - the alert rule is only the configured absolute threshold; without one the
 *    verdict is null instead of an invented rule.
 *
 * `analytics-investigation-panel.js` renders the result and
 * `analytics-segments.js` reconciles the same cohort by segment.
 */
(function (window) {
  if (window.GBAnalyticsInvestigation) return;

  var WEEKDAYS = { Mon: 1, Tue: 2, Wed: 3, Thu: 4, Fri: 5, Sat: 6, Sun: 0 };
  var DEFAULT_MIN_HISTORY = 3;

  function finite(value) {
    if (value == null || value === "" || typeof value === "boolean") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function isRate(series) {
    if (window.GBBrushRate && typeof window.GBBrushRate.isRate === "function") {
      return window.GBBrushRate.isRate(series);
    }
    var unit = String((series && series.unit) || "").toLowerCase();
    var aggregate = String((series && series.aggregate) || "").toLowerCase();
    return aggregate === "rate" || aggregate === "ratio" || aggregate === "percent" ||
      unit === "%" || unit === "percent" || unit === "percentage";
  }

  function median(values) {
    var list = (values || []).filter(function (value) {
      return finite(value) != null;
    }).map(Number).sort(function (a, b) { return a - b; });
    if (!list.length) return null;
    var middle = Math.floor(list.length / 2);
    return list.length % 2 ? list[middle] : (list[middle - 1] + list[middle]) / 2;
  }

  function intervalMilliseconds(series) {
    var match = /^(\d+)(m|h|d)$/.exec(String((series && series.interval) || ""));
    var units = { m: 60000, h: 3600000, d: 86400000 };
    return match ? Number(match[1]) * units[match[2]] : 3600000;
  }

  function bucketDate(series, bucket, index) {
    var explicit = Date.parse((bucket && bucket.start) || "");
    if (isFinite(explicit)) return new Date(explicit);
    var start = Date.parse((series && series.start) || "");
    if (!isFinite(start)) return null;
    return new Date(start + index * intervalMilliseconds(series));
  }

  function timeZoneOf(series, options) {
    var opts = options || {};
    var zone = opts.timeZone || (series && series.reportingTimeZone) || (series && series.timeZone);
    if (zone) return String(zone);
    try {
      return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    } catch (error) {
      return "UTC";
    }
  }

  /** Weekday (0=Sunday) and local hour for a date in the reporting zone. */
  function slotOf(date, timeZone) {
    if (!date || !isFinite(date.getTime())) return null;
    var format;
    try {
      format = new Intl.DateTimeFormat("en-US", {
        timeZone: timeZone || "UTC",
        weekday: "short",
        hour: "2-digit",
        hourCycle: "h23",
      });
    } catch (error) {
      format = new Intl.DateTimeFormat("en-US", {
        timeZone: "UTC", weekday: "short", hour: "2-digit", hourCycle: "h23",
      });
    }
    var weekday = null;
    var hour = null;
    format.formatToParts(date).forEach(function (part) {
      if (part.type === "weekday") weekday = WEEKDAYS[part.value];
      if (part.type === "hour") hour = Number(part.value) % 24;
    });
    if (weekday == null || !isFinite(hour)) return null;
    return { weekday: weekday, hour: hour, key: weekday + ":" + hour };
  }

  function parse(container) {
    var node = container && container.querySelector && container.querySelector("script.gb-chart-series");
    if (!node) return null;
    var data = null;
    try {
      data = JSON.parse(node.textContent || "{}");
    } catch (error) {
      return null;
    }
    if (!data || !Array.isArray(data.buckets) || !data.buckets.length) return null;
    return data;
  }

  function normalize(series, options) {
    var zone = timeZoneOf(series, options);
    var rate = isRate(series);
    return (series.buckets || []).map(function (bucket, index) {
      var date = bucketDate(series, bucket, index);
      var denominator = finite(bucket.denominator);
      if (denominator == null) denominator = finite(series.denominator);
      return {
        index: index,
        bucket: bucket,
        label: String(bucket.label || ""),
        date: date,
        value: finite(bucket.value),
        numerator: finite(bucket.numerator),
        denominator: denominator,
        complete: bucket.complete !== false && bucket.partial !== true && bucket.incomplete !== true,
        noDenominator: rate && !(denominator > 0),
        slot: date ? slotOf(date, zone) : null,
      };
    });
  }

  function alertThreshold(series, options) {
    var opts = options || {};
    var direct = finite(opts.alertThreshold);
    if (direct != null) return direct;
    direct = finite(series && series.alertThreshold);
    if (direct != null) return direct;
    return finite(series && series.alert && series.alert.threshold);
  }

  function percent(delta, expected) {
    return expected != null && expected > 0 ? (delta / expected) * 100 : null;
  }

  function ratio(numerator, denominator) {
    var top = finite(numerator);
    var bottom = finite(denominator);
    if (top == null || bottom == null || !(bottom > 0)) return null;
    return top / bottom;
  }

  /** Typical value, observed value, difference, samples and the alert verdict. */
  function analyze(series, options) {
    var opts = options || {};
    var entries = normalize(series, opts);
    var zone = timeZoneOf(series, opts);
    var minimum = finite(opts.minHistory);
    if (minimum == null) minimum = finite(series && series.minHistory);
    if (minimum == null) minimum = finite(series && series.minimumHistory);
    minimum = Math.max(1, Math.round(minimum == null ? DEFAULT_MIN_HISTORY : minimum));
    var threshold = alertThreshold(series, opts);
    var result = {
      state: "empty",
      timeZone: zone,
      minHistory: minimum,
      threshold: threshold,
      flagged: null,
      observedIndex: 0,
      observed: null,
      observedValue: null,
      expected: null,
      delta: null,
      changePercent: null,
      samples: [],
      cohortBuckets: [],
      excluded: { incomplete: 0, missing: 0, noDenominator: 0 },
    };
    if (!entries.length) return result;

    var requested = finite(opts.observedIndex);
    var index = Math.max(0, Math.min(entries.length - 1,
      Math.round(requested == null ? entries.length - 1 : requested)));
    var observed = entries[index];
    result.observedIndex = index;
    result.observed = {
      index: index,
      label: observed.label,
      date: observed.date ? observed.date.toISOString() : "",
      value: observed.value,
      complete: observed.complete,
      slot: observed.slot,
    };
    result.observedValue = observed.value;
    result.observedBucket = observed.bucket;
    if (!observed.slot) return result;

    var candidates = entries.filter(function (entry) {
      return entry.index < index && entry.slot && entry.slot.key === observed.slot.key;
    });
    var complete = [];
    candidates.forEach(function (entry) {
      if (!entry.complete) {
        result.excluded.incomplete += 1;
        return;
      }
      if (entry.value == null) {
        result.excluded.missing += 1;
        return;
      }
      if (entry.noDenominator) {
        result.excluded.noDenominator += 1;
        return;
      }
      complete.push(entry);
    });
    result.cohort = complete;
    result.cohortBuckets = complete.map(function (entry) { return entry.bucket; });
    result.samples = complete.map(function (entry) {
      return {
        label: entry.label,
        date: entry.date.toISOString(),
        weekday: entry.slot.weekday,
        hour: entry.slot.hour,
        value: entry.value,
        numerator: entry.numerator,
        denominator: entry.denominator,
        flagged: null,
      };
    });

    if (!observed.complete) {
      result.state = "incomplete";
      return result;
    }
    if (observed.value == null) {
      result.state = "missing";
      return result;
    }
    if (observed.noDenominator) {
      result.state = "no-denominator";
      return result;
    }
    if (!complete.length) {
      result.state = "empty";
      return result;
    }
    if (complete.length < minimum) {
      result.state = "insufficient";
      return result;
    }

    var expected = median(complete.map(function (entry) { return entry.value; }));
    result.expected = expected;
    result.delta = observed.value - expected;
    result.changePercent = percent(result.delta, expected);
    result.expectedNumerator = median(complete.map(function (entry) { return entry.numerator; }));
    result.observedNumerator = observed.numerator;
    result.deltaNumerator = observed.numerator == null || result.expectedNumerator == null
      ? null : observed.numerator - result.expectedNumerator;
    result.expectedDenominator = median(complete.map(function (entry) { return entry.denominator; }));
    result.observedDenominator = observed.denominator;
    result.deltaDenominator = observed.denominator == null || result.expectedDenominator == null
      ? null : observed.denominator - result.expectedDenominator;
    result.rateDelta = null;
    if (isRate(series)) {
      var observedRate = ratio(observed.numerator, observed.denominator);
      var expectedNumerator = result.expectedNumerator;
      var expectedDenominator = result.expectedDenominator;
      var expectedRate = ratio(expectedNumerator, expectedDenominator);
      if (observedRate != null && expectedRate != null) {
        var scale = finite(series && series.rateScale) != null ? finite(series.rateScale)
          : String((series && series.unit) || "").toLowerCase() === "%" ? 100 : 1;
        result.observedRate = observedRate * scale;
        result.expectedRate = expectedRate * scale;
        result.rateDelta = result.observedRate - result.expectedRate;
      }
    }
    result.state = "ok";
    result.samples.forEach(function (sample) {
      sample.flagged = threshold == null ? null : Math.abs(sample.value - expected) > threshold;
    });
    result.flagged = threshold == null ? null : Math.abs(result.delta) > threshold;
    return result;
  }

  function unitLabel(unit) {
    if (unit === "messages") {
      return typeof window.gbT === "function"
        ? window.gbT("analytics-brush-unit-messages", "messages") : "messages";
    }
    if (unit === "s") {
      return typeof window.gbT === "function"
        ? window.gbT("analytics-brush-unit-seconds", "s") : "s";
    }
    return unit;
  }

  function format(series, value) {
    var parsed = finite(value);
    if (parsed == null) {
      return typeof window.gbT === "function"
        ? window.gbT("analytics-brush-no-value", "—") : "—";
    }
    var text = String(Math.round(parsed * 100) / 100);
    var unit = String((series && series.unit) || "");
    if (unit === "%") return text + "%";
    return unit ? text + " " + unitLabel(unit) : text;
  }

  window.GBAnalyticsInvestigation = {
    analyze: analyze,
    slotOf: slotOf,
    parse: parse,
    median: median,
    format: format,
    timeZoneOf: timeZoneOf,
  };
})(window);
