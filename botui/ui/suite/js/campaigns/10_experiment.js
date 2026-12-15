"use strict";

/* #4100 — reusable campaign experiment model: a versioned, deterministic
   split of the frozen eligible set into two message variants and a
   no-contact holdout, plus a comparison that never declares a winner on a
   low sample, an unfinished observation window or when the treatment groups
   show no incremental lift over the holdout.

   Membership is derived only from (a) the frozen eligible contact ids and
   (b) the plan version, which is itself a hash of the declared variants,
   weights and metric. Shuffling the source, retrying or receiving duplicate
   ids therefore cannot change a group: ids are deduplicated and ordered by
   FNV-1a(version|contactId). The split uses the largest-remainder method, so
   a 45/45/10 plan over 1,000 contacts is exactly 450/450/100.

   Nothing here sends, publishes or calls a model. */

window.CampStudio = window.CampStudio || {};

(function () {
  var GROUP_KEYS = ["a", "b", "holdout"];
  var DEFAULT_WEIGHTS = { a: 45, b: 45, holdout: 10 };
  var DEFAULT_METRIC = "external-conversion";
  var DEFAULT_WINDOW_HOURS = 72;
  var MIN_SAMPLE_PER_ARM = 100;
  var Z95 = 1.96;

  function text(key, fallback, params) {
    var value;
    if (typeof window.campaignsT === "function") value = window.campaignsT(key, fallback, params);
    else if (typeof window.gbT === "function") value = window.gbT(key, fallback, params);
    else value = fallback;
    var output = value === undefined || value === null ? fallback : String(value);
    Object.keys(params || {}).forEach(function (name) {
      output = output.split("{" + name + "}").join(String(params[name]));
    });
    return output;
  }

  /* FNV-1a over UTF-16 code units: same input, same 32-bit order everywhere. */
  function fnv1a(value) {
    var hash = 2166136261;
    var input = String(value === undefined || value === null ? "" : value);
    for (var index = 0; index < input.length; index += 1) {
      hash ^= input.charCodeAt(index);
      hash = (hash + (hash << 1) + (hash << 4) + (hash << 7) + (hash << 8) + (hash << 24)) >>> 0;
    }
    return hash >>> 0;
  }

  function hex(value) {
    return ("0000000" + (value >>> 0).toString(16)).slice(-8);
  }

  function weightsOf(input) {
    var source = input && input.weights ? input.weights : input;
    var weights = {};
    GROUP_KEYS.forEach(function (key) {
      var raw = Number(source ? source[key] : NaN);
      weights[key] = isFinite(raw) && raw > 0 ? raw : 0;
    });
    return weights;
  }

  function definitionOf(input) {
    var metric = (input && input.metric) || {};
    var variants = (input && input.variants) || {};
    var windowHours = Number(metric.windowHours);
    if (!isFinite(windowHours) || windowHours <= 0) windowHours = DEFAULT_WINDOW_HOURS;
    return {
      list: String((input && input.listId) || ""),
      weights: weightsOf(input),
      variants: {
        a: {
          subject: String((variants.a && variants.a.subject) || ""),
          body: String((variants.a && variants.a.body) || "")
        },
        b: {
          subject: String((variants.b && variants.b.subject) || ""),
          body: String((variants.b && variants.b.body) || "")
        }
      },
      metric: {
        event: String(metric.event || DEFAULT_METRIC),
        window_hours: windowHours
      }
    };
  }

  function versionOf(input) {
    return "v" + hex(fnv1a(JSON.stringify(definitionOf(input))));
  }

  function validateWeights(input) {
    var weights = weightsOf(input);
    var total = weights.a + weights.b + weights.holdout;
    return {
      ok: Math.abs(total - 100) < 0.001 && weights.a > 0 && weights.b > 0 && weights.holdout > 0,
      total: total,
      weights: weights
    };
  }

  function uniqueIds(ids) {
    var seen = {};
    var unique = [];
    (ids || []).forEach(function (id) {
      var value = id === undefined || id === null ? "" : String(id).trim();
      if (!value || seen[value]) return;
      seen[value] = true;
      unique.push(value);
    });
    return unique;
  }

  function stableOrder(ids, version) {
    return uniqueIds(ids).sort(function (left, right) {
      var leftHash = fnv1a(version + "|" + left);
      var rightHash = fnv1a(version + "|" + right);
      if (leftHash !== rightHash) return leftHash - rightHash;
      return left < right ? -1 : left > right ? 1 : 0;
    });
  }

  /* Largest-remainder quotas: floors first, then one unit to the largest
     fractional remainders (ties in A, B, no-contact order). */
  function quotas(total, input) {
    var weights = weightsOf(input);
    var sum = weights.a + weights.b + weights.holdout;
    var count = Math.max(0, Math.floor(Number(total) || 0));
    if (!count || sum <= 0) return { a: 0, b: 0, holdout: 0 };
    var raw = GROUP_KEYS.map(function (key) { return count * weights[key] / sum; });
    var counts = raw.map(function (value) { return Math.floor(value); });
    var assigned = counts[0] + counts[1] + counts[2];
    var order = raw.map(function (value, index) {
      return { index: index, remainder: value - counts[index] };
    }).sort(function (left, right) {
      if (Math.abs(right.remainder - left.remainder) > 1e-9) return right.remainder - left.remainder;
      return left.index - right.index;
    });
    var cursor = 0;
    while (assigned < count) {
      counts[order[cursor % order.length].index] += 1;
      assigned += 1;
      cursor += 1;
    }
    return { a: counts[0], b: counts[1], holdout: counts[2] };
  }

  function assertDisjoint(groups) {
    var seen = {};
    GROUP_KEYS.forEach(function (key) {
      (groups[key] || []).forEach(function (id) {
        if (seen[id]) throw new Error("experiment: contact " + id + " was assigned twice");
        seen[id] = true;
      });
    });
  }

  function rosterHash(ids) {
    return hex(fnv1a(uniqueIds(ids).sort().join(",")));
  }

  function buildPlan(input) {
    var definition = definitionOf(input);
    var version = versionOf(input);
    var ordered = stableOrder(input && input.ids, version);
    var counts = quotas(ordered.length, definition);
    var groups = {
      a: ordered.slice(0, counts.a),
      b: ordered.slice(counts.a, counts.a + counts.b),
      holdout: ordered.slice(counts.a + counts.b)
    };
    assertDisjoint(groups);
    return {
      version: version,
      definition: definition,
      weights: definition.weights,
      groups: groups,
      counts: counts,
      eligible: ordered.length,
      excluded: Math.max(0, Number(input && input.excluded) || 0),
      roster_hash: rosterHash(ordered),
      remainder_rule: "largest-remainder",
      metric: definition.metric
    };
  }

  function groupIndex(plan) {
    var index = {};
    if (!plan || !plan.groups) return index;
    GROUP_KEYS.forEach(function (key) {
      (plan.groups[key] || []).forEach(function (id) { index[id] = key; });
    });
    return index;
  }

  function diffPlans(previous, next) {
    var before = groupIndex(previous);
    var after = groupIndex(next);
    var moved = 0;
    var removed = 0;
    Object.keys(before).forEach(function (id) {
      if (!after[id]) removed += 1;
      else if (after[id] !== before[id]) moved += 1;
    });
    var added = Object.keys(after).filter(function (id) { return !before[id]; }).length;
    return {
      moved: moved,
      removed: removed,
      added: added,
      counts: {
        a: { before: previous ? previous.counts.a : 0, after: next ? next.counts.a : 0 },
        b: { before: previous ? previous.counts.b : 0, after: next ? next.counts.b : 0 },
        holdout: { before: previous ? previous.counts.holdout : 0, after: next ? next.counts.holdout : 0 }
      }
    };
  }

  /* The frozen set must agree with the live evaluator before it is allocated;
     otherwise the denominator belongs to a stale list snapshot. */
  function recheckEligible(planEligible, previewMatched) {
    if (previewMatched === undefined || previewMatched === null) {
      return { ok: true, code: "unchecked", frozen: planEligible, preview: null };
    }
    var preview = Math.max(0, Math.floor(Number(previewMatched) || 0));
    var frozen = Math.max(0, Math.floor(Number(planEligible) || 0));
    return {
      ok: frozen === preview,
      code: frozen === preview ? "match" : "drift",
      frozen: frozen,
      preview: preview
    };
  }

  function wilson(successes, total) {
    if (!total) return null;
    var p = Math.min(1, Math.max(0, successes / total));
    var z2 = Z95 * Z95;
    var denominator = 1 + z2 / total;
    var centre = (p + z2 / (2 * total)) / denominator;
    var margin = Z95 * Math.sqrt((p * (1 - p) + z2 / (4 * total)) / total) / denominator;
    return { low: Math.max(0, centre - margin), high: Math.min(1, centre + margin) };
  }

  function difference(first, firstTotal, second, secondTotal) {
    if (!firstTotal || !secondTotal) return null;
    var firstRate = first / firstTotal;
    var secondRate = second / secondTotal;
    var standardError = Math.sqrt(
      firstRate * (1 - firstRate) / firstTotal +
      secondRate * (1 - secondRate) / secondTotal
    );
    var delta = firstRate - secondRate;
    return {
      delta: delta,
      standard_error: standardError,
      low: delta - Z95 * standardError,
      high: delta + Z95 * standardError,
      significant: delta - Z95 * standardError > 0 || delta + Z95 * standardError < 0
    };
  }

  function emptyComparison() {
    return {
      present: false,
      code: "no-outcomes",
      message: text("campaigns-experiment-verdict-no-outcomes",
        "No outcomes loaded; no winner can be declared."),
      rows: [],
      window: null,
      deficits: { a: 0, b: 0 },
      arm: null,
      incremental: null
    };
  }

  function compare(plan, outcomes, options) {
    if (!plan || !outcomes || !outcomes.groups) return emptyComparison();
    var minSample = Number(options && options.minSample) || MIN_SAMPLE_PER_ARM;
    var requiredHours = plan.metric && plan.metric.window_hours
      ? Number(plan.metric.window_hours) : DEFAULT_WINDOW_HOURS;
    var observedHours = Number(outcomes.observed_hours);
    var windowComplete = isFinite(observedHours) && observedHours >= requiredHours;

    var rows = GROUP_KEYS.map(function (key) {
      var raw = outcomes.groups[key] || {};
      var assigned = plan.counts[key] || 0;
      var conversions = Math.max(0, Number(raw.conversions) || 0);
      var sent = raw.sent === undefined || raw.sent === null ? null : Math.max(0, Number(raw.sent) || 0);
      var opens = key === "holdout" || raw.opens === undefined || raw.opens === null
        ? null : Math.max(0, Number(raw.opens) || 0);
      return {
        key: key,
        label: text("campaigns-experiment-group-" + key, key === "holdout" ? "No contact" : "Group " + key.toUpperCase()),
        assigned: assigned,
        sent: sent,
        conversions: conversions,
        rate: assigned ? conversions / assigned : null,
        interval: wilson(conversions, assigned),
        opens: opens,
        opens_measurable: key !== "holdout"
      };
    });
    var byKey = {};
    rows.forEach(function (row) { byKey[row.key] = row; });

    var deficits = {
      a: Math.max(0, minSample - byKey.a.assigned),
      b: Math.max(0, minSample - byKey.b.assigned)
    };
    var insufficient = deficits.a > 0 || deficits.b > 0;
    var arm = difference(byKey.b.conversions, byKey.b.assigned, byKey.a.conversions, byKey.a.assigned);
    var treatmentConversions = byKey.a.conversions + byKey.b.conversions;
    var treatmentTotal = byKey.a.assigned + byKey.b.assigned;
    var incremental = difference(
      treatmentConversions, treatmentTotal,
      byKey.holdout.conversions, byKey.holdout.assigned
    );

    var code = "no-difference";
    var message;
    var points = function (value) { return formatPoints(value); };
    if (!windowComplete) {
      code = "window-incomplete";
      message = text("campaigns-experiment-verdict-window",
        "Observation window incomplete: {observed} of {required} h. No winner yet.",
        { observed: isFinite(observedHours) ? observedHours : 0, required: requiredHours });
    } else if (insufficient) {
      code = "insufficient-sample";
      message = text("campaigns-experiment-verdict-insufficient",
        "Insufficient sample size: {deficit} more contacts needed per arm. No winner yet.",
        { deficit: Math.max(deficits.a, deficits.b) });
    } else if (!incremental || incremental.low <= 0) {
      code = "no-incremental-lift";
      message = text("campaigns-experiment-verdict-no-incremental",
        "No incremental lift over the holdout, so neither variant can be declared a winner (95% interval {low} to {high}).",
        { low: incremental ? points(incremental.low) : "—", high: incremental ? points(incremental.high) : "—" });
    } else if (arm && arm.low > 0) {
      code = "b-wins";
      message = text("campaigns-experiment-verdict-b-wins",
        "Variant B is ahead by {diff} percentage points (95% interval {low} to {high}).",
        { diff: points(arm.delta), low: points(arm.low), high: points(arm.high) });
    } else if (arm && arm.high < 0) {
      code = "a-wins";
      message = text("campaigns-experiment-verdict-a-wins",
        "Variant A is ahead by {diff} percentage points (95% interval {low} to {high}).",
        { diff: points(-arm.delta), low: points(-arm.high), high: points(-arm.low) });
    } else {
      message = text("campaigns-experiment-verdict-no-difference",
        "The difference is within the noise (95% interval {low} to {high}). No winner.",
        { low: arm ? points(arm.low) : "—", high: arm ? points(arm.high) : "—" });
    }

    var lift = { code: "unavailable", message: "" };
    if (incremental && windowComplete && !insufficient) {
      if (incremental.low > 0) {
        lift.code = "incremental-lift";
        lift.message = text("campaigns-experiment-verdict-lift",
          "The holdout confirms {diff} percentage points of incremental lift (95% interval {low} to {high}).",
          { diff: points(incremental.delta), low: points(incremental.low), high: points(incremental.high) });
      } else {
        lift.code = "no-lift";
        lift.message = text("campaigns-experiment-verdict-no-lift",
          "No incremental lift over the holdout (95% interval {low} to {high}).",
          { low: points(incremental.low), high: points(incremental.high) });
      }
    }

    return {
      present: true,
      code: code,
      message: message,
      rows: rows,
      window: { observed_hours: isFinite(observedHours) ? observedHours : 0, required_hours: requiredHours, complete: windowComplete },
      deficits: deficits,
      min_sample: minSample,
      arm: arm,
      incremental: incremental,
      lift: lift
    };
  }

  function formatPoints(value) {
    if (!isFinite(value)) return "0.0";
    return (value * 100).toFixed(1);
  }

  window.CampStudio.experiment = {
    groups: GROUP_KEYS.slice(),
    defaults: {
      weights: { a: DEFAULT_WEIGHTS.a, b: DEFAULT_WEIGHTS.b, holdout: DEFAULT_WEIGHTS.holdout },
      metric: DEFAULT_METRIC,
      windowHours: DEFAULT_WINDOW_HOURS,
      minSample: MIN_SAMPLE_PER_ARM
    },
    definitionOf: definitionOf,
    versionOf: versionOf,
    validateWeights: validateWeights,
    stableHash: fnv1a,
    stableOrder: stableOrder,
    stableOrderIds: uniqueIds,
    quotas: quotas,
    buildPlan: buildPlan,
    diffPlans: diffPlans,
    recheckEligible: recheckEligible,
    rosterHash: rosterHash,
    compare: compare,
    formatPoints: formatPoints,
    t: text
  };
})();
