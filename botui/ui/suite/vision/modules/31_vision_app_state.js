/* #4788 — honest, localized states for Vision upload, review and permissions.
 *
 * Keeps the error/notice copy out of vision.js so every status code maps to a
 * semantic catalog key and the unsupported modes explain themselves before an
 * upload instead of pretending to be a working recognition tab.
 */
(function (global) {
  "use strict";

  var UNSUPPORTED_MODES = { objects: true, damage: true, plates: true };

  function t(key, fallback) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    return text;
  }

  function isUnsupportedMode(mode) {
    return UNSUPPORTED_MODES[String(mode || "").toLowerCase()] === true;
  }

  function modeNotice(mode) {
    if (!isUnsupportedMode(mode)) return "";
    return t("vision-mode-notice-unsupported",
      "Recognition for this mode is not available on this server yet. Upload an image to record verifiable evidence and an explicit unsupported result.");
  }

  function analysisError(status) {
    var code = Number(status);
    if (code === 401) return t("vision-analysis-sign-in", "Sign in to analyze images.");
    if (code === 403) return t("vision-analysis-forbidden",
      "You do not have permission to analyze images.");
    if (code === 400 || code === 415 || code === 422) {
      return t("vision-analysis-invalid-image",
        "The server could not read this file as a supported image.");
    }
    if (code === 413) return t("vision-file-too-large", "File too large (max. 10MB)");
    if (code === 429) return t("vision-analysis-rate-limited",
      "Too many requests. Wait a moment and try again.");
    return t("vision-analysis-failed", "Analysis failed");
  }

  function historyError(code) {
    if (code === "auth") return t("vision-history-sign-in", "Sign in to view your analysis history.");
    if (code === "forbidden") return t("vision-history-forbidden",
      "You do not have permission to view this analysis history.");
    return t("vision-history-load-failed", "Could not load history");
  }

  function reviewError(code) {
    if (code === "auth") return t("vision-review-sign-in", "Sign in to reopen this analysis.");
    if (code === "forbidden") return t("vision-review-forbidden",
      "You do not have permission to reopen this analysis.");
    if (code === "not_found") return t("vision-review-not-found",
      "This analysis run is no longer available.");
    return t("vision-review-load-failed",
      "Could not reopen this analysis. Check your connection and try again.");
  }

  function reviewErrorCode(status) {
    var code = Number(status);
    if (code === 401) return "auth";
    if (code === 403) return "forbidden";
    if (code === 404) return "not_found";
    return "failed";
  }

  global.GBVisionAppState = {
    isUnsupportedMode: isUnsupportedMode,
    modeNotice: modeNotice,
    analysisError: analysisError,
    historyError: historyError,
    reviewError: reviewError,
    reviewErrorCode: reviewErrorCode
  };
})(typeof window !== "undefined" ? window : this);
