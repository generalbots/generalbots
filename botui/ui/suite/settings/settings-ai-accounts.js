"use strict";

(function () {
  var VIBE_AGENTS = ["reasoning", "agentic", "fast"];
  var POLL_MS = 3000;
  var pollTimer = null;

  function t(key, fallback, params) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
  }

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function csrfToken() {
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (e) {
      return "";
    }
  }

  function api(path, options) {
    var headers = { "Content-Type": "application/json" };
    var value = token();
    if (value) headers.Authorization = "Bearer " + value;
    var csrf = csrfToken();
    if (csrf) headers["X-CSRF-Token"] = csrf;
    return fetch(path, Object.assign({ headers: headers, credentials: "same-origin" }, options || {}));
  }

  function json(path, options) {
    return api(path, options).then(function (response) {
      return response.json().catch(function () {
        return {};
      }).then(function (body) {
        if (!response.ok) {
          throw new Error(body.error || body.detail || body.message || "HTTP " + response.status);
        }
        return body;
      });
    });
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  /* Substitutes "{name}" / "{ $name }" when gbT is unavailable and the
     fallback string reaches the DOM untouched. */
  function fill(text, params) {
    return String(text).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function statusLabel(status) {
    switch (status) {
      case "linked": return t("settings-ai-status-linked", "Connected");
      case "connecting": return t("settings-ai-status-connecting", "Connecting…");
      case "expired": return t("settings-ai-status-expired", "Expired");
      case "error": return t("settings-ai-status-error", "Connection failed");
      default: return t("settings-ai-status-off", "Not connected");
    }
  }

  /* Typed message in the panel status line: kind is "ok", "info" or "warn". */
  function say(kind, text) {
    var node = document.getElementById("ai-accounts-status");
    if (!node) return;
    var warn = kind === "warn";
    node.setAttribute("data-kind", kind || "info");
    node.setAttribute("role", warn ? "alert" : "status");
    node.setAttribute("aria-live", warn ? "assertive" : "polite");
    node.setAttribute("aria-atomic", "true");
    node.style.color = warn ? "var(--id-danger-text)" : kind === "ok" ? "var(--id-success-text)" : "";
    node.textContent = text || "";
  }

  /* Product names stay as they are; the descriptions are translated. */
  var TITLES = {
    "claude-code": "Claude Code",
    "chatgpt-plan": "ChatGPT plan",
    "codex-cli": "Codex",
    "antigravity": "Antigravity",
    "free": "Free AI",
  };

  /* The CLI agents and the free AI router expose a model list
     (GET /api/ai-accounts/:id/models); the ChatGPT plan runs its own client
     and has no such list. */
  var CLI_PROVIDERS = ["claude-code", "codex-cli", "antigravity", "free"];

  function hasModelList(provider) {
    return CLI_PROVIDERS.indexOf(provider) >= 0;
  }

  function providerTitle(provider) {
    return TITLES[provider] || provider;
  }

  function providerDesc(provider) {
    switch (provider) {
      case "claude-code":
        return t("settings-ai-desc-claude", "Runs the Claude Code CLI inside your agent VM; the credential never leaves it.");
      case "chatgpt-plan":
        return t("settings-ai-desc-chatgpt", "Uses your ChatGPT plan through the local OAuth loopback; the token lives in Vault.");
      case "codex-cli":
        return t("settings-ai-desc-codex", "Codex CLI subscription flow (setup in progress).");
      case "antigravity":
        return t("settings-ai-desc-antigravity", "Antigravity account flow (setup in progress).");
      case "free":
        return t("settings-ai-desc-free", "Uses free AI providers through the General Bots browser extension; credentials stay in your browser.");
      default:
        return t("settings-ai-desc-generic", "AI account subscription.");
    }
  }

  function pairingOf(account) {
    if (!account) return null;
    if (account.pairing && typeof account.pairing === "object") return account.pairing;
    if (account.pairing_code) {
      return {
        code: account.pairing_code,
        purpose: account.pairing_purpose || "free-ai",
        qr_svg: account.pairing_qr_svg || "",
        verification_uri_complete: account.pairing_verification_uri_complete || "",
        expires_in: account.pairing_expires_in || 0,
      };
    }
    return null;
  }

  function safeSvg(value) {
    var text = String(value || "");
    return text.indexOf("<svg") === 0 && text.indexOf("<script") === -1 ? text : "";
  }

  function pairingHtml(pairing) {
    if (!pairing || !pairing.code) return "";
    var code = String(pairing.code);
    var link = pairing.verification_uri_complete || pairing.verification_uri || "";
    var expires = Number(pairing.expires_in || 0);
    var minutes = expires > 0 ? Math.max(1, Math.ceil(expires / 60)) : 0;
    var qr = safeSvg(pairing.qr_svg);
    return (
      '<div class="ai-pairing" data-ai-pairing="free">' +
        (qr
          ? '<div class="ai-pairing-qr" role="img" aria-label="' +
              escapeHtml(t("settings-ai-pair-qr-alt", "Pairing QR code")) + '">' + qr + "</div>"
          : "") +
        "<strong>" +
          escapeHtml(fill(t("settings-ai-pair-code", "Pairing code: {code} — open the General Bots browser extension → Free AI Router and enter it.", { code: code }), { code: code })) +
        "</strong>" +
        (link
          ? '<div><a class="info-link" href="' + escapeHtml(link) + '" target="_blank" rel="noopener noreferrer">' +
              escapeHtml(t("settings-ai-pair-open", "Open pairing page")) + "</a></div>"
          : "") +
        (minutes > 0
          ? '<div class="setting-desc">' +
              escapeHtml(fill(t("settings-ai-pair-expires", "Code expires in {minutes} minutes.", { minutes: minutes }), { minutes: minutes })) +
            "</div>"
          : "") +
      "</div>"
    );
  }

  function card(account) {
    var provider = account.provider;
    var linked = account.status === "linked";
    var pairing = provider === "free" && !linked ? pairingOf(account) : null;
    var vibeLabel = {
      reasoning: t("settings-ai-vibe-reasoning", "Reasoning"),
      agentic: t("settings-ai-vibe-agentic", "Agentic"),
      fast: t("settings-ai-vibe-fast", "Fast"),
    };
    var agentOptions = VIBE_AGENTS.map(function (agent) {
      return '<option value="' + agent + '">' + escapeHtml(vibeLabel[agent] || agent) + "</option>";
    }).join("");
    return (
      '<div class="setting-row" data-ai-account="' + escapeHtml(provider) + '" style="display:block;padding:14px 0">' +
        '<div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap">' +
          "<div>" +
            "<strong>" + escapeHtml(providerTitle(provider)) + "</strong>" +
            '<div class="setting-desc">' + escapeHtml(providerDesc(provider)) + "</div>" +
          "</div>" +
          '<span class="badge" data-ai-status="' + escapeHtml(provider) + '">' + escapeHtml(statusLabel(account.status)) + "</span>" +
        "</div>" +
        (linked && account.account_email
          ? '<div class="setting-desc">' + escapeHtml(account.account_email) + (account.plan ? " · " + escapeHtml(account.plan) : "") + "</div>"
          : "") +
        (provider === "free" && !linked
          ? '<div data-ai-pairing-slot="free">' + pairingHtml(pairing) + "</div>"
          : "") +
        '<div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;margin-top:10px">' +
          '<button type="button" class="btn-primary btn-sm" data-ai-connect="' + escapeHtml(provider) + '"' + (linked ? " hidden" : "") + ">" + escapeHtml(t("action-connect", "Connect")) + "</button>" +
          '<button type="button" class="btn-secondary btn-sm" data-ai-disconnect="' + escapeHtml(provider) + '"' + (linked ? "" : " hidden") + ">" + escapeHtml(t("action-disconnect", "Disconnect")) + "</button>" +
          (linked
            ? '<button type="button" class="btn-secondary btn-sm" data-ai-use-chat="' + escapeHtml(provider) + '" aria-pressed="false">' + escapeHtml(t("settings-ai-use-chat", "Use in chat")) + "</button>" +
              '<select data-ai-agent="' + escapeHtml(provider) + '" style="padding:8px 10px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-text)">' + agentOptions + "</select>" +
              '<button type="button" class="btn-secondary btn-sm" data-ai-use="' + escapeHtml(provider) + '">' + escapeHtml(t("settings-ai-use-for-vibe", "Use for Vibe")) + "</button>"
            : "") +
        "</div>" +
        (provider === "claude-code" || provider === "codex-cli" || provider === "antigravity"
          ? '<div data-ai-code-row="' + escapeHtml(provider) + '" hidden style="margin-top:10px">' +
              '<input type="text" data-ai-code="' + escapeHtml(provider) + '" placeholder="' + escapeHtml(t("settings-ai-code-placeholder", "Paste the authorization code")) + '" style="width:min(520px,100%);padding:8px 10px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-text)" />' +
              '<button type="button" class="btn-primary btn-sm" data-ai-submit="' + escapeHtml(provider) + '" style="margin-left:8px">' + escapeHtml(t("settings-ai-submit-code", "Submit code")) + "</button>" +
            "</div>"
          : "") +
        (hasModelList(provider) ? '<div data-ai-models="' + escapeHtml(provider) + '"></div>' : "") +
      "</div>"
    );
  }

  function render(accounts) {
    var root = document.getElementById("ai-accounts-list");
    if (!root) return;
    if (!accounts.length) {
      root.innerHTML = '<div class="empty-state"><p>' + escapeHtml(t("settings-ai-no-providers", "No AI account providers are available in this build.")) + "</p></div>";
      if (pollTimer) {
        clearInterval(pollTimer);
        pollTimer = null;
      }
      return;
    }
    var modelPanels = window.GBSettingsAgentModels;
    root.innerHTML = accounts.map(card).join("");
    bind(accounts);
    accounts.forEach(function (account) {
      if (!modelPanels || !hasModelList(account.provider)) return;
      /* The account status decides what the box says: "linked" reads the
         agent's models; any other status paints the explanation. */
      modelPanels.mount(account.provider, account.status);
    });
    if (modelPanels) modelPanels.paintUseInChat();
    var waiting = accounts.some(function (account) {
      return account.status === "connecting" || (account.pairing && account.pairing.code);
    });
    if (waiting && !pollTimer) {
      pollTimer = setInterval(load, POLL_MS);
    } else if (!waiting && pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function paintPairing(provider, pairing) {
    var slot = document.querySelector('[data-ai-pairing-slot="' + provider + '"]');
    if (slot) slot.innerHTML = pairingHtml(pairing);
  }

  function update(provider, nextStatus, message, data) {
    var badge = document.querySelector('[data-ai-status="' + provider + '"]');
    if (badge) badge.textContent = statusLabel(nextStatus);
    var connect = document.querySelector('[data-ai-connect="' + provider + '"]');
    var disconnect = document.querySelector('[data-ai-disconnect="' + provider + '"]');
    if (connect) connect.hidden = nextStatus === "linked";
    if (disconnect) disconnect.hidden = nextStatus !== "linked";
    var row = document.querySelector('[data-ai-code-row="' + provider + '"]');
    if (row) row.hidden = !(nextStatus === "connecting" || nextStatus === "waiting");
    var pairing = data ? (data.pairing || pairingOf(data)) : null;
    if (provider === "free" && pairing && pairing.code) {
      paintPairing(provider, pairing);
      say("info", fill(t("settings-ai-pair-code", "Pairing code: {code} — open the General Bots browser extension → Free AI Router and enter it.", { code: pairing.code }), { code: pairing.code }));
    } else if (data && (data.device_code || data.auth_code)) {
      var code = data.device_code || data.auth_code;
      say("info", fill(t("settings-ai-code-message", "Code: {code} — open the URL and enter this code in your browser.", { code: code }), { code: code }));
    } else if (message) {
      say(nextStatus === "error" ? "warn" : "info", message);
    }
    if (data && data.url) {
      var w = window.GBOpen.external(data.url);
      if (w) { try { w.opener = null; } catch (e) { /* the opener is already null */ } }
    }
  }

  function botId() {
    return json("/api/apps/integrations/context")
      .then(function (context) { return context.bot_id || ""; })
      .catch(function () { return ""; });
  }

  function bind(accounts) {
    accounts.forEach(function (account) {
      var provider = account.provider;
      var connect = document.querySelector('[data-ai-connect="' + provider + '"]');
      if (connect) {
        connect.addEventListener("click", function () {
          connect.disabled = true;
          update(provider, "connecting", t("settings-ai-connect-starting", "Starting the sign-in…"));
          json("/api/ai-accounts/" + encodeURIComponent(provider) + "/connect", {
            method: "POST",
            body: "{}",
          })
            .then(function (data) {
              update(provider, data.status || data.state || "connecting", data.message || "", data);
              if (!pollTimer) pollTimer = setInterval(load, POLL_MS);
            })
            .catch(function (error) { update(provider, "error", error.message); })
            .then(function () { connect.disabled = false; });
        });
      }
      var disconnect = document.querySelector('[data-ai-disconnect="' + provider + '"]');
      if (disconnect) {
        disconnect.addEventListener("click", function () {
          json("/api/ai-accounts/" + encodeURIComponent(provider) + "/disconnect", {
            method: "POST",
            body: "{}",
          })
            .then(function () {
              if (window.GBSettingsAgentModels) window.GBSettingsAgentModels.forget(provider);
              load();
            })
            .catch(function (error) { say("warn", error.message); });
        });
      }
      var submit = document.querySelector('[data-ai-submit="' + provider + '"]');
      if (submit) {
        submit.addEventListener("click", function () {
          var input = document.querySelector('[data-ai-code="' + provider + '"]');
          var code = input ? input.value.trim() : "";
          if (!code) return;
          submit.disabled = true;
          json("/api/ai-accounts/" + encodeURIComponent(provider) + "/code", {
            method: "POST",
            body: JSON.stringify({ code: code }),
          })
            .then(function (data) {
              update(provider, data.status || data.state || "connecting", data.message || "", data);
              if (input) input.value = "";
              load();
            })
            .catch(function (error) { say("warn", error.message); })
            .then(function () { submit.disabled = false; });
        });
      }
      var useChat = document.querySelector('[data-ai-use-chat="' + provider + '"]');
      if (useChat && window.GBSettingsAgentModels) {
        useChat.addEventListener("click", function () { window.GBSettingsAgentModels.useInChat(provider); });
      }
      var use = document.querySelector('[data-ai-use="' + provider + '"]');
      if (use) {
        use.addEventListener("click", function () {
          var select = document.querySelector('[data-ai-agent="' + provider + '"]');
          var agent = select ? select.value : "agentic";
          use.disabled = true;
          botId().then(function (id) {
            if (!id) throw new Error(t("settings-ai-no-active-bot", "No active bot; open a bot first."));
            return json("/api/ai-accounts/" + encodeURIComponent(provider) + "/use-for-vibe", {
              method: "POST",
              body: JSON.stringify({ bot_id: id, agent: agent }),
            });
          })
            .then(function (data) {
              say("ok", fill(t("settings-ai-vibe-assigned", "{provider} assigned to the {agent} Vibe slot ({model}).", {
                provider: data.provider,
                agent: data.agent,
                model: data.model,
              }), {
                provider: data.provider,
                agent: data.agent,
                model: data.model,
              }));
            })
            .catch(function (error) { say("warn", error.message); })
            .then(function () { use.disabled = false; });
        });
      }
    });
  }

  function load() {
    var root = document.getElementById("ai-accounts-list");
    if (!root) return;
    json("/api/ai-accounts")
      .then(function (data) {
        var accounts = data.accounts || [];
        render(accounts);
        var anyLinked = accounts.some(function (account) { return account.status === "linked"; });
        if (!anyLinked) say("info", t("settings-ai-none-connected", "No subscription account is connected yet."));
      })
      .catch(function (error) {
        root.innerHTML = '<div class="empty-state"><p>' + escapeHtml(t("settings-ai-unavailable", "AI accounts unavailable:")) + " " + escapeHtml(error.message) + "</p></div>";
      });
  }

  function openFromHash() {
    if (window.location.hash === "#ai-accounts") load();
  }

  function init() {
    openFromHash();
    document.querySelectorAll('a[href="#ai-accounts"]').forEach(function (link) {
      link.addEventListener("click", function () { setTimeout(load, 0); });
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
  document.addEventListener("click", function (event) {
    var link = event.target && event.target.closest ? event.target.closest('a[href="#ai-accounts"]') : null;
    if (link) setTimeout(load, 0);
  });
  window.addEventListener("hashchange", openFromHash);
  window.loadAiAccounts = load;
})();
