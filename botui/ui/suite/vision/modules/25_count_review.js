/* #4061 — reviewed totals for the carton counter.
 *
 * Proposed, accepted and expected numbers stay distinct. `proposed` is `null`
 * when no detector answered, so manual mode never reports "0 suggestions". A
 * count is reconciled only when nothing is pending, no duplicate marker inflates
 * the total and the unique accepted total equals the expected quantity.
 */
(function (global) {
  "use strict";

  var api = global.GBVisionCount || (global.GBVisionCount = {});
  var STATE = api.STATE;

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function groupsOf(markers, keyOf) {
    var groups = {};
    markers.forEach(function (marker) {
      var key = keyOf(marker);
      if (!groups[key]) groups[key] = [];
      groups[key].push(marker.id);
    });
    return Object.keys(groups).map(function (key) { return groups[key]; })
      .filter(function (ids) { return ids.length > 1; });
  }

  function counts(session) {
    if (!session) return null;
    var pending = session.markers.filter(function (marker) { return marker.state === STATE.suggested; });
    var accepted = session.markers.filter(function (marker) { return marker.state === STATE.accepted; });
    var rejected = session.markers.filter(function (marker) { return marker.state === STATE.rejected; });
    var uniqueAccepted = {};
    accepted.forEach(function (marker) {
      if (!uniqueAccepted[api.keyOf(marker)]) uniqueAccepted[api.keyOf(marker)] = marker.id;
    });
    var acceptedUnique = Object.keys(uniqueAccepted).length;
    var duplicates = groupsOf(accepted, api.keyOf);
    var expected = session.expectedQuantity;
    var difference = pending.length === 0 && expected != null ? acceptedUnique - expected : null;
    return {
      detectionAvailable: session.detectionAvailable,
      accepted: acceptedUnique,
      acceptedMarkers: accepted.length,
      suggested: pending.length,
      rejected: rejected.length,
      proposed: session.detectionAvailable ? pending.length : null,
      expected: expected,
      difference: difference,
      duplicates: duplicates,
      suggestedDuplicates: groupsOf(pending, api.keyOf),
      reconciled: pending.length === 0 && expected != null && difference === 0 && duplicates.length === 0
    };
  }

  function unresolved(session) {
    var summary = counts(session);
    if (!summary) return null;
    var missing = summary.expected == null ? 0 : Math.max(0, summary.expected - summary.accepted);
    return {
      pending: summary.suggested,
      duplicates: summary.duplicates.length,
      missing: missing,
      total: summary.suggested + summary.duplicates.length + missing
    };
  }

  function resolutionLine(summary) {
    if (!summary) return "";
    if (summary.suggested > 0) {
      return t("vision-count-receipt-pending", "Pending review: {count} unreviewed", { count: summary.suggested });
    }
    if (summary.reconciled) {
      return t("vision-count-receipt-reconciled", "Reconciled: {accepted} reviewed of {expected} expected", {
        accepted: summary.accepted, expected: summary.expected
      });
    }
    if (summary.expected == null) {
      return t("vision-count-receipt-no-expected", "Expected quantity is not set; the count is not reconciled.");
    }
    return t("vision-count-receipt-mismatch", "Not reconciled: {accepted} reviewed of {expected} expected", {
      accepted: summary.accepted, expected: summary.expected
    });
  }

  function summaryText(session) {
    if (!session) return "";
    if (!session.detectionAvailable) {
      return t("vision-count-manual-mode", "Manual marking — automatic detection is unavailable.");
    }
    return resolutionLine(counts(session));
  }

  function receipt(session) {
    if (!session) return "";
    var summary = counts(session);
    var lines = [
      t("vision-count-receipt-title", "Delivery count receipt"),
      t("vision-count-source", "Source") + ": " + (session.sourceId || t("vision-count-not-set", "Not set")),
      t("vision-count-expected", "Expected quantity") + ": " +
        (summary.expected == null ? t("vision-count-not-set", "Not set") : summary.expected),
      t("vision-count-accepted", "Reviewed markers") + ": " + summary.accepted,
      summary.detectionAvailable
        ? t("vision-count-proposed", "Unreviewed suggestions") + ": " + summary.suggested
        : t("vision-count-detection-unavailable", "Automatic detection is unavailable — mark items manually."),
      t("vision-count-duplicates", "Duplicate markers") + ": " + summary.duplicates.length,
      resolutionLine(summary)
    ];
    if (summary.suggested > 0 && summary.suggestedDuplicates.length) {
      lines.push(t("vision-count-receipt-pending-duplicates", "Possible duplicate suggestions: {count}", {
        count: summary.suggestedDuplicates.length
      }));
    }
    if (summary.duplicates.length) {
      lines.push(t("vision-count-receipt-duplicates", "Duplicate accepted markers: {count}", {
        count: summary.duplicates.length
      }));
    }
    var missing = summary.expected == null ? 0 : Math.max(0, summary.expected - summary.accepted);
    if (missing) {
      lines.push(t("vision-count-receipt-missing", "Expected but unmarked: {count}", { count: missing }));
    }
    lines.push(t("vision-count-receipt-no-stock", "No stock or order was changed."));
    return lines.join("\n");
  }

  api.counts = counts;
  api.unresolved = unresolved;
  api.summaryText = summaryText;
  api.receipt = receipt;
})(window);
