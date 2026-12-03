"use strict";

// Settings → On-device AI: the words and numbers the local engine card prints
// (#3087). Kept apart from the job controller so each file stays small; every
// user-facing string comes from the catalogue through gbT.
(function () {
  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function fmtBytes(bytes) {
    var value = Number(bytes) || 0;
    if (value >= 1024 * 1024 * 1024) return (value / (1024 * 1024 * 1024)).toFixed(1) + " GB";
    if (value >= 1024 * 1024) return (value / (1024 * 1024)).toFixed(0) + " MB";
    return value + " B";
  }

  function fmtElapsed(ms) {
    var total = Math.max(0, Math.round((Number(ms) || 0) / 1000));
    if (total < 60) return total + "s";
    if (total < 3600) return Math.floor(total / 60) + "m " + (total % 60) + "s";
    return Math.floor(total / 3600) + "h " + Math.floor((total % 3600) / 60) + "m";
  }

  // The failure codes the install/update job and a refused start report.
  var CODES = {
    engine_in_use: ["settings-engine-fail-in-use", "The engine in use could not be stopped for the swap. Close other programs that use the local model and try again."],
    engine_download_failed: ["settings-engine-fail-download", "The new engine download failed. The previous engine is still installed."],
    engine_new_failed: ["settings-engine-fail-new", "The new engine could not start the model in use. The previous engine was restored."],
    engine_install_failed: ["settings-engine-fail-install", "The local engine could not be installed. Check the internet connection and try again."],
    engine_integrity_failed: ["settings-engine-fail-integrity", "The engine files changed since the install, so it was not started. Reinstall the local engine."]
  };

  function errorText(code) {
    var key = String(code || "");
    if (CODES[key]) return t(CODES[key][0], CODES[key][1]);
    return (
      t("settings-engine-fail-generic", "The engine install failed.") +
      (key ? " (" + key + ")" : "")
    );
  }

  // The mapped sentence plus the reason the last attempt reported (the same
  // text the server logged: the attempt label and a short cause).
  function failureText(job) {
    var text = errorText(job && job.code);
    var reason = job && job.attempt_reason ? String(job.attempt_reason) : "";
    if (!reason) return text;
    return text + " " + t(
      "settings-engine-fail-reason",
      "Last attempt: { $reason }",
      { reason: reason }
    );
  }

  var STAGES = {
    stopping: ["settings-engine-stage-stopping", "Stopping the engine in use…"],
    downloading: ["settings-engine-stage-downloading", "Downloading and installing the engine…"],
    starting: ["settings-engine-stage-starting", "Starting the model with the new engine…"]
  };

  function stageText(job) {
    var stage = job && job.stage ? STAGES[job.stage] : null;
    if (!stage) return t("settings-engine-stage-downloading", "Downloading and installing the engine…");
    return t(stage[0], stage[1]);
  }

  function blockedText(reason) {
    var text = String(reason || "");
    if (/already running/i.test(text)) {
      return t("settings-engine-blocked-running", "An install is already running. Wait for it to finish.");
    }
    if (/disk space/i.test(text)) {
      return t("settings-engine-blocked-disk", "Not enough disk space: at least 500 MB is needed.");
    }
    return t("settings-engine-blocked", "The install cannot start: { $reason }", { reason: text });
  }

  window.GBLocalEngineText = {
    fmtBytes: fmtBytes,
    fmtElapsed: fmtElapsed,
    errorText: errorText,
    failureText: failureText,
    stageText: stageText,
    blockedText: blockedText
  };
})();
