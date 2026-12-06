"use strict";

/*
 * Settings → Model, extra engines (#3259).
 *
 * The Model page keeps its three own modes (local / own_key / free). This file
 * adds the fourth tab — the subscription agent — and the local-runtime failure
 * banner with its recovery actions.
 *
 * Mode-switch contract for the subscription, same as the assistant shell
 * (assistant/modules/05b_model_picker.js:195-210, 10g_settings_agents.js:341-350,
 * 10j_engine_now.js:35-40): the chat engine choice lives in localStorage under
 * `gb-model-preference` as `sub:<provider>`; `/api/llm/config` has no `acp`
 * mode server-side (botsettings/src/model_config/mod.rs:49-64), so the choice is
 * never written through it. Switching back to one of the three own modes goes
 * through `PUT /api/llm/config` (settings-model.js putConfig) and clears the
 * subscription preference, mirroring assistant/modules/10_settings_model.js:404-409.
 *
 * The failure banner reads `local_runtime.last_failure` from GET /api/llm/config
 * (assistant/modules/10_settings_model.js:209-215) and recovers through
 * POST /api/llm/local/restart (assistant/modules/10b_settings_model_local.js:229)
 * or a switch to the free model — never a dead button.
 */
(function () {
  var PREF_KEY = "gb-model-preference";
  var EXTRA_MODES = ["acp"];

  var accounts = null;
  var providers = null;
  var accountError = "";
  var asking = false;
  var retrying = false;

  function pref() {
    try {
      return localStorage.getItem(PREF_KEY) || "";
    } catch (e) {
      return "";
    }
  }

  function isSubscription(value) {
    return /^sub:/.test(String(value || ""));
  }

  function providerOf(value) {
    return String(value || "").slice(4).split("/")[0];
  }

  function active() {
    if (!desktopEdition()) return "";
    return isSubscription(pref()) ? "acp" : "";
  }

  function clearPreference() {
    try {
      if (isSubscription(localStorage.getItem(PREF_KEY))) localStorage.removeItem(PREF_KEY);
    } catch (e) {
    }
  }

  function labelOf(provider) {
    var list = providers || [];
    for (var i = 0; i < list.length; i++) {
      if (list[i] && list[i].id === provider) return list[i].label || provider;
    }
    return provider;
  }

  function linked() {
    var list = accounts || [];
    var out = [];
    for (var i = 0; i < list.length; i++) {
      if (list[i] && list[i].status === "linked") out.push(list[i]);
    }
    return out;
  }

  // ── subscription accounts (same data source as the AI accounts panel) ──

  function fetchAccounts(ctx) {
    if (asking) return;
    asking = true;
    ctx.json("/api/ai-accounts")
      .then(function (data) {
        accounts = data.accounts || [];
        providers = data.providers || providers || [];
        accountError = "";
      })
      .catch(function (reason) {
        accountError = reason && reason.message ? reason.message : String(reason || "");
      })
      .then(function () {
        asking = false;
        redraw(ctx);
      });
  }

  function redraw(ctx) {
    var detail = document.getElementById("mdl-detail");
    if (!detail || detail.getAttribute("data-detail-mode") !== "acp") return;
    render(detail, ctx);
  }

  function useInChat(provider, ctx) {
    try {
      localStorage.setItem(PREF_KEY, "sub:" + provider);
    } catch (e) {
      ctx.say(ctx.t("mdl-acp-store-fail", "This browser does not let the page save the chat engine choice."), true);
      return;
    }
    ctx.say(ctx.t("mdl-acp-used", "The chat now uses %a.").replace("%a", labelOf(provider)));
    ctx.renderModes();
    ctx.renderCurrent();
  }

  function render(detail, ctx) {
    if (accounts === null && !accountError && !asking) fetchAccounts(ctx);
    var html = '<p class="mdl-hint">' +
      ctx.esc(ctx.t("mdl-acp-hint", "The agent runs apart from the rest of the system, in an isolated virtual machine on this computer. Your subscription answers through it, and you pick it in the chat engine menu.")) +
      "</p>";
    if (accountError) {
      html += '<p class="mdl-warn">' +
        ctx.esc(ctx.t("mdl-test-fail", "Failed: %e").replace("%e", accountError)) + "</p>" +
        '<button type="button" class="btn-secondary btn-sm" id="mdl-acp-retry">' +
        ctx.esc(ctx.t("mdl-acp-retry", "Try again")) + "</button>";
    } else if (accounts === null) {
      html += '<p class="mdl-muted" role="status" aria-live="polite">' +
        ctx.esc(ctx.t("mdl-loading", "Loading…")) + "</p>";
    } else {
      html += listHtml(ctx);
    }
    detail.innerHTML = html;

    var retry = document.getElementById("mdl-acp-retry");
    if (retry) {
      retry.addEventListener("click", function () {
        accountError = "";
        accounts = null;
        render(detail, ctx);
      });
    }
    var open = document.getElementById("mdl-acp-open");
    if (open) {
      open.addEventListener("click", function () {
        if (typeof window.GBSettingsActivateSection === "function") {
          window.GBSettingsActivateSection("ai-accounts", null);
        }
        if (typeof window.loadAiAccounts === "function") window.loadAiAccounts();
      });
    }
    var buttons = detail.querySelectorAll("[data-acp-use]");
    for (var i = 0; i < buttons.length; i++) {
      buttons[i].addEventListener("click", function (event) {
        useInChat(event.currentTarget.getAttribute("data-acp-use"), ctx);
      });
    }
  }

  function listHtml(ctx) {
    var list = linked();
    if (!list.length) {
      return '<p class="mdl-muted">' +
        ctx.esc(ctx.t("mdl-acp-none", "No subscription account is connected yet.")) + "</p>" +
        '<div class="mdl-actions"><button type="button" class="btn-secondary btn-sm" id="mdl-acp-open">' +
        ctx.esc(ctx.t("mdl-acp-connect", "Connect an account")) + "</button></div>";
    }
    var inUse = providerOf(pref());
    var html = '<ul class="mdl-acp-list">';
    for (var i = 0; i < list.length; i++) {
      var account = list[i];
      var provider = account.provider;
      html += '<li class="mdl-acp-row"><span class="mdl-acp-name">' +
        ctx.esc(labelOf(provider)) +
        (account.account_email ? "<small>" + ctx.esc(account.account_email) + "</small>" : "") +
        "</span>" +
        (provider === inUse
          ? '<span class="mdl-badge">' + ctx.esc(ctx.t("mdl-active", "In use")) + "</span>"
          : '<button type="button" class="btn-primary btn-sm" data-acp-use="' + ctx.esc(provider) + '">' +
            ctx.esc(ctx.t("mdl-acp-use", "Use in chat")) + "</button>") +
        "</li>";
    }
    html += "</ul>";
    if (inUse) {
      html += '<p class="mdl-hint">' +
        ctx.esc(ctx.t("mdl-acp-used", "The chat now uses %a.").replace("%a", labelOf(inUse))) + "</p>";
    }
    return html;
  }

  // ── local runtime last failure ────────────────────────────────────────

  function failureText(lf, ctx) {
    var code = String((lf && lf.code) || "");
    if (code === "engine_too_old") {
      return ctx.t("mdl-fail-too-old", "The inference engine is older than this model. Update the local engine on the On-device AI page and try again.");
    }
    if (code === "not_enough_memory") {
      return ctx.t("mdl-fail-memory", "There is not enough free memory for this model. Pick a smaller one on the On-device AI page.");
    }
    if (code === "engine_integrity_failed") {
      return ctx.t("mdl-fail-integrity", "The engine files changed since the install. Reinstall the local engine on the On-device AI page.");
    }
    return ctx.t("mdl-fail-generic", "The model could not be started.") + (code ? " (" + code + ")" : "");
  }

  function renderFailure(ctx) {
    var box = document.getElementById("mdl-local-failure");
    if (!box) return;
    var cfg = ctx.state.cfg || {};
    var lf = (cfg.local_runtime || {}).last_failure;
    var mode = String(cfg.mode || "");
    var canRetry = !!lf && mode === "local";
    var canSwitch = !!lf && mode !== "free";
    if (!lf || cfg.inconsistent || (!canRetry && !canSwitch)) {
      box.hidden = true;
      return;
    }
    box.hidden = false;
    var text = document.getElementById("mdl-local-failure-text");
    if (text) {
      text.textContent = ctx.t("mdl-local-failed", "The local model %m failed to start. %e")
        .replace("%m", ctx.shortName(lf.model))
        .replace("%e", failureText(lf, ctx));
    }
    var retry = document.getElementById("mdl-local-retry");
    if (retry) retry.hidden = !canRetry;
    var free = document.getElementById("mdl-local-use-free");
    if (free) free.hidden = !canSwitch;
    if (box.dataset.bound) return;
    box.dataset.bound = "1";
    if (retry) {
      retry.addEventListener("click", function () {
        retryLocal(retry, ctx);
      });
    }
    if (free) {
      free.addEventListener("click", function () {
        ctx.putConfig({ mode: "free" }, free);
      });
    }
  }

  function retryLocal(button, ctx) {
    if (retrying) return;
    retrying = true;
    if (button) button.disabled = true;
    ctx.say(ctx.t("mdl-local-retrying", "Starting the local model again…"));
    ctx.json("/api/llm/local/restart", { method: "POST" })
      .then(function () {
        return ctx.reload().then(function () {
          ctx.say(ctx.t("mdl-local-retry-ok", "The local model is running again."));
        });
      })
      .catch(function (reason) {
        var message;
        if (reason && (reason.status === 401 || reason.status === 403)) {
          message = ctx.t("mdl-admin-only", "Only the administrator can change the model.");
        } else {
          message = ctx.t("mdl-test-fail", "Failed: %e")
            .replace("%e", (reason && reason.message) || String(reason));
        }
        return ctx.reload().then(function () {
          ctx.say(message, true);
        });
      })
      .then(function () {
        retrying = false;
        if (button) button.disabled = false;
      });
  }

  function desktopEdition() {
    // GBTAURI is a wrapper that exists in the browser too; only the Tauri
    // runtime injected by the desktop app proves the VM is actually present.
    return !!window.__TAURI_INTERNALS__;
  }

  window.GBSettingsModelExt = {
    // The subscription agent answers through a virtual machine on the user's
    // computer, so the tab only means something in the desktop edition. In the
    // browser (cloud) the three server-side modes remain, and the agent switch
    // stays in the chat engine menu where it is explained.
    get modes() { return desktopEdition() ? EXTRA_MODES : []; },
    active: active,
    clearPreference: clearPreference,
    render: render,
    renderFailure: renderFailure
  };
})();
