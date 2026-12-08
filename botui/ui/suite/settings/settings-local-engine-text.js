"use strict";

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

  // The server writes a start refusal as `"<code>: <detail>"` (start_failure.rs:64),
  // while the install job reports the bare code in its own field.
  function codeOf(raw) {
    var text = String(raw == null ? "" : raw).trim();
    if (!text) return "";
    var cut = text.indexOf(":");
    var head = (cut > 0 ? text.slice(0, cut) : text).trim();
    return /^[a-z][a-z0-9_]*$/.test(head) ? head : "";
  }

  // Codes a refused local start answers with: engine_guard.rs:42-86,
  // start_failure.rs:13-19 and runtime_restart.rs:48-57.
  var START = {
    engine_integrity_failed: ["settings-engine-fail-integrity", "The engine files changed since the install, so it was not started. Reinstall the local engine."],
    engine_install_failed: ["settings-engine-fail-install", "The local engine could not be installed. Check the internet connection and try again."],
    engine_in_use: ["settings-engine-fail-in-use", "The engine in use could not be stopped for the swap. Close other programs that use the local model and try again."],
    engine_new_failed: ["settings-engine-fail-new", "The new engine could not start the model in use. The previous engine was restored."],
    engine_too_old: ["settings-engine-start-too-old", "The engine is older than this model. Update the local engine and start it again."],
    not_enough_memory: ["settings-engine-start-memory", "There is not enough free memory for this model. Pick a smaller one on this page."],
    model_not_found: ["settings-engine-start-missing", "The model file is missing on this computer. Download it again and start it."],
    model_file_not_found: ["settings-engine-start-missing", "The model file is missing on this computer. Download it again and start it."],
    not_local_mode: ["settings-engine-start-no-model", "Choose a model on this computer first, then start it again."]
  };

  /** Why a local model did not start, with the code that named it. */
  function startErrorText(raw) {
    var code = codeOf(raw);
    var entry = START[code];
    var text = entry
      ? t(entry[0], entry[1])
      : t("settings-engine-model-failed", "The local model could not start.");
    return code ? text + " (" + code + ")" : text;
  }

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
    codeOf: codeOf,
    errorText: errorText,
    startErrorText: startErrorText,
    failureText: failureText,
    stageText: stageText,
    blockedText: blockedText
  };
})();
