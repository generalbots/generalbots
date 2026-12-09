"use strict";

// Start the chosen local model from Settings (#3087).
//
// The engine card (settings-local-engine.js) owns install, update and the
// file check. This module adds the two things it cannot do: load the model the
// engine will serve, and name the code the server answers with when the start
// is refused, so a changed engine file blocks the start instead of falling
// back to another engine.
//
// Ported from the gblite assistant shell:
//   assistant/modules/10b_settings_model_local.js:222-246 (restart the model,
//     POST /api/llm/local/restart — on_device_ai/mod.rs:69,
//     runtime_restart.rs:33-57)
//   assistant/modules/10b_settings_model_local.js:61-63 ("Model loaded: %m";
//     GET /api/llm/config → local_runtime.loaded_model, model_config/mod.rs:421)

(function () {
  var ENGINE = window.GBLocalEngine;
  var TXT = window.GBLocalEngineText;
  if (!ENGINE || !TXT || typeof ENGINE.onStatus !== "function") return;

  var probed = "";
  var state = { status: null, job: null, busy: false, loaded: "" };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function el(id) {
    return document.getElementById(id);
  }

  function say(message, isError) {
    var node = el("oda-engine-status");
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
    node.textContent = message || "";
  }

  // ── which model the engine really loaded ────────────────────────────────
  function shortName(file) {
    return String(file || "").replace(/\.gguf$/i, "");
  }

  function showLoaded(file) {
    var node = el("oda-engine-loaded");
    if (!node) return;
    var name = shortName(file);
    state.loaded = name;
    node.hidden = !name;
    node.textContent = name
      ? t("settings-engine-loaded", "Model loaded: { $model }", { model: name })
      : "";
  }

  function probeLoaded(status) {
    var st = status || {};
    var key = (st.installed ? "1" : "0") + (st.runtime_reachable ? "1" : "0");
    if (key === probed) return;
    probed = key;
    if (key !== "11") {
      showLoaded("");
      return;
    }
    ENGINE.json("/api/llm/config").then(function (cfg) {
      var runtime = (cfg && cfg.local_runtime) || {};
      showLoaded(runtime.loaded_model || "");
    }).catch(function (error) {
      // Not fatal: the card still reports the engine state without the model.
      window.gbLogError ? gbLogError(error, "settings-local-engine-model:probe") : console.warn(error);
      showLoaded("");
    });
  }

  // ── the action ─────────────────────────────────────────────────────────
  function setBusy(value) {
    state.busy = !!value;
    var button = el("oda-engine-start");
    if (button) button.disabled = !!value;
  }

  function start() {
    if (state.busy) return Promise.resolve(null);
    setBusy(true);
    say(t("settings-engine-starting", "Starting the local model…"));
    return ENGINE.json("/api/llm/local/restart", { method: "POST" }).then(function () {
      say(t("settings-engine-start-ok", "The local model is running."));
      probed = "";
      return ENGINE.load();
    }).catch(function (error) {
      // `"<code>: <detail>"` from runtime_restart.rs:53-57; the sentence names
      // the code, and reloading the card turns a changed engine file into the
      // "Files changed" state with its Reinstall action.
      say(TXT.startErrorText(error && error.message), true);
      probed = "";
      return ENGINE.load();
    }).then(function (result) {
      setBusy(false);
      return result;
    });
  }

  // ── render the action next to the states the engine card shows ──────────
  function sync() {
    var st = state.status || {};
    var job = state.job;
    var installing = !!st.installing || !!(job && job.state === "running");
    var button = el("oda-engine-start");
    if (!button) return;
    // Integrity failures must block model start until the engine is repaired.
    // The card already exposes the reinstall action for this state.
    var visible = !!st.installed && !installing && !st.engine_damaged && !st.install_blocked;
    button.hidden = !visible;
    if (visible) {
      button.removeAttribute("data-i18n");
      button.textContent = st.runtime_reachable
        ? t("settings-engine-start-again", "Start the local model again")
        : t("settings-engine-start", "Start the local model");
    }
    button.disabled = state.busy;
  }

  ENGINE.onStatus(function (status, job) {
    state.status = status || {};
    state.job = job || null;
    sync();
    probeLoaded(state.status);
  });

  function onClick(event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (!target.closest("#oda-engine-start")) return;
    event.preventDefault();
    start();
  }

  document.addEventListener("click", onClick);

  window.GBLocalEngineModel = {
    start: start,
    startErrorText: TXT.startErrorText,
    codeOf: TXT.codeOf,
    state: state
  };
})();
