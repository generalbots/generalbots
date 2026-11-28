/* First-run wizard — Agent Mode section in the install step.
 * Renders as clear sections: description, requirements, switch, status.
 * Nothing fixed over the content. */
(function () {
  "use strict";

  var App = window.GBWizardApp;
  var B = App.B, esc = App.esc, t = App.t;
  var state = App.state, draft = App.draft;

  function persistDraft() { return App.persistDraft(); }
  function say(text) { return App.say(text); }

  /* -- formatting -- */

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

  /* -- rendering -- */

  function renderAgentSection() {
    var el = document.getElementById("agentRuntimeSection");
    if (!el) { return; }
    var s = agentState.status;

    var html = "";
    html += '<div class="agent-what">';
    html += '<p class="note">' + esc(t("agent.section-what")) + "</p>";
    html += '<p class="note">' + esc(t("agent.section-require")) + "</p>";
    html += '<p class="note">' + esc(t("agent.section-optional")) + "</p>";
    html += '<p class="note" style="font-size:12px">' + esc(t("agent.experimental")) + "</p>";
    html += "</div>";

    if (s && s.download_bytes) {
      html += '<div class="agent-sizes">';
      html += '<span class="note">' + esc(t("agent.download-size", { size: fmtBytes(s.download_bytes) })) + "</span>";
      if (s.disk_bytes) {
        html += ' <span class="note">' + esc(t("agent.disk-size", { size: fmtBytes(s.disk_bytes) })) + "</span>";
      }
      html += "</div>";
    }
    if (s && s.needs_admin) {
      html += '<p class="note" style="font-size:12px">' + esc(t("agent.admin-note")) + "</p>";
    }

    /* Switch: disabled when blocked, managed, already installed, or installing.
       When managed externally the switch shows checked+disabled so the user
       sees the runtime is present without thinking they need to toggle it. */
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

    /* Status */
    html += '<div class="agent-status">';
    html += renderStatusText(s);
    html += "</div>";

    el.innerHTML = html;

    /* Bind switch */
    var toggle = document.getElementById("agentToggle");
    if (toggle && canToggle) {
      toggle.addEventListener("change", function () {
        agentState.enabled = toggle.checked;
        draft.agent_runtime_install = toggle.checked;
        persistDraft();
        renderAgentSection();
      });
    }

    /* Bind retry */
    var retry = document.getElementById("agentRetryBtn");
    if (retry) { retry.addEventListener("click", startAgentInstall); }
  }

  function renderStatusText(s) {
    /* Manual setup (env var AGENT_INCUS_BIN without the product marker):
       show truthfully before any other check, since state may be "ready". */
    if (isManual()) {
      return '<p class="note">' + esc(t("agent.status-managed")) + "</p>";
    }
    /* Blocked states (unsupported hardware, policy). */
    if (isBlocked()) {
      var reason = s && s.state === "unsupported"
        ? t("agent.status-unsupported") : t("agent.status-policy-blocked");
      return '<p class="note err">' + esc(reason) + "</p>";
    }
    /* Installed by this app (state is exactly "ready", not a substring). */
    if (agentState.installed || (s && s.state === "ready")) {
      return '<p class="note ok">' + esc(t("agent.status-installed")) + "</p>";
    }
    if (agentState.installing) {
      var prog = agentState.progress;
      var pct = prog ? Math.round(prog.percent || 0) : 0;
      var stepLabel = prog ? stepName(prog.step) : "";
      var html = '<p class="note">' + esc(t("agent.status-installing")) + "</p>";
      html += '<div class="install-bar" style="margin:8px 0"><div class="install-bar-fill" style="width:' + pct + '%"></div></div>';
      if (stepLabel) {
        html += '<p class="note" style="font-size:12px">' + esc(stepLabel) + " — " + pct + "%";
        if (prog && prog.total_bytes > 0) {
          html += " (" + fmtBytes(prog.done_bytes) + " / " + fmtBytes(prog.total_bytes) + ")";
        }
        html += "</p>";
      }
      return html;
    }
    if (agentState.failed) {
      return '<p class="note err">' + esc(t("agent.status-failed", { reason: agentState.failed })) + "</p>" +
        '<div class="inline-row" style="margin-top:8px">' +
        '<button type="button" class="btn btn-secondary btn-sm" id="agentRetryBtn">' +
        esc(t("nav.retry")) + "</button></div>";
    }
    return '<p class="note">' + esc(t("agent.status-not-installed")) + "</p>";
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
        }
        renderAgentSection();
      }).catch(function () {});
    }, 1500);
  }

  function stopAgentPoll() {
    if (agentState.pollTimer) { clearInterval(agentState.pollTimer); agentState.pollTimer = null; }
  }

  /* -- public interface -- */

  App.bindAgentRuntime = function () {
    B.agentRuntimeStatus().then(function (s) {
      agentState.status = s;
      if (draft.agent_runtime_install) { agentState.enabled = true; }
      /* Mark as installed only when the product itself installed it
         (managed === true and state is exactly "ready"). A manual setup
         (managed === false) is reported separately. */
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
