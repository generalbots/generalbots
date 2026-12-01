/* First-run wizard — provisioning, component progress and host prerequisites. */
(function () {
  "use strict";

  var App = window.GBWizardApp;
  var B = App.B, esc = App.esc, t = App.t;
  var state = App.state, draft = App.draft, logLines = App.logLines;

  function render() { return App.render(); }
  function renderFooter() { return App.renderFooter(); }
  function goTo(step) { return App.goTo(step); }
  function openModal(options) { return App.openModal(options); }
  function say(text) { return App.say(text); }
  function persistDraft() { return App.persistDraft(); }

  /* Components the provisioner has actually announced via progress events.
     The static context.components list includes every component the shell
     knows about, but the provisioner only runs a subset; this tracks which
     ones really run, in the order they were announced. */
  var announcedPlan = [];

  /* -- install step binding ------------------------------------------- */

  function bindInstall() {
    var start = document.getElementById("startSetupBtn");
    if (start) { start.addEventListener("click", startProvisioning); }
    var cancel = document.getElementById("cancelSetupBtn");
    if (cancel) {
      cancel.addEventListener("click", function () {
        state.provisioning.cancelledRun = state.provisioning.startedAt;
        syncInstallActions();
        B.cancel();
      });
    }
    var logs = document.getElementById("openLogsBtn");
    if (logs) { logs.addEventListener("click", function () { B.openFolder("logs"); }); }
    var reset = document.getElementById("resetStackBtn");
    if (reset) { reset.addEventListener("click", confirmReset); }
    bindToggleDetails();
    if (typeof App.bindAgentRuntime === "function") { App.bindAgentRuntime(); }
    var recheck = document.getElementById("hostRecheckBtn");
    if (recheck) { recheck.addEventListener("click", function () { checkHost(true); }); }
    var proceed = document.getElementById("hostContinueBtn");
    if (proceed) {
      proceed.addEventListener("click", function () {
        state.host.acknowledged = true;
        renderHostCheck();
        startProvisioning();
      });
    }
    var skipAgent = document.getElementById("hostSkipAgentBtn");
    if (skipAgent) {
      skipAgent.addEventListener("click", function () {
        draft.skip_all_agentic_work = true;
        persistDraft();
        renderHostCheck();
        if (!hostLocked() && !state.provisioning.running && !state.provisioning.ready) {
          startProvisioning();
        }
      });
    }
    var agentToggle = document.getElementById("hostAgentToggle");
    if (agentToggle) {
      agentToggle.addEventListener("change", function () {
        draft.skip_all_agentic_work = !agentToggle.checked;
        persistDraft();
        renderHostCheck();
      });
    }
    if (state.provisioning.running) {
      setProvisionUi(true);
      renderComponents();
      renderHostCheck();
    } else if (state.provisioning.ready) {
      markAllReady();
      updateInstallProgress();
      if (state.host.checked && !state.host.checking) { renderHostCheck(); }
      else { checkHost(false); }
    } else if (state.provisioning.failed) {
      renderComponents();
      renderHostCheck();
      App.paintFailure();
    } else if (!state.skipped) {
      if (state.host.checked || state.host.checking) { renderHostCheck(); }
      else { checkHost(true); }
    }
    syncInstallActions();
  }

  /* The footer offers only what applies now: Start before a run, Cancel
     while one runs, nothing once it ended (success moves on; a failure has
     its own Retry and log actions). */
  function syncInstallActions() {
    var p = state.provisioning;
    var start = document.getElementById("startSetupBtn");
    if (start) { start.style.display = p.running || p.ready || p.failed ? "none" : ""; }
    var cancel = document.getElementById("cancelSetupBtn");
    if (cancel) {
      cancel.style.display = p.running ? "" : "none";
      cancel.disabled = !p.running || p.cancelledRun === p.startedAt;
    }
  }

  /* -- toggle details (show/hide live output column) ------------------ */

  var detailsOpen = false;

  function setDetailsOpen(open) {
    detailsOpen = open;
    var output = document.getElementById("installOutputCol");
    var cols = document.getElementById("installColumns");
    var icon = document.getElementById("toggleDetailsIcon");
    var toggle = document.getElementById("toggleInstallDetails");
    if (!output || !cols) { return; }
    output.style.display = open ? "" : "none";
    cols.style.gridTemplateColumns = open ? "45% 1fr" : "1fr";
    if (icon) { icon.textContent = open ? "▼" : "▶"; }
    if (toggle) { toggle.lastChild.textContent = " " + t(open ? "install.hide-details" : "install.show-details"); }
  }

  function bindToggleDetails() {
    var toggle = document.getElementById("toggleInstallDetails");
    if (!toggle) { return; }
    /* Details closed by default; a first-time user sees only the step list. */
    setDetailsOpen(false);
    toggle.addEventListener("click", function () {
      setDetailsOpen(!detailsOpen);
    });
  }

  /* -- host prerequisites --------------------------------------------- */

  function hostLocked() { return window.GBWizardHost.locked(state); }
  function syncStartButton() { window.GBWizardHost.syncStartButton(state); }

  function renderHostCheck() {
    window.GBWizardHost.render(state);
  }

  function checkHost(autoStart) {
    window.GBWizardHost.check(state, autoStart, startProvisioning, say);
  }

  /* -- component template and rendering ------------------------------- */

  function componentTemplate(component) {
    return '<div class="install-step-item" data-comp="' + esc(component.id) + '">' +
      '<span class="install-step-icon" aria-hidden="true"></span>' +
      '<span class="install-step-name">' + esc(App.componentName(component)) + "</span>" +
      '<span class="install-step-source">' + esc(App.rowState(null)) + "</span>" +
      '<span class="install-step-dur"></span></div>';
  }

  function renderComponents() {
    var list = document.getElementById("componentList");
    if (!list) { return; }
    var planned = plannedComponents();
    if (planned.length) {
      list.innerHTML = planned.map(componentTemplate).join("");
      (state.provisioning.components || []).forEach(updateComponent);
    } else {
      list.innerHTML = '<div class="install-step-item current">' +
        '<span class="install-step-icon"><span class="install-spinner"></span></span>' +
        '<span class="install-step-name">' + esc(t("install.waiting")) + '</span>' +
        '<span class="install-step-dur"></span></div>';
    }
    updateInstallProgress();
    renderLog();
  }

  function plannedComponents() {
    if (announcedPlan.length) { return announcedPlan; }
    if (!state.provisioning.running && !state.provisioning.ready) {
      return (state.context.components || []).filter(function (c) {
        return draft.model.mode === "local" || c.id !== "llm";
      });
    }
    return [];
  }

  function updateInstallProgress() {
    var planned = plannedComponents();
    var ready = 0;
    var failed = 0;
    planned.forEach(function (c) {
      var entry = null;
      for (var i = 0; i < state.provisioning.components.length; i += 1) {
        if (state.provisioning.components[i].id === c.id) { entry = state.provisioning.components[i]; }
      }
      if (entry && entry.state === "ready") { ready += 1; }
      if (entry && entry.state === "failed") { failed += 1; }
    });
    var percent = planned.length ? Math.round((ready / planned.length) * 100) : 0;
    if (state.provisioning.ready) { percent = 100; }
    var label = document.getElementById("installPercent");
    var fill = document.getElementById("installFill");
    var status = document.getElementById("installStatus");
    if (label) { label.textContent = percent + "%"; }
    if (fill) { fill.style.width = percent + "%"; }
    var stepCount = document.getElementById("installStepCount");
    if (stepCount) {
      /* Nothing announced yet: no "0 of 0" while the provisioner starts. */
      stepCount.textContent = planned.length ? t("install.steps-of", { ready: ready, total: planned.length }) : t("install.waiting");
    }
    if (status) {
      if (state.provisioning.failed || failed) {
        status.textContent = t("install.failed-title");
      } else if (state.provisioning.ready) {
        status.textContent = t("install.all-ready", { count: planned.length });
      } else if (state.provisioning.running) {
        status.textContent = t("install.installing", { ready: ready, total: planned.length });
      } else {
        status.textContent = t("install.waiting");
      }
    }
  }

  function updateComponent(event) {
    var entry = null;
    for (var i = 0; i < state.provisioning.components.length; i += 1) {
      if (state.provisioning.components[i].id === event.id) { entry = state.provisioning.components[i]; }
    }
    if (!entry) {
      entry = { id: event.id, state: "pending", message: "", elapsed_ms: 0 };
      state.provisioning.components.push(entry);
    }
    /* A failed row keeps its cross until a retry starts a new run; a
       finished row keeps its tick unless a run reports it running again. */
    if (!state.provisioning.running && entry.state === "failed" &&
        (event.state === "starting" || event.state === "pending")) { return; }
    if (entry.state === "ready" && event.state === "pending") { return; }
    var changed = entry.state !== event.state;
    entry.state = event.state;
    entry.message = event.message || "";
    entry.elapsed_ms = event.elapsed_ms || 0;
    if (changed) {
      /* #2441 — the log used to print the internal id and the raw state. A row
         that is fetching its files now says so in the user's language, and it
         says whether the files come from the install medium or a download. */
      var line = "[" + event.id + "] " + event.state + " — " + (event.message || event.state);
      if (event.state === "starting") {
        var name = App.componentName({ id: event.id });
        line = /download/i.test(entry.message)
          ? t("install.downloading", { name: name })
          : t("install.from-medium", { name: name });
      }
      logLines.push(line);
      if (logLines.length > 200) { logLines.splice(0, logLines.length - 200); }
    }
    App.rowTimer.note(event.id, event.state, event.elapsed_ms);
    /* Add newly announced components to the plan and DOM dynamically. */
    if (event.id !== "__done__" && !announcedPlan.some(function (c) { return c.id === event.id; })) {
      var spec = null;
      (state.context.components || []).forEach(function (c) { if (c.id === event.id) { spec = c; } });
      if (!spec) { spec = { id: event.id, label: event.id, optional: false }; }
      announcedPlan.push(spec);
      var list = document.getElementById("componentList");
      if (list) {
        var placeholder = list.querySelector(".install-step-item:not([data-comp])");
        if (placeholder) { placeholder.remove(); }
        list.insertAdjacentHTML("beforeend", componentTemplate(spec));
      }
    }
    var node = document.querySelector('[data-comp="' + event.id + '"]');
    if (!node) { return; }
    App.setRowState(node, entry);
    var icon = node.querySelector(".install-step-icon");
    var dur = node.querySelector(".install-step-dur");
    var time = App.rowTimer.text(event.id);
    if (event.state === "starting") {
      if (!icon.querySelector(".install-spinner")) { icon.innerHTML = '<span class="install-spinner"></span>'; }
      node.className = "install-step-item current";
      if (dur) { dur.textContent = time; }
    } else if (event.state === "ready") {
      node.className = "install-step-item done";
      if (dur) { dur.innerHTML = esc(time) + ' <span class="install-step-check">✓</span>'; }
      icon.textContent = "";
      icon.style.color = "";
    } else if (event.state === "failed") {
      node.className = "install-step-item done failed";
      icon.textContent = "✗";
      icon.style.color = "var(--id-danger-text)";
      if (dur) { dur.textContent = time; }
    }
    updateInstallProgress();
  }

  function renderLog() {
    var pre = document.getElementById("provisionLog");
    if (pre) { pre.textContent = logLines.length ? logLines.slice(-40).join("\n") : t("install.no-output"); }
    var count = document.getElementById("logLineCount");
    if (count) { count.textContent = logLines.length + " " + t("install.lines"); }
  }

  /* -- provisioning lifecycle ----------------------------------------- */

  function setProvisionUi(running) {
    syncInstallActions();
    var reset = document.getElementById("resetStackBtn");
    if (reset) { reset.hidden = running; }
    if (!running) { App.rowTimer.freezeOpen(); }
    syncStartButton();
    renderFooter();
    renderHostCheck();
  }

  /* A first run starts from empty rows and clocks. A retry after a failure
     keeps the rows that finished (time and tick) and sets the others back
     to pending; re-rendering the step while a run is in progress keeps them. */
  function beginRun() {
    var retry = !!state.provisioning.failed && announcedPlan.length > 0;
    state.provisioning.running = true;
    state.provisioning.failed = null;
    state.provisioning.startedAt = Date.now();
    shellRunSeen = false;
    if (retry) {
      var again = [];
      state.provisioning.components.forEach(function (c) {
        if (c.state !== "ready") { c.state = "pending"; c.message = ""; again.push(c.id); }
      });
      App.rowTimer.retry(again);
    } else {
      state.provisioning.components = [];
      announcedPlan = [];
      App.rowTimer.reset();
    }
    setProvisionUi(true);
  }

  function handleDone() {
    if (state.provisioning.ready) { return; }
    state.provisioning.running = false;
    state.provisioning.ready = true;
    state.provisioning.failed = null;
    logLines.push(t("install.stack-ready"));
    renderLog();
    markAllReady();
    setProvisionUi(false);
    updateInstallProgress();
    renderHostCheck();
    renderFooter();
    if (typeof App.startAgentInstallIfChosen === "function") {
      App.startAgentInstallIfChosen();
    }
    if (state.step === 7) { goTo(8); }
  }

  /* Until the shell reports this run as started, its status is the previous
     run's snapshot: a retry would otherwise read the old failure back. */
  var shellRunSeen = false;
  function pollStatus() {
    B.status().then(function (s) {
      if (s && s.running) { shellRunSeen = true; }
      if (!s || !shellRunSeen) {
        if (state.provisioning.running) { setTimeout(pollStatus, 700); }
        return;
      }
      if (s.failed && !s.ready) { App.showProvisionError(s.failed, App.failedComponentId(s.components)); return; }
      (s.components || []).forEach(function (ev) {
        if (ev.id !== "__done__") { updateComponent(ev); }
      });
      renderLog();
      if (s.ready) { handleDone(); return; }
      if (state.provisioning.running) { setTimeout(pollStatus, 500); }
    }).catch(function () {
      if (state.provisioning.running) { setTimeout(pollStatus, 900); }
    });
  }

  function startProvisioning() {
    if (state.provisioning.running || state.provisioning.ready) { return; }
    if (hostLocked()) {
      if (window.GBWizardHost && window.GBWizardHost.windowsAgentBlocked(state.host.result)) {
        say(t("host.agent-wsl-say"));
      } else { say(t("host.blocked-say")); }
      return;
    }
    App.clearProvisionError();
    beginRun();
    renderComponents();
    pollStatus();
    B.provision({
      model: draft.model, workspace: draft.workspace,
      services: App.W.sentServices(draft.services), display_name: draft.display_name,
      skip_all_agentic_work: draft.skip_all_agentic_work === true
    }).then(function () { handleDone(); }).catch(function (e) {
      App.showProvisionError(String(e && e.message ? e.message : e));
    });
  }

  function markAllReady() {
    var list = announcedPlan.length ? announcedPlan : (state.context.components || []);
    list.forEach(function (c) {
      updateComponent({ id: c.id, state: "ready", message: t("install.ready"), elapsed_ms: 0 });
    });
    updateInstallProgress();
  }

  function confirmReset() {
    openModal({
      title: t("nav.reset-title"),
      text: t("nav.reset-text", { path: state.context.stack_path }),
      confirmLabel: t("nav.reset-confirm"),
      onConfirm: function () {
        // #2689 — the typed folder name used to be the whole "confirmation".
        // The native dialog now mints a single-use receipt bound to this window;
        // without it the backend refuses to touch the stack.
        B.requestResetStackConfirmation().then(function (token) {
          return B.resetStack(token);
        }).then(function () {
          state.provisioning.ready = false;
          state.provisioning.failed = null;
          state.provisioning.failedId = "";
          state.provisioning.components = [];
          announcedPlan = [];
          App.rowTimer.reset();
          render(); say(t("nav.reset-done"));
        }).catch(function (err) {
          say(String(err));
        });
      }
    });
  }

  App.bindInstall = bindInstall;
  App.hostLocked = hostLocked;
  App.syncStartButton = syncStartButton;
  App.renderHostCheck = renderHostCheck;
  App.checkHost = checkHost;
  App.componentTemplate = componentTemplate;
  App.setDetailsOpen = setDetailsOpen;
  App.renderComponents = renderComponents;
  App.plannedComponents = plannedComponents;
  App.updateInstallProgress = updateInstallProgress;
  App.updateComponent = updateComponent;
  App.renderLog = renderLog;
  App.setProvisionUi = setProvisionUi;
  App.handleDone = handleDone;
  App.pollStatus = pollStatus;
  App.startProvisioning = startProvisioning;
  App.markAllReady = markAllReady;
  App.confirmReset = confirmReset;
})();
