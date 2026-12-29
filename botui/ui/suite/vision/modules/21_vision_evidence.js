/* #3521 — verifiable image evidence and the review view's rules.
 *
 * The Vision app must never turn a stored label or a confidence number into a
 * finding. Everything rendered here comes from the bytes the server received:
 * their SHA-256, size, detected container, pixel dimensions and the engine that
 * answered. Legacy rows that only carry the old constant fields render as
 * "no verifiable evidence", never as a recognition result.
 */
(function (global) {
  "use strict";

  var STATUS = {
    idle: { tone: "idle", key: "vision-status-idle", fallback: "Waiting for an image" },
    checking: { tone: "checking", key: "vision-status-checking", fallback: "Checking" },
    unsupported: { tone: "warn", key: "vision-status-unsupported", fallback: "Not supported by this server" },
    rejected: { tone: "danger", key: "vision-status-rejected", fallback: "Not a recognised image" },
    unavailable: { tone: "danger", key: "vision-status-unavailable", fallback: "Analysis unavailable" },
    failed: { tone: "danger", key: "vision-status-failed", fallback: "Analysis failed" },
    completed: { tone: "success", key: "vision-status-completed", fallback: "Analysis completed" },
    empty: { tone: "idle", key: "vision-status-empty", fallback: "No findings reported" },
    unknown: { tone: "idle", key: "vision-status-unknown", fallback: "Not recorded" }
  };

  var KIND = {
    ocr: { key: "vision-tab-ocr", fallback: "OCR", icon: "📝" },
    objects: { key: "vision-tab-objects", fallback: "Object detection", icon: "🔍" },
    damage: { key: "vision-tab-damage", fallback: "Damage analysis", icon: "🔧" },
    plates: { key: "vision-license-plate-recognition", fallback: "License plate recognition", icon: "🚗" },
    barcodes: { key: "vision-tab-barcodes", fallback: "Read codes", icon: "▦" },
    describe: { key: "vision-alt-tab", fallback: "Write alternative text", icon: "✎" }
  };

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

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function statusKey(status) {
    var value = String(status == null ? "" : status).toLowerCase();
    if (value === "") return "unknown";
    return Object.prototype.hasOwnProperty.call(STATUS, value) ? value : "unknown";
  }

  function statusLabel(status) {
    var entry = STATUS[statusKey(status)];
    return t(entry.key, entry.fallback);
  }

  function tone(status) {
    return STATUS[statusKey(status)].tone;
  }

  function kindLabel(kind) {
    var entry = KIND[String(kind || "").toLowerCase()] || {
      key: "vision-analysis-mode", fallback: "Mode", icon: "📄"
    };
    return t(entry.key, entry.fallback);
  }

  function kindIcon(kind) {
    var entry = KIND[String(kind || "").toLowerCase()];
    return entry ? entry.icon : "📄";
  }

  function formatBytes(bytes) {
    var value = Number(bytes);
    if (!Number.isFinite(value) || value < 0) {
      return t("vision-evidence-unavailable", "Not recorded");
    }
    if (value < 1024) return value + " B";
    if (value < 1024 * 1024) return (value / 1024).toFixed(1) + " KB";
    return (value / (1024 * 1024)).toFixed(1) + " MB";
  }

  function dimensionText(evidence) {
    var width = Number(evidence && evidence.width);
    var height = Number(evidence && evidence.height);
    if (!Number.isFinite(width) || !Number.isFinite(height) || width <= 0 || height <= 0) {
      return t("vision-evidence-unavailable", "Not recorded");
    }
    return width + " × " + height + " px";
  }

  function digestMatch(clientDigest, serverDigest) {
    var client = String(clientDigest || "").trim().toLowerCase();
    var server = String(serverDigest || "").trim().toLowerCase();
    if (!client || !server) return "unknown";
    return client === server ? "match" : "mismatch";
  }

  function digestMatchLabel(result) {
    if (result === "match") return t("vision-evidence-matches", "Matches the selected file");
    if (result === "mismatch") return t("vision-evidence-mismatch", "Does not match the selected file");
    return t("vision-evidence-not-compared", "Not compared");
  }

  var EXPLANATIONS = {
    unsupported: {
      key: "vision-explanation-unsupported",
      fallback: "No recognition engine is connected to this tab. The digest, size and dimensions below are the only verified facts; nothing was recognised."
    },
    rejected: {
      key: "vision-explanation-rejected",
      fallback: "The uploaded bytes are not a PNG, JPEG, GIF or WEBP image. No analysis was attempted."
    },
    unavailable: {
      key: "vision-explanation-unavailable",
      fallback: "The vision service is unavailable. Nothing was analysed; the evidence below describes the file the server received."
    },
    failed: {
      key: "vision-explanation-failed",
      fallback: "The request failed before an answer was recorded. The evidence below describes the file the server received."
    },
    completed: {
      key: "vision-explanation-completed",
      fallback: "A recognition engine recorded this run. Only the evidence fields below are treated as facts."
    },
    legacy: {
      key: "vision-explanation-legacy",
      fallback: "This record predates verifiable evidence. Its old label and confidence were not produced by a recognition engine, so they are not displayed."
    }
  };

  function explanationFor(status, capability, evidence) {
    var key = status === "completed" && !evidence ? "legacy" : status;
    if (capability === "invalid_image") key = "rejected";
    var entry = EXPLANATIONS[key];
    return entry ? t(entry.key, entry.fallback) : "";
  }

  function fact(label, value, className) {
    return '<div class="evidence-fact' + (className ? " " + className : "") + '">' +
      "<dt>" + esc(label) + "</dt><dd>" + value + "</dd></div>";
  }

  function renderEvidence(evidence, options) {
    var settings = options || {};
    if (!evidence || typeof evidence !== "object") {
      return '<p class="evidence-empty">' +
        esc(t("vision-evidence-empty", "No verifiable evidence was recorded for this run.")) + "</p>";
    }
    var unavailable = esc(t("vision-evidence-unavailable", "Not recorded"));
    var digest = evidence.sha256
      ? '<code class="evidence-digest">' + esc(evidence.sha256) + "</code>"
      : unavailable;
    var engine = settings.engine || "none";
    var engineText = engine === "none" || engine === ""
      ? t("vision-evidence-engine-none", "None connected")
      : engine;
    var rows = [
      fact(t("vision-evidence-sha256", "SHA-256"), digest, "evidence-fact-digest"),
      fact(t("vision-evidence-bytes", "Size"), esc(formatBytes(evidence.bytes))),
      fact(t("vision-evidence-dimensions", "Dimensions"), esc(dimensionText(evidence))),
      fact(t("vision-evidence-declared-type", "Declared type"), esc(evidence.declared_mime || t("vision-evidence-unavailable", "Not recorded"))),
      fact(t("vision-evidence-detected-type", "Detected type"), esc(evidence.detected_mime || t("vision-evidence-unavailable", "Not recorded"))),
      fact(t("vision-evidence-engine", "Recognition engine"), esc(engineText))
    ];
    if (settings.digestMatch) {
      rows.push(fact(t("vision-evidence-file-match", "File match"),
        esc(digestMatchLabel(settings.digestMatch)), "evidence-fact-" + settings.digestMatch));
    }
    return '<h4 class="evidence-heading">' +
      esc(t("vision-evidence-heading", "Verifiable evidence")) + "</h4>" +
      '<dl class="evidence-facts">' + rows.join("") + "</dl>";
  }

  function formatTime(value) {
    if (!value) return t("vision-evidence-unavailable", "Not recorded");
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    if (typeof global.gbFormatDateTime === "function") return global.gbFormatDateTime(date);
    try { return date.toLocaleString(); } catch (error) { return date.toISOString(); }
  }

  function recordJson(data) {
    var copy = {};
    ["id", "kind", "status", "capability", "engine", "evidence", "parameters", "created_at"]
      .forEach(function (key) {
        if (data && data[key] != null) copy[key] = data[key];
      });
    try { return JSON.stringify(copy, null, 2); } catch (error) { return ""; }
  }

  function renderRawRecord(data) {
    var json = recordJson(data);
    if (!json) return "";
    return "<details class=\"vision-raw\"><summary>" +
      esc(t("vision-evidence-raw", "Server record")) + "</summary><pre>" +
      esc(json) + "</pre></details>";
  }

  function findingsFor(record) {
    var candidates = [
      record && record.findings,
      record && record.results,
      record && record.detections
    ];
    var empty = null;
    for (var index = 0; index < candidates.length; index += 1) {
      if (!Array.isArray(candidates[index])) continue;
      if (candidates[index].length) return candidates[index];
      if (!empty) empty = candidates[index];
    }
    return empty || [];
  }

  function renderFindings(record) {
    var items = findingsFor(record);
    if (!Array.isArray(items) || !items.length) return "";
    return '<h4 class="evidence-heading">' +
      esc(t("vision-results", "Results")) + "</h4><ul class=\"vision-findings\">" +
      items.map(function (item) {
        var label = item && (item.label || item.text || item.type) || t("vision-item-label", "Finding");
        var region = item && (item.region || item.bounding_box || item.bbox);
        var regionText = "";
        if (region != null) {
          try { regionText = typeof region === "string" ? region : JSON.stringify(region); }
          catch (error) { regionText = ""; }
        }
        var confidence = item && item.confidence != null ? Number(item.confidence) : NaN;
        if (Number.isFinite(confidence) && confidence > 0 && confidence <= 1) confidence *= 100;
        var confidenceLabel = Number.isFinite(confidence) && confidence >= 0 && confidence <= 100
          ? " · " + confidence.toFixed(1) + "%" : "";
        return "<li><strong>" + esc(label) + "</strong>" +
          confidenceLabel +
          (regionText ? " · " + esc(t("vision-region", "Region")) + ": " + esc(regionText) : "") +
          "</li>";
      }).join("") + "</ul>";
  }

  function isSample(record) {
    return record.parameters && record.parameters.source === "sample-fixture";
  }

  function samplePrefix(record) {
    return isSample(record) ? esc(t("sample-workday-sample", "Sample")) + " · " : "";
  }

  function renderTextReview(record) {
    var text = record && record.text;
    if (!text && record && record.evidence) text = record.evidence.ocr_text;
    if (typeof text !== "string" || !text.trim()) return "";
    return '<section class="vision-text-review" aria-labelledby="vision-text-review-heading">' +
      '<div class="vision-text-review-head"><h4 id="vision-text-review-heading" class="evidence-heading">' +
      samplePrefix(record) + esc(t("vision-recognized-text", "Recognized text")) + "</h4>" +
      '<div class="vision-text-review-actions">' +
      '<button type="button" class="btn btn-sm" id="visionCopySelection">' +
      esc(t("vision-copy-selection", "Copy selection")) + "</button>" +
      '<button type="button" class="btn btn-sm" id="visionCopyAll">' +
      esc(t("vision-copy-all", "Copy all")) + "</button>" +
      '<button type="button" class="btn btn-sm" id="visionRevertText">' +
      esc(t("vision-revert-text", "Revert")) + "</button></div></div>" +
      '<textarea id="visionRecognizedText" class="recognized-text" rows="12" spellcheck="true"' +
      ' data-original-text="' + esc(text) + '">' + esc(text) + "</textarea></section>";
  }

  function renderAnalysis(data, options) {
    var record = data || {};
    var status = statusKey(record.status);
    // History infers an engine from stored text, including prewritten sample text.
    // Keep the original response intact in the expandable server record.
    var sample = isSample(record);
    var engine = sample ? "none" : record.engine || "none";
    var html = '<div class="vision-outcome" data-status="' + status + '">' +
      '<div class="vision-outcome-head"><span class="status-pill ' + tone(status) + '">' +
      samplePrefix(record) + esc(statusLabel(status)) + "</span>" +
      (record.kind ? '<span class="vision-outcome-kind">' + esc(kindLabel(record.kind)) + "</span>" : "") +
      "</div>";
    var explanation = sample && status === "completed" ? "" :
      explanationFor(status, record.capability, record.evidence);
    if (explanation) {
      html += '<p class="vision-explanation" role="status" aria-live="polite">' +
        esc(explanation) + "</p>";
    }
    html += renderEvidence(record.evidence, {
      engine: engine,
      digestMatch: options && options.digestMatch
    });
    html += renderTextReview(record);
    html += renderFindings(record);
    var facts = [];
    if (record.parameters && record.parameters.filename) {
      facts.push(fact(t("vision-evidence-filename", "File"), esc(record.parameters.filename)));
    }
    if (record.created_at) {
      facts.push(fact(t("vision-evidence-recorded-at", "Recorded"), esc(formatTime(record.created_at))));
    }
    if (facts.length) html += '<dl class="evidence-facts evidence-record">' + facts.join("") + "</dl>";
    html += renderRawRecord(record);
    return html + "</div>";
  }

  function renderHistoryItem(item, selected) {
    var record = item || {};
    var status = statusKey(record.status);
    var digest = record.evidence && record.evidence.sha256
      ? String(record.evidence.sha256).slice(0, 12)
      : t("vision-evidence-unavailable", "Not recorded");
    var bytes = record.evidence && record.evidence.bytes != null
      ? formatBytes(record.evidence.bytes) : "";
    return '<div class="history-item' + (selected ? " selected" : "") + '" data-review-id="' +
      esc(record.id) + '" tabindex="0" role="button" aria-pressed="' + (selected ? "true" : "false") + '">' +
      '<div class="history-thumb" aria-hidden="true">' + esc(kindIcon(record.kind)) + "</div>" +
      '<div class="history-info"><div class="history-type">' + samplePrefix(record) + esc(kindLabel(record.kind)) + "</div>" +
      (record.parameters && record.parameters.filename
        ? '<div class="history-file">' + esc(record.parameters.filename) + "</div>" : "") +
      '<div class="history-time">' + esc(formatTime(record.created_at)) + "</div>" +
      '<div class="history-count"><span class="status-pill ' + tone(status) + '">' +
      esc(statusLabel(status)) + '</span> <code class="history-digest">' + esc(digest) + "</code>" +
      (bytes ? " · " + esc(bytes) : "") + "</div></div></div>";
  }

  function historyRows(items) {
    return Array.isArray(items) ? items.filter(function (item) {
      return !!item && typeof item === "object" && !Array.isArray(item) &&
        ((typeof item.id === "string" && item.id.trim() !== "") || Number.isFinite(item.id));
    }) : [];
  }

  function renderHistory(items, options) {
    var list = historyRows(items);
    if (!list.length) {
      return '<div class="empty-state">' +
        esc(t("vision-review-empty", "No analysis runs recorded yet.")) + "</div>";
    }
    var selectedId = options && options.selectedId != null ? String(options.selectedId) : "";
    return list.map(function (item) {
      var selected = selectedId !== "" && String(item.id) === selectedId;
      return renderHistoryItem(item, selected);
    }).join("");
  }

  function sha256Hex(buffer) {
    if (!buffer || !global.crypto || !global.crypto.subtle) return Promise.resolve("");
    return global.crypto.subtle.digest("SHA-256", buffer).then(function (digest) {
      return Array.prototype.map.call(new Uint8Array(digest), function (byte) {
        return ("0" + byte.toString(16)).slice(-2);
      }).join("");
    }).catch(function () { return ""; });
  }

  global.GBVisionEvidence = {
    STATUS: STATUS,
    statusKey: statusKey,
    statusLabel: statusLabel,
    tone: tone,
    kindLabel: kindLabel,
    kindIcon: kindIcon,
    formatBytes: formatBytes,
    dimensionText: dimensionText,
    digestMatch: digestMatch,
    digestMatchLabel: digestMatchLabel,
    explanationFor: explanationFor,
    renderEvidence: renderEvidence,
    renderTextReview: renderTextReview,
    findingsFor: findingsFor,
    renderAnalysis: renderAnalysis,
    renderHistoryItem: renderHistoryItem,
    historyRows: historyRows,
    renderHistory: renderHistory,
    sha256Hex: sha256Hex
  };
})(window);
