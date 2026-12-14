"use strict";

/*
 * Rate/percentage primitives for the analytics brush (#3477).
 *
 * A rate is only meaningful while its denominator is greater than zero. These
 * helpers keep that rule in one place: `bucketValue` returns null for a bucket
 * whose denominator is zero, and `noDenominator` tells the renderer to show an
 * explicit “no denominator” state instead of 0% or NaN.
 */
(function (window) {
  if (window.GBBrushRate) return;

  function finite(value) {
    if (value == null || value === "") return null;
    var parsed = Number(value);
    return isFinite(parsed) ? parsed : null;
  }

  function isRate(series) {
    if (!series) return false;
    var aggregate = String(series.aggregate || "").toLowerCase();
    if (aggregate === "rate" || aggregate === "ratio" || aggregate === "percent") return true;
    var unit = String(series.unit || "").toLowerCase();
    if (unit === "%" || unit === "percent" || unit === "percentage") return true;
    return /(?:^|[_-])(rate|ratio|percentage?)$/.test(String(series.metric || "").toLowerCase());
  }

  function rateScale(series) {
    var explicit = finite(series && series.rateScale);
    if (explicit != null) return explicit;
    var unit = String((series && series.unit) || "").toLowerCase();
    return unit === "%" || unit === "percent" || unit === "percentage" ? 100 : 1;
  }

  function rawDenominator(source) {
    if (!source) return null;
    return finite(source.denominator);
  }

  function totalDenominator(series, buckets) {
    var direct = rawDenominator(series);
    if (direct != null) return direct;
    var total = 0;
    var seen = false;
    (buckets || []).forEach(function (bucket) {
      var value = rawDenominator(bucket);
      if (value == null) return;
      seen = true;
      total += value;
    });
    return seen ? total : null;
  }

  function noDenominator(series, buckets) {
    if (!isRate(series)) return false;
    var total = totalDenominator(series, buckets);
    return total != null && !(total > 0);
  }

  function bucketValue(series, bucket) {
    if (!bucket) return null;
    var value = finite(bucket.value);
    if (!isRate(series)) return value == null ? 0 : value;
    var denominator = rawDenominator(bucket);
    if (denominator == null) denominator = rawDenominator(series);
    if (denominator != null && !(denominator > 0)) return null;
    return value;
  }

  window.GBBrushRate = {
    finite: finite,
    isRate: isRate,
    rateScale: rateScale,
    totalDenominator: totalDenominator,
    noDenominator: noDenominator,
    bucketValue: bucketValue,
  };
})(window);
