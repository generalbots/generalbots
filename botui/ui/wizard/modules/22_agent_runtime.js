/* First-run wizard — Agent Mode section in the install step.
 * One bordered section: header with status chip, one description line,
 * facts row, experimental notice, switch row, real status. */
(function () {
  "use strict";

  var App = window.GBWizardApp;
  var B = App.B, esc = App.esc, t = App.t;
  var draft = App.draft;

  function persistDraft() { return App.persistDraft(); }
  function say(text) { return App.say(text); }

  function fmtBytes(bytes) {
    if (bytes == null || bytes <= 0) { return ""; }
    var lang = document.documentElement.lang || "pt-BR";
    var isPt = lang.startsWith("pt");
    if (bytes >= 1073741824) {
      var gb = (bytes / 1073741824).toFixed(1);
      if (isPt) { gb = gb.replace(".", ","); }
      return gb + " GB";
    }
    var mb = (bytes / 1048576).toFixed(0);
    return mb + " MB";
  }

  function stepName(step) {
    var map = {
      wsl: t("agent.step-wsl"),
      rootfs_download: t("agent.step-rootfs"),
      distro_import: t("agent.step-import"),
      first_boot: t("agent.step-boot"),
      image_download: t("agent.step-image-dl"),
      image_import: t("agent.step-image-import"),
      finish: t("agent.step-finish")
    };
    return map[step] || step;
  }

  /* -- state -- */

  var agentState = {
    status: null,
    enabled: false,
    installing: false,
    installed: false,
    failed: null,
    progress: null,
    pollTimer: null,
    unlisten: null
  };

  function isBlocked() {
    var s = agentState.status;
    return s && (s.state === "unsupported" || s.state === "policy_blocked");
  }

  function isManual() {
    var s = agentState.status;
    return s && s.managed === false;
  }

  /* -- status chip (in the section header row) -- */

  function chipKind() {
    if (isManual()) { return "ok"; }
    if (agentState.installed || (agentState.status && agentState.status.state === "ready")) { return "ok"; }
    if (agentState.installing) { return "run"; }
    if (agentState.failed || isBlocked()) { return "err"; }
    return "";
  }

  function chipText() {
    if (isManual()) { return t("agent.status-managed"); }
    if (agentState.installed || (agentState.status && agentState.status.state === "ready")) { return t("agent.status-installed"); }
    if (agentState.installing) { return t("agent.status-installing"); }
    if (agentState.failed) { return t("agent.status-failed", { reason: agentState.failed }); }
    if (isBlocked()) {
      return agentState.status.state === "unsupported"
        ? t("agent.status-unsupported") : t("agent.status-policy-blocked");
    }
    return t("agent.status-not-installed");
  }

  function updateChip() {
    var el = document.getElementById("agentStatusChip");
    if (!el) { return; }
    el.className = "agent-status-chip badge " + chipKind();
    el.textContent = chipText();
  }

  /* -- rendering -- */

  function renderAgentSection() {
    var el = document.getElementById("agentRuntimeSection");
    if (!el) { return; }
    updateChip();
    var s = agentState.status;
    var html = "";

    /* Description (one line) */
    html += '<p class="agent-desc">' + esc(t("agent.section-what")) + "</p>";

    /* Switch row (always visible) */
    var managedReady = isManual() && s && s.state === "ready";
    var canToggle = !isBlocked() && !isManual() && !agentState.installed && !agentState.installing;
    var checked = managedReady || agentState.enabled || agentState.installing || agentState.installed || (s && s.state === "ready");
    html += '<div class="agent-switch-row">';
    html += '<label class="service-switch" for="agentToggle">';
    html += '<input type="checkbox" class="wiz-tg" id="agentToggle"';
    if (checked) { html += " checked"; }
    if (!canToggle) { html += " disabled"; }
    html += " />";
    html += '<span class="card-title">' + esc(t("agent.switch-label")) + "</span>";
    html += "</label></div>";

    /* Details disclosure (compact by default; opens on switch-on or click) */
    var detailsOpen = agentState.enabled || agentState.installing || agentState.installed || managedReady;
    html += '<details class="agent-details"' + (detailsOpen ? " open" : "") + '>';
    html += '<summary class="agent-details-summary">' + esc(t("agent.section-optional")) + "</summary>";
    var facts = [];
    facts.push(t("agent.section-require"));
    if (s && s.download_bytes) { facts.push(t("agent.download-size", { size: fmtBytes(s.download_bytes) })); }
    if (s && s.disk_bytes) { facts.push(t("agent.disk-size", { size: fmtBytes(s.disk_bytes) })); }
    html += '<p class="agent-facts">' + facts.map(function (f) { return '<span>' + esc(f) + "</span>"; }).join(' <span class="agent-dot">\xb7</span> ') + "</p>";
    if (s && s.needs_admin) {
      html += '<p class="agent-admin note">' + esc(t("agent.admin-note")) + "</p>";
    }
    html += '<p class="agent-notice note">' + esc(t("agent.experimental")) + "</p>";
    html += "</details>";

    /* Progress (only while installing) */
    if (agentState.installing) {
      var prog = agentState.progress;
      var pct = prog ? Math.round(prog.percent || 0) : 0;
      var stepLabel = prog ? stepName(prog.step) : "";
      html += '<div class="agent-progress">';
      html += '<div class="install-bar"><div class="install-bar-fill" data-pct="' + pct + '"></div></div>';
      if (stepLabel) {
        html += '<p class="note">' + esc(stepLabel) + " — " + pct + "%";
        if (prog && prog.total_bytes > 0) {
          html += " (" + fmtBytes(prog.done_bytes) + " / " + fmtBytes(prog.total_bytes) + ")";
        }
        html += "</p>";
      }
      html += "</div>";
    }

    /* Failure with retry */
    if (agentState.failed) {
      html += '<div class="agent-failure">';
      html += '<p class="note err">' + esc(t("agent.status-failed", { reason: agentState.failed })) + "</p>";
      html += '<button type="button" class="btn btn-secondary btn-sm" id="agentRetryBtn">' + esc(t("nav.retry")) + "</button>";
      html += "</div>";
    }

    el.innerHTML = html;
    var fill = el.querySelector(".install-bar-fill[data-pct]");
    if (fill) { fill.style.width = fill.getAttribute("data-pct") + "%"; }

    var toggle = document.getElementById("agentToggle");
    if (toggle && canToggle) {
      toggle.addEventListener("change", function () {
        agentState.enabled = toggle.checked;
        draft.agent_runtime_install = toggle.checked;
        persistDraft();
        renderAgentSection();
      });
    }

    var retry = document.getElementById("agentRetryBtn");
    if (retry) { retry.addEventListener("click", startAgentInstall); }
  }

  /* -- install lifecycle -- */

  function startAgentInstall() {
    if (agentState.installing || agentState.installed) { return; }
    agentState.installing = true;
    agentState.failed = null;
    renderAgentSection();

    B.onAgentRuntimeProgress(function (ev) {
      agentState.progress = ev;
      if (ev.state === "ready" || ev.step === "finish" && ev.percent >= 100) {
        agentState.installing = false;
        agentState.installed = true;
        stopAgentPoll();
      }
      renderAgentSection();
    });

    startAgentPoll();

    B.agentRuntimeInstall().then(function () {
      agentState.installing = false;
      agentState.installed = true;
      stopAgentPoll();
      renderAgentSection();
      say(t("agent.status-installed"));
    }).catch(function (e) {
      agentState.installing = false;
      agentState.failed = e && e.message ? e.message : String(e);
      stopAgentPoll();
      renderAgentSection();
    });
  }

  /* Why an install stopped, from a status whose state is neither
     "installing" nor "ready": the backend's detail, else the state's name. */
  var STOPPED_KEYS = {
    failed: "agent.state-failed",
    paused: "agent.state-paused",
    stalled: "agent.state-stalled",
    unsupported: "agent.status-unsupported",
    policy_blocked: "agent.status-policy-blocked"
  };

  /* WSL outcomes get a sentence that says what to do; wsl's reason follows. */
  var WSL_KEYS = {
    needs_reboot: "agent.state-needs-reboot",
    needs_wsl: "agent.state-needs-wsl",
    wsl_failed: "agent.state-wsl-failed"
  };

  function stoppedReason(s) {
    var err = s.last_error || {};
    var detail = err.detail ? String(err.detail) : "";
    var wslKey = WSL_KEYS[err.code] || WSL_KEYS[s.state];
    if (wslKey) { return t(wslKey) + (detail ? " (" + detail + ")" : ""); }
    if (detail) { return detail; }
    return STOPPED_KEYS[s.state] ? t(STOPPED_KEYS[s.state]) : String(s.state);
  }

  function startAgentPoll() {
    stopAgentPoll();
    agentState.pollTimer = setInterval(function () {
      var el = document.getElementById("agentRuntimeSection");
      if (!el || !document.body.contains(el)) { stopAgentPoll(); return; }
      B.agentRuntimeStatus().then(function (s) {
        if (!s) { return; }
        agentState.status = s;
        if (s.state === "ready") {
          agentState.installing = false;
          agentState.installed = true;
          stopAgentPoll();
        } else if (s.state && s.state !== "installing") {
          agentState.installing = false;
          agentState.failed = stoppedReason(s);
          stopAgentPoll();
        }
        renderAgentSection();
      }).catch(function () {});
    }, 1500);
  }

  function stopAgentPoll() {
    if (agentState.pollTimer) { clearInterval(agentState.pollTimer); agentState.pollTimer = null; }
  }

  App.bindAgentRuntime = function () {
    B.agentRuntimeStatus().then(function (s) {
      agentState.status = s;
      if (draft.agent_runtime_install) { agentState.enabled = true; }
      if (s && s.state === "ready" && s.managed !== false) { agentState.installed = true; }
      renderAgentSection();
    }).catch(function () {
      renderAgentSection();
    });
  };

  App.startAgentInstallIfChosen = function () {
    if (agentState.enabled && !agentState.installed && !agentState.installing && !isBlocked() && !isManual()) {
      startAgentInstall();
    }
  };

  App.agentRuntimeState = agentState;

})();
