"use strict";

/*
 * Analytics — segment reconciliation for the comparable-period investigation
 * (#4105).
 *
 * An additive metric is reconciled against ONE reference cohort: every segment
 * gets `observed - median(reference)`, and the explained sum and the residual
 * are returned side by side so the reader can see what is left over instead of
 * being told the segments add up when they do not.
 *
 * A rate is reconciled as a numerator contribution and a denominator
 * contribution, never as a difference of two percentages. A missing or zero
 * denominator keeps the rate as "no rate" — never 0 %, NaN or Infinity.
 *
 * The arithmetic explains the numbers; it never asserts that a segment caused
 * the change (correlation is not causation).
 */
(function (window, document) {
  if (window.GBAnalyticsSegments) return;

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, fallback);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function finite(value) {
    if (value == null || value === "" || typeof value === "boolean") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function isRate(series) {
    if (window.GBBrushRate && typeof window.GBBrushRate.isRate === "function") {
      return window.GBBrushRate.isRate(series);
    }
    if (!series) return false;
    var aggregate = String(series.aggregate || "").toLowerCase();
    if (aggregate === "rate" || aggregate === "ratio" || aggregate === "percent") return true;
    var unit = String(series.unit || "").toLowerCase();
    return unit === "%" || unit === "percent" || unit === "percentage";
  }

  function scale(series) {
    if (window.GBBrushRate && typeof window.GBBrushRate.rateScale === "function") {
      return window.GBBrushRate.rateScale(series);
    }
    var explicit = finite(series && series.rateScale);
    if (explicit != null) return explicit;
    var unit = String((series && series.unit) || "").toLowerCase();
    return unit === "%" || unit === "percent" || unit === "percentage" ? 100 : 1;
  }

  function median(values) {
    var list = (values || []).filter(function (value) {
      return finite(value) != null;
    }).map(Number).sort(function (a, b) { return a - b; });
    if (!list.length) return null;
    var middle = Math.floor(list.length / 2);
    return list.length % 2 ? list[middle] : (list[middle - 1] + list[middle]) / 2;
  }

  function difference(observed, expected) {
    return observed == null || expected == null ? null : observed - expected;
  }

  function ratio(numerator, denominator, series) {
    var top = finite(numerator);
    var bottom = finite(denominator);
    if (top == null || bottom == null || !(bottom > 0)) return null;
    return (top / bottom) * scale(series);
  }

  function segmentEntry(bucket, key) {
    if (!bucket || !bucket.segments) return null;
    return Object.prototype.hasOwnProperty.call(bucket.segments, key) ? bucket.segments[key] : null;
  }

  function segmentField(bucket, key, mode) {
    var entry = segmentEntry(bucket, key);
    if (entry != null) {
      if (typeof entry === "object") {
        if (entry.complete === false || entry.partial === true) return null;
        return finite(entry[mode === "value" ? "value" : mode]);
      }
      if (mode === "value") return finite(entry);
    }
    var map = mode === "numerator" ? bucket && bucket.segmentNumerators
      : mode === "denominator" ? bucket && bucket.segmentDenominators : null;
    if (!map || !Object.prototype.hasOwnProperty.call(map, key)) return null;
    return finite(map[key]);
  }

  function keysOf(buckets) {
    var seen = {};
    (buckets || []).forEach(function (bucket) {
      if (!bucket) return;
      if (bucket.segments) {
        Object.keys(bucket.segments).forEach(function (key) { seen[key] = true; });
      }
      ["segmentNumerators", "segmentDenominators"].forEach(function (name) {
        if (bucket[name]) Object.keys(bucket[name]).forEach(function (key) { seen[key] = true; });
      });
    });
    return Object.keys(seen);
  }

  function sumDefined(values) {
    var total = 0;
    var seen = false;
    (values || []).forEach(function (value) {
      if (value == null) return;
      total += value;
      seen = true;
    });
    return seen ? total : null;
  }

  function totalOf(observed, rows, mode) {
    if (!observed) return null;
    var direct = finite(mode === "value" ? observed.value : observed[mode]);
    if (direct != null) return direct;
    return sumDefined(rows.map(function (row) {
      if (mode === "numerator") return row.observedNumerator;
      if (mode === "denominator") return row.observedDenominator;
      return row.observed;
    }));
  }

  function rateOf(bucket, series) {
    if (isRate(series)) {
      return ratio(bucket && bucket.numerator, bucket && bucket.denominator, series);
    }
    var value = finite(bucket && bucket.value);
    if (value != null) return value;
    return ratio(bucket && bucket.numerator, bucket && bucket.denominator, series);
  }

  /** Reconcile the observed bucket against the caller's reference cohort. */
  function analyze(series, reference, observed) {
    var rate = isRate(series);
    var cohort = (reference || []).filter(function (bucket) {
      return bucket && bucket.complete !== false && bucket.partial !== true;
    });
    var rows = keysOf(cohort.concat(observed ? [observed] : [])).map(function (key) {
      var expected = median(cohort.map(function (bucket) {
        return segmentField(bucket, key, "value");
      }));
      var observedValue = observed ? segmentField(observed, key, "value") : null;
      var expectedNumerator = median(cohort.map(function (bucket) {
        return segmentField(bucket, key, "numerator");
      }));
      var observedNumerator = observed ? segmentField(observed, key, "numerator") : null;
      var expectedDenominator = median(cohort.map(function (bucket) {
        return segmentField(bucket, key, "denominator");
      }));
      var observedDenominator = observed ? segmentField(observed, key, "denominator") : null;
      var expectedRate = ratio(expectedNumerator, expectedDenominator, series);
      var observedRate = ratio(observedNumerator, observedDenominator, series);
      var rateChange = difference(observedRate, expectedRate);
      return {
        key: key,
        samples: cohort.reduce(function (count, bucket) {
          var value = rate ? segmentField(bucket, key, "numerator") : segmentField(bucket, key, "value");
          return count + (value != null ? 1 : 0);
        }, 0),
        expected: expected,
        observed: observedValue,
        contribution: rate ? rateChange : difference(observedValue, expected),
        expectedNumerator: expectedNumerator,
        observedNumerator: observedNumerator,
        numeratorContribution: difference(observedNumerator, expectedNumerator),
        expectedDenominator: expectedDenominator,
        observedDenominator: observedDenominator,
        denominatorContribution: difference(observedDenominator, expectedDenominator),
        expectedRate: expectedRate,
        observedRate: observedRate,
        rateChange: rateChange,
      };
    });

    var observedTotal = totalOf(observed, rows, "value");
    var expectedTotal = median(cohort.map(function (bucket) { return finite(bucket.value); }));
    var observedRate = rateOf(observed, series);
    var expectedRate = median(cohort.map(function (bucket) { return rateOf(bucket, series); }));
    var delta = difference(rate ? observedRate : observedTotal, rate ? expectedRate : expectedTotal);
    var explained = sumDefined(rows.map(function (row) { return row.contribution; }));
    var residual = explained == null || delta == null ? null : delta - explained;

    var observedNumerator = totalOf(observed, rows, "numerator");
    var expectedNumerator = median(cohort.map(function (bucket) { return finite(bucket.numerator); }));
    var observedDenominator = totalOf(observed, rows, "denominator");
    var expectedDenominator = median(cohort.map(function (bucket) { return finite(bucket.denominator); }));
    var numeratorExplained = sumDefined(rows.map(function (row) { return row.numeratorContribution; }));
    var denominatorExplained = sumDefined(rows.map(function (row) { return row.denominatorContribution; }));
    var numeratorDelta = difference(observedNumerator, expectedNumerator);
    var denominatorDelta = difference(observedDenominator, expectedDenominator);

    return {
      rate: rate,
      reference: cohort.length,
      rows: rows,
      observedTotal: observedTotal,
      expectedTotal: expectedTotal,
      delta: delta,
      explained: explained,
      residual: residual,
      reconciled: residual == null ? null : Math.abs(residual) < 0.000001,
      observedRate: observedRate,
      expectedRate: expectedRate,
      observedNumerator: observedNumerator,
      expectedNumerator: expectedNumerator,
      numeratorContribution: numeratorDelta,
      numeratorExplained: numeratorExplained,
      numeratorResidual: numeratorExplained == null || numeratorDelta == null
        ? null : numeratorDelta - numeratorExplained,
      observedDenominator: observedDenominator,
      expectedDenominator: expectedDenominator,
      denominatorContribution: denominatorDelta,
      denominatorExplained: denominatorExplained,
      denominatorResidual: denominatorExplained == null || denominatorDelta == null
        ? null : denominatorDelta - denominatorExplained,
    };
  }

  function format(series, value, mode) {
    var parsed = finite(value);
    if (parsed == null) return t("analytics-brush-no-value", "—");
    var text = String(Math.round(parsed * 100) / 100);
    if (mode === "plain") return text;
    if (mode === "rate") return text + "%";
    var unit = String((series && series.unit) || "");
    if (unit === "%") return text + "%";
    if (unit === "messages") return text + " " + t("analytics-brush-unit-messages", "messages");
    if (unit === "s") return text + " " + t("analytics-brush-unit-seconds", "s");
    return unit ? text + " " + unit : text;
  }

  function signed(series, value, mode) {
    var parsed = finite(value);
    if (parsed == null) return t("analytics-brush-no-value", "—");
    return (parsed > 0 ? "+" : "") + format(series, parsed, mode);
  }

  function header(labels) {
    var row = el("tr");
    labels.forEach(function (label) {
      var cell = el("th", null, label);
      cell.setAttribute("scope", "col");
      row.appendChild(cell);
    });
    return row;
  }

  function bodyRow(labels, className, series, cells) {
    var row = el("tr", className);
    labels.forEach(function (label) {
      var head = el("th", null, label);
      head.setAttribute("scope", "row");
      row.appendChild(head);
    });
    (cells || []).forEach(function (cell) {
      row.appendChild(el("td", null, signed(series, cell.value, cell.mode)));
    });
    return row;
  }

  function plain(values, mode) {
    return values.map(function (value) { return { value: value, mode: mode }; });
  }

  /** Accessible contribution table: segment, arithmetic columns, residual. */
  function render(host, series, analysis) {
    if (!host || !analysis || !analysis.rows.length) return;
    host.textContent = "";
    var table = el("table", "ab-table ab-segments");
    table.appendChild(el("caption", null, t("analytics-investigation-segments-caption",
      "Contribution by segment against the same comparable intervals")));

    var head = el("thead");
    head.appendChild(analysis.rate
      ? header([
        t("analytics-investigation-segment", "Segment"),
        t("analytics-investigation-numerator", "Numerator"),
        t("analytics-investigation-denominator", "Denominator"),
        t("analytics-investigation-rate-change", "Rate change"),
      ])
      : header([
        t("analytics-investigation-segment", "Segment"),
        t("analytics-investigation-expected", "Typical (median)"),
        t("analytics-investigation-observed", "Observed"),
        t("analytics-investigation-contribution", "Contribution"),
      ]));
    table.appendChild(head);

    var body = el("tbody");
    analysis.rows.forEach(function (row) {
      var incomplete = row.samples > 0 && (analysis.rate
        ? row.observedNumerator == null : row.observed == null);
      var label = incomplete
        ? row.key + " — " + t("analytics-investigation-incomplete", "incomplete")
        : row.key;
      if (analysis.rate) {
        body.appendChild(bodyRow([label], "", series, [
          { value: row.numeratorContribution, mode: "plain" },
          { value: row.denominatorContribution, mode: "plain" },
          { value: row.rateChange, mode: "rate" },
        ]));
        return;
      }
      body.appendChild(bodyRow([label], "", series, plain([
        row.expected,
        row.observed,
        row.contribution,
      ], "value")));
    });
    if (analysis.rate) {
      body.appendChild(bodyRow([t("analytics-investigation-explained", "Explained")], "ab-total", series, [
        { value: analysis.numeratorExplained, mode: "plain" },
        { value: analysis.denominatorExplained, mode: "plain" },
        { value: analysis.explained, mode: "rate" },
      ]));
      body.appendChild(bodyRow([t("analytics-investigation-residual", "Other / unexplained")], "", series, [
        { value: analysis.numeratorResidual, mode: "plain" },
        { value: analysis.denominatorResidual, mode: "plain" },
        { value: analysis.residual, mode: "rate" },
      ]));
    } else {
      body.appendChild(bodyRow([t("analytics-investigation-explained", "Explained")], "ab-total", series,
        plain([analysis.expectedTotal, analysis.observedTotal, analysis.explained], "value")));
      body.appendChild(bodyRow([t("analytics-investigation-residual", "Other / unexplained")], "", series,
        plain([null, null, analysis.residual], "value")));
    }
    table.appendChild(body);
    host.appendChild(table);

    var note = el("p", "ab-records-note", t("analytics-investigation-noncausal",
      "Comparable intervals describe the arithmetic, not a cause."));
    host.appendChild(note);
  }

  window.GBAnalyticsSegments = {
    analyze: analyze,
    render: render,
    median: median,
  };
})(window, document);
