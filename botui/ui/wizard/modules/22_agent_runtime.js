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
      wsl_download: t("agent.step-wsl-download"),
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
    failedCode: null,
    progress: null,
    pollTimer: null,
    unlisten: null
  };

  /* WSL was just installed or Windows has a restart pending: not an error,
     the install is finished from the assistant's Settings after a restart. */
  function needsReboot() {
    return agentState.failedCode === "needs_reboot";
  }

  /* The base setup is done and the person is on the install step: a way
     forward to the summary that does not depend on Agent Mode. */
  function canContinue() {
    return App.state.provisioning.ready && App.state.step === 7;
  }

  /* The install step may have been scrolled to show this section; the
     summary starts at its top. */
  function toSummary() {
    App.goTo(8);
    for (var n = App.el.body; n; n = n.parentElement) {
      if (n.scrollTop) { n.scrollTop = 0; }
    }
  }

  function reveal() {
    var wrap = document.getElementById("agentSectionWrap");
    if (wrap && wrap.scrollIntoView) { wrap.scrollIntoView({ block: "nearest" }); }
  }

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
    if (needsReboot()) { return "warn"; }
    if (agentState.failed || isBlocked()) { return "err"; }
    return "";
  }

  function chipText() {
    if (isManual()) { return t("agent.status-managed"); }
    if (agentState.installed || (agentState.status && agentState.status.state === "ready")) { return t("agent.status-installed"); }
    if (agentState.installing) { return t("agent.status-installing"); }
    if (needsReboot()) { return t("agent.status-needs-reboot"); }
    if (agentState.failed) { return t("agent.status-failed-chip"); }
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

    /* Failure with retry, or the restart Windows asks for; both offer a way
       forward once the base setup is done. */
    if (agentState.failed) {
      var reboot = needsReboot();
      html += '<div class="agent-failure">';
      html += reboot
        ? '<p class="note warn">' + esc(t("agent.reboot-text")) + "</p>"
        : '<p class="note err">' + esc(t("agent.status-failed", { reason: agentState.failed })) + "</p>";
      html += '<div class="inline-row">';
      if (!reboot) {
        html += '<button type="button" class="btn btn-secondary btn-sm" id="agentRetryBtn">' + esc(t("nav.retry")) + "</button>";
      }
      if (canContinue()) {
        html += '<button type="button" class="btn ' + (reboot ? "btn-primary" : "btn-secondary") + ' btn-sm" id="agentContinueBtn">' +
          esc(t(reboot ? "agent.continue-after-reboot" : "agent.continue-without")) + "</button>";
      }
      html += "</div></div>";
    }

    el.innerHTML = html;
    var fill = el.querySelector(".install-bar-fill[data-pct]");
    if (fill) { fill.style.width = fill.getAttribute("data-pct") + "%"; }

    var toggle = document.getElementById("agentToggle");
    if (toggle && canToggle) {
      toggle.addEventListener("change", function () {
        agentState.enabled = toggle.checked;
        draft.agent_runtime_install = toggle.checked;
        if (!toggle.checked) { agentState.failed = null; agentState.failedCode = null; }
        persistDraft();
        renderAgentSection();
        /* Turned on after the base setup finished: install right away. */
        if (toggle.checked && canContinue()) { App.startAgentInstallIfChosen(); }
      });
    }

    var retry = document.getElementById("agentRetryBtn");
    if (retry) { retry.addEventListener("click", startAgentInstall); }
    var proceed = document.getElementById("agentContinueBtn");
    if (proceed) { proceed.addEventListener("click", toSummary); }
  }

  /* -- install lifecycle -- */

  /* Installed: show the chip for a moment, then move on to the summary as
     the base setup does when Agent Mode is not chosen. */
  function markInstalled() {
    var first = !agentState.installed;
    agentState.installing = false;
    agentState.installed = true;
    stopAgentPoll();
    renderAgentSection();
    App.renderFooter();
    if (!first) { return; }
    say(t("agent.status-installed"));
    setTimeout(function () {
      if (canContinue()) { toSummary(); }
    }, 1200);
  }

  function markStopped(code, reason) {
    agentState.installing = false;
    agentState.failedCode = code;
    agentState.failed = reason;
    stopAgentPoll();
    renderAgentSection();
    App.renderFooter();
    reveal();
    say(needsReboot() ? t("agent.reboot-text") : t("agent.status-failed", { reason: reason }));
  }

  function startAgentInstall() {
    if (agentState.installing || agentState.installed) { return; }
    agentState.installing = true;
    agentState.failed = null;
    agentState.failedCode = null;
    agentState.progress = null;
    renderAgentSection();
    App.renderFooter();
    reveal();

    if (agentState.unlisten) { agentState.unlisten(); agentState.unlisten = null; }
    B.onAgentRuntimeProgress(function (ev) {
      if (!agentState.installing) { return; }
      var first = !agentState.progress;
      agentState.progress = ev;
      if (ev.state === "ready" || ev.step === "finish" && ev.percent >= 100) { markInstalled(); return; }
      renderAgentSection();
      /* The first step line makes the section taller: keep it in view. */
      if (first) { reveal(); }
    }).then(function (unlisten) { agentState.unlisten = unlisten; });

    /* The shell's command answers as soon as the install has STARTED (it runs
       in the background): only a progress event or the status poll may say
       it is installed. The poll starts once the shell has taken the command,
       so it never reads the status from before the install. A rejection
       means the install could not start. */
    B.agentRuntimeInstall().then(function () {
      if (agentState.installing) { startAgentPoll(); }
    }).catch(function (e) {
      if (!agentState.installing) { return; }
      var code = String(e && e.message ? e.message : e);
      markStopped(code, stoppedReason({ state: code, last_error: { code: code } }));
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
    wsl_failed: "agent.state-wsl-failed",
    needs_virtualization: "agent.state-needs-virtualization"
  };

  /* wsl_failed outcomes the backend names in its (English) detail; the
     localized sentence replaces that detail. */
  var WSL_DETAIL_KEYS = [
    ["automatic WSL repair did not work", "agent.state-wsl-manual"],
    ["did not match its checksum", "agent.state-wsl-repair-checksum"],
    ["WSL package could not be installed", "agent.state-wsl-repair-msi"],
    ["Virtual Machine Platform feature", "agent.state-wsl-repair-feature"]
  ];

  function wslDetailKey(err) {
    if (err.code !== "wsl_failed" || !err.detail) { return ""; }
    for (var i = 0; i < WSL_DETAIL_KEYS.length; i++) {
      if (String(err.detail).indexOf(WSL_DETAIL_KEYS[i][0]) >= 0) { return WSL_DETAIL_KEYS[i][1]; }
    }
    return "";
  }

  function stoppedReason(s) {
    var err = s.last_error || {};
    var detail = err.detail ? String(err.detail) : "";
    var detailKey = wslDetailKey(err);
    if (detailKey) { return t(detailKey); }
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
        if (!agentState.installing) { return; }
        if (s.state === "ready") { markInstalled(); return; }
        if (s.state && s.state !== "installing") {
          markStopped((s.last_error && s.last_error.code) || s.state, stoppedReason(s));
          return;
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
      if (agentState.installing) { startAgentPoll(); }
    }).catch(function () {
      renderAgentSection();
    });
  };

  /* Returns true when the install started, so the caller keeps the person
     on the install step to watch it. */
  App.startAgentInstallIfChosen = function () {
    if (agentState.enabled && !agentState.installed && !agentState.installing && !isBlocked() && !isManual()) {
      startAgentInstall();
      return true;
    }
    return false;
  };

  App.agentRuntimeState = agentState;

})();
