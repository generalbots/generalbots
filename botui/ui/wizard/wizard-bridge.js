/*
 * Bridge between the static wizard and the desktop shell (Tauri commands in
 * botapp/src/desktop/wizard.rs).
 *
 * The page must render with no botserver, no network and no Tauri runtime, so
 * every command has a deterministic in-memory fallback. The fallback is also
 * what the headless acceptance check (selftest.html) exercises.
 */
(function () {
  "use strict";

  var tauri = window.__TAURI__ || null;
  var internals = window.__TAURI_INTERNALS__ || null;
  var isDesktop = !!(tauri && tauri.core && tauri.core.invoke) || !!internals;

  function invoke(cmd, args) {
    if (tauri && tauri.core && tauri.core.invoke) {
      return tauri.core.invoke(cmd, args || {});
    }
    if (internals && internals.invoke) {
      return internals.invoke(cmd, args || {});
    }
    return Promise.reject(new Error("Tauri runtime is not available"));
  }

  function listen(event, handler) {
    if (tauri && tauri.event && tauri.event.listen) {
      return tauri.event.listen(event, function (e) { handler(e.payload); });
    }
    return Promise.resolve(function () {});
  }

  function emitLocal(event, payload) {
    (listeners[event] || []).forEach(function (fn) { fn(payload); });
  }

  var listeners = {};

  /* ---------------- in-browser harness (no Tauri) ---------------- */

  var now = function () { return Date.now(); };
  /* ?slow=1 makes the in-memory bridge pause between install steps so the
     headless harness can capture the install screen mid-progress. */
  var slowParam = false;
  /* ?agentfail=<code> (needs_reboot, wsl_failed, ...) makes the in-memory
     Agent Mode install stop with that code after its first step. */
  var agentFailParam = "";
  try {
    var query = new URLSearchParams(location.search);
    slowParam = query.get("slow") === "1";
    agentFailParam = query.get("agentfail") || "";
  } catch (e) {}

  var mock = {
    startedAt: 0,
    timer: null,
    cancelled: false,
    completed: [],
    slow: slowParam,
    draftKey: "gb_wizard_draft_v1",
    context: function () {
      var stack = "/home/user/.local/share/generalbots/stack";
      return {
        desktop_mode: true,
        first_run: true,
        desktop_local: true,
        stack_path: stack,
        workspace_path: stack + "/workspace",
        log_path: stack + "/logs",
        platform: navigator.platform || "unknown",
        api_base: "http://127.0.0.1:8080",
        redirect_uri: "http://127.0.0.1:8080/api/integrations/oauth/{provider}/callback",
        resume_step: null,
        completed_components: [],
        components: [
          { id: "vault", label: "Local vault", optional: false },
          { id: "tables", label: "Database", optional: false },
          { id: "drive", label: "Object store", optional: false },
          { id: "botserver", label: "Assistant service", optional: false }
        ]
      };
    },
    saveDraft: function (draft) {
      try { localStorage.setItem(mock.draftKey, JSON.stringify(draft)); } catch (e) { window.gbLogError ? gbLogError(e, "wizard-bridge") : console.error("wizard-bridge", e); }
      return Promise.resolve();
    },
    loadDraft: function () {
      try {
        var raw = localStorage.getItem(mock.draftKey);
        return Promise.resolve(raw ? JSON.parse(raw) : null);
      } catch (e) { return Promise.resolve(null); }
    },
    checkWorkspace: function (path) {
      var writable = !!path && path.indexOf("readonly") === -1;
      return Promise.resolve({
        writable: writable,
        free_bytes: 64 * 1024 * 1024 * 1024,
        reason: writable ? "" : "The folder is not writable. Choose another location."
      });
    },
    /* Deterministic host report for the headless harness: everything the
       desktop shell needs is present, so the installer starts as before. */
    hostCheck: function () {
      return Promise.resolve({
        platform: "linux",
        available: true,
        script: "/opt/general-bots/PROD-DEPENDENCIES.sh",
        exit_code: 0,
        status: "ready",
        desktop_ready: true,
        agent_ready: true,
        media_ready: true,
        items: [],
        remediation: "sudo /opt/general-bots/PROD-DEPENDENCIES.sh --install",
        output: "All runtime prerequisites are satisfied.",
        message: "All runtime prerequisites are satisfied."
      });
    },
    mediaCapabilities: function () {
      return Promise.resolve({
        service_running: false,
        source: "host",
        barcode: {
          available: false,
          library: "libzbar0",
          detail: "libzbar0 is not installed on this host",
          remediation: "apt-get install -y libzbar0"
        },
        ocr: { available: true, detail: null, remediation: null }
      });
    },
    pickFolder: function () { return Promise.resolve("/home/user/Documents/General Bots"); },
    testModel: function (req) {
      if (req.mode === "local") {
        return Promise.resolve({ ok: true, message: "Bundled model is ready (nothing leaves this machine).", latency_ms: 12 });
      }
      if (!req.api_key) {
        return Promise.resolve({ ok: false, message: "Enter the key for this provider.", latency_ms: 0 });
      }
      if (req.api_key === "invalid") {
        return Promise.resolve({ ok: false, message: "The provider rejected this key (401).", latency_ms: 180 });
      }
      return Promise.resolve({ ok: true, message: "Provider answered and accepted the key.", latency_ms: 240 });
    },
    provision: function () {
      mock.cancelled = false;
      mock.done = false;
      mock.startedAt = now();
      mock.completed = [];
      var comps = mock.context().components;
      var i = 0;
      // Resolve only when the run is actually over. Returning immediately made
      // the wizard jump to Finish before a single progress event could paint,
      // which hid the install screen from the headless acceptance harness.
      return new Promise(function (resolve, reject) {
        mock.resolveProvision = resolve;
        mock.rejectProvision = reject;
        function step() {
          if (mock.cancelled) { return; }
          if (i > 0) {
            mock.completed.push(comps[i - 1].id);
            emitLocal("wizard://progress", {
              id: comps[i - 1].id,
              state: "ready",
              message: "Ready",
              elapsed_ms: now() - mock.startedAt
            });
          }
          if (i >= comps.length) {
            mock.done = true;
            emitLocal("wizard://progress", {
              id: "__done__",
              state: "ready",
              message: "Stack is ready",
              elapsed_ms: now() - mock.startedAt
            });
            if (mock.resolveProvision) {
              mock.resolveProvision();
              mock.resolveProvision = null;
              mock.rejectProvision = null;
            }
            return;
          }
          var comp = comps[i];
          emitLocal("wizard://progress", {
            id: comp.id,
            state: "starting",
            message: "Installing " + comp.label.toLowerCase() + "…",
            elapsed_ms: now() - mock.startedAt
          });
          i += 1;
          var delay = mock.slow ? 1800 : 320;
          mock.timer = setTimeout(step, delay);
        }
        step();
      });
    },
    cancel: function () {
      mock.cancelled = true;
      if (mock.timer) { clearTimeout(mock.timer); }
      if (mock.rejectProvision) {
        mock.rejectProvision(new Error("Setup was cancelled. Partial data will be reused next time."));
        mock.resolveProvision = null;
        mock.rejectProvision = null;
      }
      return Promise.resolve();
    },
    status: function () {
      var components = (mock.completed || []).map(function (id) {
        return { id: id, state: "ready", message: "Ready", elapsed_ms: 0 };
      });
      return {
        running: !mock.done && !mock.cancelled,
        ready: mock.done === true,
        failed: mock.cancelled ? "cancelled" : null,
        components: components
      };
    },
    resetStack: function () { mock.completed = []; return Promise.resolve(); },
    requestResetStackConfirmation: function () {
      return Promise.resolve("000000000000000000000000");
    },
    openFolder: function () { return Promise.resolve(); },
    openUrl: function (url) {
      if (isDesktop) { return invoke("wizard_open_url", { url: url }); }
      window.open(url, "_blank", "noopener");
      return Promise.resolve();
    },
    finish: function () { return Promise.resolve({ ok: true }); },
    ai: { "claude-code": "unlinked", "chatgpt-plan": "unlinked" },
    saveAdmin: function () { return Promise.resolve(); },
    aiAccounts: function () {
      var accounts = ["claude-code", "chatgpt-plan"].map(function (provider) {
        return { provider: provider, status: mock.ai[provider] || "unlinked", account_email: null,
          plan: null, vm_name: null, vault_path: null, last_verified_at: null };
      });
      return Promise.resolve({ accounts: accounts, providers: [] });
    },
    aiConnect: function (provider) {
      mock.ai[provider] = "waiting";
      return Promise.resolve({
        provider: provider,
        state: "waiting",
        status: "connecting",
        url: "https://example.invalid/oauth/authorize?mock=1",
        message: "Mock sign-in: open the link, then paste the code."
      });
    },
    aiStatus: function (provider) {
      return Promise.resolve({
        account: { provider: provider, status: mock.ai[provider] || "unlinked", account_email: null, plan: null },
        checked_at: new Date().toISOString()
      });
    },
    aiDisconnect: function (provider) {
      mock.ai[provider] = "unlinked";
      return Promise.resolve({ provider: provider, status: "unlinked" });
    },
    aiCode: function (provider, code) {
      provider = provider || "claude-code";
      mock.ai[provider] = "linked";
      return Promise.resolve({ provider: provider, state: "linked", status: "linked",
        message: provider + " is connected inside your workspace." });
    },
    aiUseChat: function (provider) {
      return Promise.resolve({ success: true, provider: provider });
    },

    /* -- agent runtime mock -- */
    agent: { state: "not_installed", step: null, percent: 0, code: null },
    agentRuntimeStatus: function () {
      var a = mock.agent;
      return Promise.resolve({
        state: a.state, step: a.step, percent: a.percent, managed: true,
        last_error: a.code ? { step: "wsl", code: a.code, detail: "" } : null,
        download_bytes: 420 * 1024 * 1024, disk_bytes: 850 * 1024 * 1024,
        needs_admin: true, needs_reboot: a.state === "needs_reboot",
        runtime_version: null, available_version: null
      });
    },
    agentRuntimeInstall: function () {
      var a = mock.agent, steps = ["wsl", "rootfs_download", "distro_import", "finish"], i = 0;
      a.state = "installing"; a.code = null;
      /* Like the shell's command: it answers as soon as the install has
         STARTED; progress events and the status say how it goes and ends. */
      setTimeout(function tick() {
        a.step = steps[i]; a.percent = Math.round((100 * i) / (steps.length - 1));
        if (agentFailParam && i === 1) {
          var reboot = agentFailParam === "needs_reboot";
          a.state = reboot ? "needs_reboot" : "broken"; a.code = reboot ? null : agentFailParam;
          return;
        }
        var last = i === steps.length - 1;
        if (last) { a.state = "ready"; }
        emitLocal("agent-runtime://progress", { step: a.step, percent: a.percent,
          done_bytes: 0, total_bytes: 0, state: last ? "ready" : "installing" });
        if (last) { return; }
        i += 1; setTimeout(tick, mock.slow ? 1800 : 500);
      }, 0);
      return Promise.resolve();
    },
    agentRuntimeCancel: function () { return Promise.resolve(); }
  };

  /* ---------------- public API ---------------- */

  var api = {
    isDesktop: isDesktop,
    mock: mock,

    context: function () {
      return isDesktop ? invoke("wizard_context") : Promise.resolve(mock.context());
    },

    saveDraft: function (draft) {
      return isDesktop ? invoke("wizard_save_draft", { draft: draft }) : mock.saveDraft(draft);
    },

    loadDraft: function () {
      return isDesktop ? invoke("wizard_load_draft") : mock.loadDraft();
    },

    checkWorkspace: function (path) {
      return isDesktop ? invoke("wizard_check_workspace", { path: path }) : mock.checkWorkspace(path);
    },

    hostCheck: function () {
      return isDesktop ? invoke("wizard_host_check") : mock.hostCheck();
    },

    mediaCapabilities: function () {
      return isDesktop ? invoke("wizard_media_capabilities") : mock.mediaCapabilities();
    },

    pickFolder: function () {
      return isDesktop ? invoke("wizard_pick_folder") : mock.pickFolder();
    },

    testModel: function (req) {
      return isDesktop ? invoke("wizard_test_model", { request: req }) : mock.testModel(req);
    },

    provision: function (req) {
      return isDesktop ? invoke("wizard_provision", { request: req }) : mock.provision(req);
    },

    cancel: function () {
      return isDesktop ? invoke("wizard_cancel_provision") : mock.cancel();
    },

    status: function () {
      return isDesktop ? invoke("wizard_provision_status") : Promise.resolve(mock.status());
    },

    resetStack: function (confirmation) {
      return isDesktop ? invoke("wizard_reset_stack", { confirmation: confirmation }) : mock.resetStack();
    },

    // #2689 — the opaque receipt is minted only after the native dialog, so
    // clicking the button can never supply the confirmation itself.
    requestResetStackConfirmation: function () {
      return isDesktop
        ? invoke("request_reset_stack_confirmation")
        : mock.requestResetStackConfirmation();
    },

    openFolder: function (kind) {
      return isDesktop ? invoke("wizard_open_folder", { kind: kind }) : mock.openFolder(kind);
    },

    openUrl: function (url) { return mock.openUrl(url); },

    finish: function (payload) {
      return isDesktop ? invoke("wizard_finish", { request: payload }) : mock.finish(payload);
    },

    saveAdmin: function (admin) {
      return isDesktop ? invoke("wizard_save_admin", { admin: admin }) : mock.saveAdmin(admin);
    },

    aiAccounts: function (admin) {
      return isDesktop ? invoke("wizard_ai_accounts", { admin: admin }) : mock.aiAccounts();
    },

    aiConnect: function (provider, admin) {
      return isDesktop
        ? invoke("wizard_ai_connect", { provider: provider, admin: admin })
        : mock.aiConnect(provider);
    },

    aiStatus: function (provider, admin) {
      return isDesktop
        ? invoke("wizard_ai_status", { provider: provider, admin: admin })
        : mock.aiStatus(provider);
    },

    aiDisconnect: function (provider, admin) {
      return isDesktop
        ? invoke("wizard_ai_disconnect", { provider: provider, admin: admin })
        : mock.aiDisconnect(provider);
    },

    aiCode: function (provider, code, admin) {
      return isDesktop
        ? invoke("wizard_ai_code", { provider: provider, code: code, admin: admin })
        : mock.aiCode(provider, code);
    },

    aiUseChat: function (provider, admin) {
      return isDesktop
        ? invoke("wizard_ai_use_chat", { provider: provider, admin: admin })
        : mock.aiUseChat(provider);
    },

    onProgress: function (handler) {
      if (isDesktop) {
        return listen("wizard://progress", handler);
      }
      listeners["wizard://progress"] = listeners["wizard://progress"] || [];
      listeners["wizard://progress"].push(handler);
      return Promise.resolve(function () {
        listeners["wizard://progress"] = (listeners["wizard://progress"] || []).filter(function (fn) {
          return fn !== handler;
        });
      });
    },

    /* -- agent runtime -- */
    agentRuntimeStatus: function () { return isDesktop ? invoke("agent_runtime_status") : mock.agentRuntimeStatus(); },
    agentRuntimeInstall: function () { return isDesktop ? invoke("agent_runtime_install") : mock.agentRuntimeInstall(); },
    agentRuntimeCancel: function () { return isDesktop ? invoke("agent_runtime_cancel") : mock.agentRuntimeCancel(); },

    onAgentRuntimeProgress: function (handler) {
      if (isDesktop) {
        return listen("agent-runtime://progress", handler);
      }
      listeners["agent-runtime://progress"] = listeners["agent-runtime://progress"] || [];
      listeners["agent-runtime://progress"].push(handler);
      return Promise.resolve(function () {
        listeners["agent-runtime://progress"] =
          (listeners["agent-runtime://progress"] || []).filter(function (fn) {
            return fn !== handler;
          });
      });
    }
  };

  window.GBWizardBridge = api;
})();
