"use strict";

// Settings → On-device AI: the local engine card (#3087).
//
// The gblite assistant shell installs and verifies the engine that runs local
// models (SHA-256 manifest, CUDA-then-CPU builds, reinstall after a failed
// verification). This module brings the same honest states to the classic
// Settings shell: not installed, installing, stalled, ready, update available,
// files changed (integrity) and failed, each with the server code and an
// install/reinstall action.
//
// Routes (botsettings::model_config::local_runtime):
//   GET  /api/llm/runtime/status
//   POST /api/llm/runtime/verify
//   POST /api/llm/runtime/install
//   GET  /api/llm/runtime/jobs/{id}
(function () {
  var POLL_MS = 2000;
  // A job that has been "running" for this long with no stage change is shown
  // as stalled. The engine job reports a stage, not bytes, so this is a hint:
  // the copy says it may still be running rather than claiming it stopped.
  var STALLED_MS = 20 * 60 * 1000;

  var state = { status: null, job: null, timer: null, pollId: "", busy: false, loading: null };

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function el(id) {
    return document.getElementById(id);
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function token() {
    if (typeof window.getGBAccessToken === "function") {
      var value = window.getGBAccessToken();
      if (value) return value;
    }
    return (
      localStorage.getItem("gb-access-token") ||
      sessionStorage.getItem("gb-access-token") ||
      localStorage.getItem("management_token") ||
      ""
    );
  }

  function json(path, options) {
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) headers.Authorization = "Bearer " + value;
    return fetch(path, Object.assign({ headers: headers }, options || {})).then(function (response) {
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (!response.ok) {
          var err = new Error(body.error || "HTTP " + response.status);
          err.status = response.status;
          throw err;
        }
        return body;
      });
    });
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

  function say(message, isError) {
    var node = el("oda-engine-status");
    if (!node) return;
    node.setAttribute("role", isError ? "alert" : "status");
    node.setAttribute("aria-live", isError ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
    node.textContent = message || "";
  }

  function setState(label, tone) {
    var node = el("oda-engine-state");
    if (!node) return;
    node.removeAttribute("data-i18n");
    node.textContent = label;
    node.setAttribute("data-tone", tone || "muted");
  }

  function setButton(button, label, visible) {
    if (!button) return;
    button.hidden = !visible;
    if (!visible) return;
    button.removeAttribute("data-i18n");
    button.textContent = label;
  }

  function render(status) {
    state.status = status || {};
    var st = state.status;
    if (!el("oda-engine-card")) return;

    var job = st.install_job || state.job || null;
    var installing = !!(st.installing && job) || !!(job && job.state === "running");
    var elapsed = job && job.elapsed_ms ? job.elapsed_ms : 0;
    var stalled = installing && elapsed > STALLED_MS;
    var failed = !installing && !!(job && job.state === "failed");
    var blocked = String(st.install_blocked || "");
    var info = st.install_info || {};
    var size = fmtBytes(info.download_size_bytes);
    var host = info.download_host || "github.com";
    var build = st.available_build || st.build || "";
    var html = "";

    if (installing) {
      setState(
        stalled
          ? t("settings-engine-state-stalled", "Stalled")
          : t(
              job && job.update ? "settings-engine-state-updating" : "settings-engine-state-installing",
              job && job.update ? "Updating" : "Installing"
            ),
        "busy"
      );
      html += '<p class="oda-muted">' + esc(stalled
        ? t("settings-engine-stalled-hint", "The install has not finished after { $elapsed }. It may still be running in the background; reload the page to check again.", { elapsed: fmtElapsed(elapsed) })
        : t("settings-engine-started", "The install started. It continues even if you leave this page.")) + "</p>";
    } else if (failed) {
      setState(t("settings-engine-state-failed", "Install failed"), "warn");
    } else if (!st.installed) {
      setState(t("settings-engine-state-not-installed", "Not installed"), "muted");
      html += '<p class="oda-muted">' + esc(t(
        "settings-engine-needed",
        "Needed to run models on this computer. A download of about { $size } from { $host }.",
        { size: size, host: host }
      )) + "</p>";
    } else if (st.engine_damaged) {
      setState(t("settings-engine-state-damaged", "Files changed"), "warn");
      html += '<p class="oda-warn">' + esc(t(
        "settings-engine-damaged-hint",
        "The engine files changed since the install. Reinstall it to use local models."
      )) + "</p>";
    } else if (st.update_available) {
      setState(t("settings-engine-state-update", "Update available"), "warn");
      html += '<p class="oda-muted">' + esc(t(
        "settings-engine-update-hint",
        "A newer version of the engine is available ({ $build }). Recent models only open with it. A download of about { $size } from { $host }.",
        { build: build || "—", size: size, host: host }
      )) + "</p>";
    } else {
      var running = !!st.runtime_reachable;
      setState(
        t(running ? "settings-engine-state-running" : "settings-engine-state-stopped",
          running ? "Running" : "Installed, stopped"),
        "ok"
      );
      html += '<p class="oda-muted">' + esc(t(
        running ? "settings-engine-running-hint" : "settings-engine-stopped-hint",
        running
          ? "The engine is running."
          : "Installed. It starts when you choose a model on this computer."
      )) + "</p>";
      if (st.build) {
        html += '<p class="oda-muted">' + esc(t(
          "settings-engine-build",
          "Engine version: { $build }",
          { build: st.build }
        )) + "</p>";
      }
    }

    if (failed && job) {
      html += '<p class="oda-warn">' + esc(errorText(job.code)) +
        (job.code ? ' <span class="oda-muted">(' + esc(job.code) + ")</span>" : "") + "</p>";
    }
    if (blocked && !installing) {
      html += '<p class="oda-warn">' + esc(blockedText(blocked)) + "</p>";
    }

    var body = el("oda-engine-body");
    if (body) body.innerHTML = html || '<p class="oda-muted">' + esc(t(
      "settings-engine-state-running",
      "Running"
    )) + "</p>";

    var progress = el("oda-engine-progress");
    if (progress) progress.hidden = !installing;
    if (installing) {
      var stageNode = el("oda-engine-stage");
      if (stageNode) {
        stageNode.textContent = t(
          "settings-engine-progress",
          "{ $stage } · { $elapsed }",
          { stage: stageText(job), elapsed: fmtElapsed(elapsed) }
        );
      }
      var bar = el("oda-engine-bar");
      var total = job && job.bytes_total ? job.bytes_total : 0;
      var percent = total > 0 ? Math.min(100, Math.round((job.bytes_done / total) * 100)) : 0;
      if (bar) {
        bar.parentNode.classList.toggle("is-indeterminate", percent === 0);
        bar.style.width = percent > 0 ? percent + "%" : "";
      }
    }

    var actions = el("oda-engine-actions");
    if (actions) actions.hidden = installing;
    var button = el("oda-engine-install");
    var primary = "";
    if (!st.installed) {
      primary = t("settings-engine-install", "Install the local engine");
    } else if (failed) {
      primary = t(st.update_available ? "settings-engine-update" : "settings-engine-reinstall",
        st.update_available ? "Update the local engine" : "Reinstall the local engine");
    } else if (st.engine_damaged) {
      primary = t("settings-engine-reinstall", "Reinstall the local engine");
    } else if (st.update_available) {
      primary = t("settings-engine-update", "Update the local engine");
    }
    setButton(button, primary, !installing && !!primary);
    if (button) button.disabled = !!blocked || state.busy;
    var verifyButton = el("oda-engine-verify");
    setButton(
      verifyButton,
      t("settings-engine-verify", "Verify files"),
      !!st.installed && !installing
    );
    if (verifyButton) verifyButton.disabled = state.busy;
  }

  function stopPoll() {
    if (state.timer) {
      clearInterval(state.timer);
      state.timer = null;
    }
    state.pollId = "";
  }

  function tick(jobId) {
    if (!el("oda-engine-card")) {
      stopPoll();
      return;
    }
    json("/api/llm/runtime/jobs/" + encodeURIComponent(jobId)).then(function (job) {
      state.job = job;
      render(state.status || {});
      if (job.state !== "running") {
        stopPoll();
        state.job = null;
        load();
      }
    }).catch(function () {
      // A newer job replaced this one, or the server restarted: read the status.
      stopPoll();
      load();
    });
  }

  function poll(jobId) {
    if (state.timer && state.pollId === jobId) return;
    stopPoll();
    state.pollId = jobId;
    state.timer = setInterval(function () {
      tick(jobId);
    }, POLL_MS);
    tick(jobId);
  }

  function load() {
    if (!el("oda-engine-card")) return Promise.resolve(null);
    if (state.loading) return state.loading;
    state.loading = json("/api/llm/runtime/status").then(function (status) {
      render(status);
      var job = status && status.install_job;
      if (status && status.installing && job && job.job_id) poll(job.job_id);
      return status;
    }).catch(function (error) {
      setState(t("settings-engine-state-failed", "Install failed"), "warn");
      var body = el("oda-engine-body");
      if (body) {
        body.innerHTML = '<p class="oda-warn">' + esc(t(
          "settings-engine-load-failed",
          "Cannot read the local engine state: { $error }",
          { error: error.message }
        )) + "</p>";
      }
      return null;
    }).then(function (result) {
      state.loading = null;
      return result;
    });
    return state.loading;
  }

  function ask(message, onYes) {
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      window.GBModal.confirm(
        message,
        t("settings-engine-confirm-title", "Local engine"),
        onYes,
        function () {}
      );
      return;
    }
    onYes();
  }

  function startInstall() {
    if (state.busy) return;
    state.busy = true;
    var button = el("oda-engine-install");
    if (button) button.disabled = true;
    say(t("settings-engine-started", "The install started. It continues even if you leave this page."));
    json("/api/llm/runtime/install", { method: "POST" }).then(function (body) {
      if (!body || !body.job_id) {
        say(t("settings-engine-start-failed", "The install could not start ({ $code }).", { code: "no_job" }), true);
        return;
      }
      return load().then(function () {
        poll(body.job_id);
      });
    }).catch(function (error) {
      var code = String(error.message || "unreachable");
      if (code === "already_installed") {
        say(t("settings-engine-fail-already", "The local engine is already installed."));
        load();
        return;
      }
      say(t("settings-engine-start-failed", "The install could not start ({ $code }).", { code: code }), true);
    }).then(function () {
      state.busy = false;
      if (button) button.disabled = false;
    });
  }

  function install() {
    var st = state.status || {};
    var info = st.install_info || {};
    var params = { size: fmtBytes(info.download_size_bytes), host: info.download_host || "github.com" };
    var message = st.installed
      ? t("settings-engine-confirm-update", "Download about { $size } from { $host } and replace the local engine? The model in use stops during the swap. If the new engine fails, the previous one is restored.", params)
      : t("settings-engine-confirm", "Download about { $size } from { $host } and install the local engine? Models on this computer do not run without it.", params);
    ask(message, startInstall);
  }

  function verify() {
    if (state.busy) return;
    state.busy = true;
    var button = el("oda-engine-verify");
    if (button) button.disabled = true;
    say(t("settings-engine-verifying", "Verifying the engine files…"));
    json("/api/llm/runtime/verify", { method: "POST" }).then(function (result) {
      if (!result.installed) {
        say(t("settings-engine-fail-not-installed", "The local engine is not installed yet."), true);
      } else if (result.intact) {
        say(t(
          result.recorded ? "settings-engine-verified-recorded" : "settings-engine-verified",
          result.recorded
            ? "The engine files were recorded as the baseline for future verification."
            : "The engine files match the installation."
        ));
      } else {
        say(errorText(result.code || "engine_integrity_failed"), true);
      }
      return load();
    }).catch(function (error) {
      say(t("settings-engine-load-failed", "Cannot read the local engine state: { $error }", { error: error.message }), true);
    }).then(function () {
      state.busy = false;
    });
  }

  function onClick(event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (target.closest("#oda-engine-install")) {
      event.preventDefault();
      install();
    } else if (target.closest("#oda-engine-verify")) {
      event.preventDefault();
      verify();
    }
  }

  document.addEventListener("click", onClick);

  window.GBLocalEngine = { load: load, errorText: errorText, state: state };
})();
