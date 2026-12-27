// #4271 — shared authoring and display helpers for key results.
// Parsing accepts both pt-BR decimal comma and English decimal dot while
// keeping blank distinct from zero (blank -> null, "0" -> 0). Scores are the
// server grade values; when a grade is missing the UI labels it instead of
// recomputing a misleading ratio.
(function (app) {
  "use strict";

  function parseDecimalInput(raw) {
    if (typeof raw === "number") return Number.isFinite(raw) ? raw : null;
    if (raw === null || raw === undefined) return null;
    var text = String(raw).trim().replace(/[\s\u00a0]/g, "");
    if (!text || !/^[+-]?[0-9.,]+$/.test(text)) return null;
    var sign = "";
    if (text.charAt(0) === "+" || text.charAt(0) === "-") {
      sign = text.charAt(0) === "-" ? "-" : "";
      text = text.slice(1);
    }
    if (!text || !/[0-9]/.test(text)) return null;
    var lastComma = text.lastIndexOf(",");
    var lastDot = text.lastIndexOf(".");
    var hasBothSeparators = lastComma !== -1 && lastDot !== -1;
    var decimal = "";
    if (hasBothSeparators) {
      decimal = lastComma > lastDot ? "," : ".";
    } else if (lastComma !== -1) {
      decimal = ",";
    } else if (lastDot !== -1) {
      decimal = ".";
    }
    var normalized;
    if (!decimal) {
      normalized = text;
    } else {
      var parts = text.split(decimal);
      if (parts.length > 2) {
        if (parts[parts.length - 1].length !== 3) return null;
        normalized = parts.join("");
      } else {
        var integerPart = parts[0];
        if (hasBothSeparators) {
          var grouping = decimal === "," ? "\\." : ",";
          var groupingPattern = new RegExp("^[0-9]{1,3}(" + grouping + "[0-9]{3})+$");
          if (!groupingPattern.test(integerPart)) return null;
        }
        var integer = integerPart.replace(/[.,]/g, "");
        var fraction = parts[1];
        if (!fraction) return null;
        normalized = integer + "." + fraction;
      }
    }
    var value = Number(sign + normalized);
    return Number.isFinite(value) ? value : null;
  }

  function formatDecimalInput(value) {
    if (value === null || value === undefined || value === "") return "";
    var number = typeof value === "number" ? value : parseDecimalInput(value);
    return number === null ? String(value) : String(number);
  }

  function numberOrNull(value) {
    if (typeof value === "number") return Number.isFinite(value) ? value : null;
    if (typeof value === "string" && value.trim() !== "") return parseDecimalInput(value);
    return null;
  }

  function keyResultScore(kr) {
    if (!kr) return null;
    var score = numberOrNull(kr.score);
    if (score === null) return null;
    return Math.max(0, Math.min(1, score));
  }

  function keyResultScorePercent(kr) {
    var score = keyResultScore(kr);
    if (score === null) return null;
    return Math.round(score * 10000) / 100;
  }

  function formatPercentValue(value) {
    if (typeof value !== "number" || !Number.isFinite(value)) return "";
    return String(Math.round(value * 100) / 100);
  }

  function keyResultScoreText(kr) {
    var percent = keyResultScorePercent(kr);
    return percent === null ? "" : formatPercentValue(percent) + "%";
  }

  function keyResultContributionPercent(kr) {
    if (!kr) return null;
    var contribution = numberOrNull(kr.contribution);
    if (contribution === null) return null;
    return Math.round(contribution * 10000) / 100;
  }

  function scoringTypeLabel(scoringType) {
    var mode = String(scoringType || "linear").toLowerCase();
    var labels = {
      linear: app.t("goals-key-result-scoring-linear", "Higher is better (linear)"),
      inverse: app.t("goals-key-result-scoring-inverse", "Lower is better (inverse)"),
      percentage: app.t("goals-key-result-scoring-percentage", "Percentage of target"),
      binary: app.t("goals-key-result-scoring-binary", "Binary (reached or not)"),
    };
    return labels[mode] || labels.linear;
  }

  Object.assign(app, {
    parseDecimalInput,
    formatDecimalInput,
    keyResultScore,
    keyResultScorePercent,
    formatPercentValue,
    keyResultScoreText,
    keyResultContributionPercent,
    scoringTypeLabel,
  });
})(window.__gbGoals = window.__gbGoals || {});
