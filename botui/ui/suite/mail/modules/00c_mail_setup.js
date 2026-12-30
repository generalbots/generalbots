"use strict";
/*
 * #3831 — Mail onboarding/setup failures.
 * A first-run mailbox has no sender yet. The old path let server vocabulary
 * reach the editor: an unconfigured account printed `smtp_server, smtp_port,
 * username, password`, an unformatted catalog entry printed `{ $message }`,
 * and a raw service answer could print anything. This module is the single
 * owner of the setup vocabulary. It turns a failure code or raw server answer
 * into a short human message and one next action (Add account / Retry /
 * Choose account), free of field identifiers, placeholders and transport detail.
 */
(function () {
  var FIELD_NAMES = [
    "account_id", "auth_mode", "display_name", "from_address", "imap_port",
    "imap_server", "is_active", "is_primary", "oauth_provider", "password",
    "password_encrypted", "reply_to", "smtp_port", "smtp_server", "use_ssl",
    "user_id", "username",
  ];
  var FIELD_PATTERN = new RegExp(
    "(^|[^a-z0-9_])(" + FIELD_NAMES.join("|") + ")(?=$|[^a-z0-9_])", "i",
  );
  var PLACEHOLDER_PATTERNS = [
    /\{\s*\$\s*[a-zA-Z_][\w.]*\s*\}/g, /* Fluent: { $message } */
    /\$\{\s*[a-zA-Z_][\w.]*\s*\}/g, /* Template literal: ${message} */
    /\{[a-zA-Z_][\w.]*\}/g, /* Simple formatter: {message} */
  ];
  var INTERNAL_PATTERNS = [
    /\[mail-ui-[a-z0-9-]+\]/i,
    /\bEma?ilError\b/i,
    /\bDB connection error\b/i,
    /\bTask join error\b/i,
    /\b(?:panicked|RUST_BACKTRACE)\b/i,
    /\b(?:diesel|postgres|axum)\b/i,
    /\b(?:internal server error|bad gateway|service unavailable)\b/i,
    /\b(?:stack trace|backtrace)\b/i,
    /\.rs:\d+/,
    /<\/?[a-z][^>]*>/i,
  ];
  /* One error state: message, consequence/next step, one action. The English
   * text is only a fallback; every key lives in the locale catalogs. */
  function state(code, messageKey, message, detailKey, detail, action, actionKey, actionLabel) {
    return {
      code: code, tone: "error",
      messageKey: messageKey, message: message,
      detailKey: detailKey, detail: detail,
      action: action, actionLabelKey: actionKey, actionLabel: actionLabel,
    };
  }
  var STATES = {
    missing_sender: state(
      "missing_sender", "mail-setup-missing-sender",
      "Add an email account to send this message. Nothing was sent.",
      "mail-setup-missing-sender-detail",
      "Your message is still open. After you set up the account, review it and press Send.",
      "add-account", "mail-add-account", "Add account",
    ),
    auth_expired: state(
      "auth_expired", "mail-setup-auth-expired",
      "Your mail sign-in has expired or was rejected. Nothing was sent.",
      "mail-setup-auth-expired-detail",
      "Sign in to the account again, then retry sending. Your message is still open.",
      "retry", "action-retry", "Retry",
    ),
    permission: state(
      "permission", "mail-setup-permission",
      "This account is not allowed to send mail. Nothing was sent.",
      "mail-setup-permission-detail",
      "Use another sender or ask an administrator for permission, then try again.",
      "add-account", "mail-add-account", "Add account",
    ),
    load_failed: state(
      "load_failed", "mail-setup-load-failed",
      "Could not load your mail accounts. Nothing was sent.",
      "mail-setup-load-failed-detail",
      "Check your connection and try again.",
      "retry", "action-retry", "Retry",
    ),
    server_unreachable: state(
      "server_unreachable", "mail-setup-unreachable",
      "Could not reach the mail server. Nothing was sent.",
      "mail-setup-unreachable-detail",
      "Check your connection and the account's server settings, then retry.",
      "retry", "action-retry", "Retry",
    ),
    account_not_selected: state(
      "account_not_selected", "mail-setup-choose-account",
      "Choose an account to send this message. Nothing was sent.",
      "mail-setup-choose-account-detail",
      "Select one of your mail accounts and press Send again.",
      "choose-account", "mail-setup-choose-account-action", "Choose account",
    ),
    loading: {
      code: "loading", tone: "status",
      messageKey: "mail-setup-loading", message: "Loading your mail accounts…",
      detail: "", action: "none", actionLabel: "",
    },
    unknown: state(
      "unknown", "mail-setup-unknown",
      "Mail could not send this message. Nothing was sent.",
      "mail-setup-unknown-detail",
      "Try again. If it keeps happening, check the account setup.",
      "retry", "action-retry", "Retry",
    ),
  };
  var ALIASES = {
    "add-account": "missing_sender", "account_missing": "missing_sender",
    "auth": "auth_expired", "auth-failed": "auth_expired",
    "authentication-required": "auth_expired", "expired": "auth_expired",
    "forbidden": "permission", "missing-account": "missing_sender",
    "missing-sender": "missing_sender", "no-account": "missing_sender",
    "no_account": "missing_sender", "no_sender": "missing_sender",
    "not-allowed": "permission", "not-configured": "missing_sender",
    "not_configured": "missing_sender", "not-authorized": "auth_expired",
    "permission-denied": "permission", "sender-missing": "missing_sender",
    "sender_missing": "missing_sender", "sign-in-expired": "auth_expired",
    "unauthorized": "auth_expired",
  };
  /* Keys owned by Mail setup. Their call-site fallback may still be the old
   * technical sentence, so these keys never use it. */
  var TRANSLATION_KEYS = {
    "error-email-send-failed": "auto",
    "mail-ui-auth-failed": "auth_expired",
    "mail-ui-no-account": "missing_sender",
    "mail-ui-not-configured": "missing_sender",
    "mail-ui-oauth-not-connected": "auth_expired",
    "mail-ui-unreachable": "server_unreachable",
  };
  var STATUS_CODES = [
    "missing_sender", "auth_expired", "permission", "load_failed",
    "server_unreachable", "account_not_selected", "unknown",
  ];
  var baseTranslator = typeof window !== "undefined" && typeof window.gbT === "function"
    ? window.gbT : null;
  function t(key, fallback) {
    var translator = baseTranslator;
    if (typeof translator !== "function" && typeof window !== "undefined" &&
        typeof window.gbT === "function" && !window.gbT.__gbMailSetupGuard) {
      translator = window.gbT;
    }
    if (typeof translator === "function") {
      var value = translator(key, fallback);
      if (value !== null && value !== undefined && String(value).trim()) return String(value);
    }
    return fallback;
  }
  function copy(s) {
    return {
      code: s.code, tone: s.tone,
      message: s.messageKey ? t(s.messageKey, s.message) : s.message,
      detail: s.detailKey ? t(s.detailKey, s.detail) : s.detail,
      action: s.action,
      actionLabel: s.actionLabelKey ? t(s.actionLabelKey, s.actionLabel) : s.actionLabel,
    };
  }
  function stripPlaceholders(value) {
    var text = String(value == null ? "" : value);
    PLACEHOLDER_PATTERNS.forEach(function (pattern) {
      text = text.replace(pattern, " ");
    });
    return text.replace(/\s+/g, " ").trim();
  }
  function hasFieldName(value) {
    return FIELD_PATTERN.test(String(value == null ? "" : value));
  }
  function hasInternalDetail(value) {
    var text = String(value == null ? "" : value);
    return INTERNAL_PATTERNS.some(function (pattern) { return pattern.test(text); });
  }
  function isCleanDetail(value) {
    var text = stripPlaceholders(value);
    if (!text || text.length > 240) return "";
    if (hasFieldName(text) || hasInternalDetail(text)) return "";
    if (!/[a-z]/i.test(text)) return "";
    return text;
  }
  function canonicalCode(value) {
    var text = String(value == null ? "" : value).trim();
    if (!text) return "missing_sender";
    var key = text.toLowerCase();
    if (STATES[key]) return key;
    if (ALIASES[key]) return ALIASES[key];
    if (/missing[_ -]?sender|no[_ -]?account|not[_ -]?configured|missing[_ -]?account|add (?:an )?(?:email )?account|no mail account|account not found/.test(key)) {
      return "missing_sender";
    }
    if (/permission|forbidden|not allowed|denied|access[_ -]?denied|\b403\b/.test(key)) {
      return "permission";
    }
    if (/expired|rejected|sign[_ -]?in|log[_ -]?in|unauthori[sz]ed|authentication required|\b401\b|oauth|token|session/.test(key)) {
      return "auth_expired";
    }
    /* Reachability of the mail/SMTP server is not an account-list load failure. */
    if (/could not reach|can(?:not|'t) reach|unreachable|connection refused|econnrefused|smtp.*(?:failed|refused|timeout)|mail server.*(?:failed|refused|timeout)|contactar.*servidor|joindre.*serveur|raggiungere.*server|связаться с.*сервер|サーバーに接続できません|서버에 연결하지 못|无法连接.*服务器/.test(key)) return "server_unreachable";
    if (/load|could not fetch|failed to fetch|network|offline|timeout|timed out|connection|unavailable/.test(key)) return "load_failed";
    /* A sentence that still lists account columns is a setup gap in any
     * language. The field list is never shown. */
    if (hasFieldName(text)) return "missing_sender";
    return "unknown";
  }
  function stateFor(code) {
    return copy(STATES[canonicalCode(code)] || STATES.unknown);
  }
  function sanitizeText(value) {
    var text = stripPlaceholders(value);
    if (!text) return stateFor("unknown").message;
    var code = canonicalCode(text);
    if (code !== "unknown") return stateFor(code).message;
    if (hasFieldName(text) || hasInternalDetail(text)) return stateFor("unknown").message;
    return text;
  }
  function describe(value) {
    var raw = typeof value === "string" ? value : value && value.message;
    var hasCode = value && typeof value === "object" && value.code;
    var codeKey = typeof value === "string" ? value.trim().toLowerCase() : "";
    var codeIsCanned = !!(codeKey && (STATES[codeKey] || ALIASES[codeKey]));
    var state = stateFor(hasCode ? value.code : raw);
    /* A known code has deterministic copy. An unknown raw answer only keeps a
     * detail that is already clean; server field names never get through. */
    if (state.code === "unknown" && raw && !codeIsCanned) {
      var detail = isCleanDetail(raw);
      if (detail) state.detail = detail;
    }
    return state;
  }
  function textOf(value) {
    var s = value && value.message && value.action ? value : describe(value);
    return s.detail ? s.message + " " + s.detail : s.message;
  }
  function translatorText(key, fallback, params, original) {
    var mapped = TRANSLATION_KEYS[key];
    if (!mapped) {
      /* Every other key belongs to another app: pass it through untouched. */
      return typeof original === "function"
        ? original(key, fallback, params)
        : fallback == null ? key : fallback;
    }
    if (mapped === "auto") {
      var detail = params && params.message ? String(params.message) : "";
      var failure = describe(detail || "unknown");
      /* Keep a clean human cause (e.g. "At least one recipient is required")
       * but drop a raw service body or any field list. */
      if (failure.code === "unknown") {
        var safe = isCleanDetail(detail);
        return safe || failure.message;
      }
      return failure.message;
    }
    return stateFor(mapped).message;
  }
  function guardTranslator(translator) {
    var original = typeof translator === "function" ? translator
      : typeof window !== "undefined" && typeof window.gbT === "function" ? window.gbT : null;
    if (!original) return null;
    if (original.__gbMailSetupGuard) return original;
    var guarded = function (key, fallback, params) {
      return translatorText(key, fallback, params, original);
    };
    guarded.__gbMailSetupGuard = true;
    guarded.__gbMailSetupOriginal = original;
    return guarded;
  }
  function installTranslatorGuard() {
    if (typeof window === "undefined") return false;
    var guarded = guardTranslator(window.gbT);
    if (!guarded) return false;
    window.gbT = guarded;
    return true;
  }
  /* The add-account form reports through the shared toast helper with
   * `Add account error: <server text>`. Keep that path human too. Other apps
   * and other Mail notifications pass through untouched. */
  function installNotificationGuard() {
    if (typeof window === "undefined" || typeof window.showNotification !== "function") {
      return false;
    }
    var original = window.showNotification;
    if (original.__gbMailSetupGuard) return true;
    var guarded = function (message, kind) {
      var match = /^(Add account error|Sign-in error)\s*:\s*(.*)$/i.exec(String(message == null ? "" : message));
      if (!match) return original.apply(this, arguments);
      return original.call(this, textOf(describe(match[2])), kind || "error");
    };
    guarded.__gbMailSetupGuard = true;
    guarded.__gbMailSetupOriginal = original;
    window.showNotification = guarded;
    return true;
  }
  function retrySend() {
    if (typeof document === "undefined") return false;
    var send = document.querySelector('#compose-form button[type="submit"]');
    if (send && typeof send.click === "function") {
      send.click();
      return true;
    }
    return false;
  }
  function defaultRetry(state) {
    if (state && state.code === "load_failed" && typeof window !== "undefined" &&
        typeof window.loadMailAccounts === "function") {
      window.loadMailAccounts(true);
      return true;
    }
    return retrySend();
  }
  function runAction(action, handlers) {
    var options = handlers || {};
    if (action === "add-account") {
      if (typeof options.addAccount === "function") { options.addAccount(); return true; }
      if (typeof window !== "undefined" && typeof window.openAddAccount === "function") {
        window.openAddAccount();
        return true;
      }
      return false;
    }
    if (action === "retry") {
      if (typeof options.retry === "function") { options.retry(); return true; }
      return defaultRetry(options.state);
    }
    if (action === "choose-account") {
      if (typeof options.chooseAccount === "function") { options.chooseAccount(); return true; }
      if (typeof document !== "undefined") {
        var picker = document.getElementById("compose-account");
        if (picker && typeof picker.focus === "function") { picker.focus(); return true; }
      }
      return false;
    }
    return false;
  }
  function actionButton(s, handlers) {
    if (!s || s.action === "none" || !s.actionLabel) return null;
    if (typeof document === "undefined" || typeof document.createElement !== "function") return null;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn-link mail-setup-action";
    button.textContent = s.actionLabel;
    button.setAttribute("data-mail-setup-action", s.action);
    button.addEventListener("click", function (event) {
      if (event && typeof event.preventDefault === "function") event.preventDefault();
      runAction(s.action, handlers);
    });
    return button;
  }
  function hasActionButton(region) {
    var children = region && region.children ? region.children : [];
    for (var i = 0; i < children.length; i += 1) {
      var child = children[i];
      if (child && typeof child.getAttribute === "function" &&
          child.getAttribute("data-mail-setup-action")) return true;
    }
    return false;
  }
  /* Match text the composer already shows. The translator guard returns the
   * state message, so the region needs no private attribute from compose. */
  function stateFromText(value) {
    var text = String(value == null ? "" : value).trim();
    if (!text) return null;
    for (var i = 0; i < STATUS_CODES.length; i += 1) {
      var s = stateFor(STATUS_CODES[i]);
      if (text === s.message || text === textOf(s)) return s;
    }
    return null;
  }
  function decorateStatusRegion(region) {
    if (!region || hasActionButton(region)) return null;
    var s = stateFromText(region.textContent);
    if (!s || s.action === "none") return null;
    var button = actionButton(s, {
      state: s,
      retry: function () { defaultRetry(s); },
    });
    if (button && typeof region.appendChild === "function") region.appendChild(button);
    return s;
  }
  function watchComposeStatus() {
    if (typeof document === "undefined" || typeof document.getElementById !== "function") return;
    var region = document.getElementById("compose-status");
    if (!region) {
      /* HTMX inserts the fragment after this script; one deferred retry sees
       * the composer without polling forever. */
      if (!window.__gbMailSetupStatusRetry) {
        window.__gbMailSetupStatusRetry = true;
        setTimeout(function () {
          window.__gbMailSetupStatusRetry = false;
          watchComposeStatus();
        }, 0);
      }
      return;
    }
    decorateStatusRegion(region);
    if (typeof MutationObserver !== "function" || region.__gbMailSetupWatched) return;
    region.__gbMailSetupWatched = true;
    var observer = new MutationObserver(function () { decorateStatusRegion(region); });
    observer.observe(region, { childList: true, subtree: true, characterData: true });
  }
  function applyTo(region, failure, handlers) {
    if (!region) return null;
    var s = failure && failure.message ? failure : describe(failure);
    region.textContent = textOf(s);
    var button = actionButton(s, handlers);
    if (button && typeof region.appendChild === "function") region.appendChild(button);
    return s;
  }
  /* The four first-run states from #3831: still loading, could not load,
   * choose an existing account, and no account configured. */
  function senderState(input) {
    var value = input || {};
    if (value.loading) return stateFor("loading");
    if (value.error === true || value.loadFailed === true) return stateFor("load_failed");
    if (value.error) return describe(value.error);
    var accounts = Array.isArray(value.accounts) ? value.accounts : [];
    if (!accounts.length) return stateFor("missing_sender");
    if (!value.selected) return stateFor("account_not_selected");
    return {
      code: "ready", tone: "status", message: "", detail: "", action: "none", actionLabel: "",
    };
  }
  window.GBMailSetup = {
    states: STATES,
    codes: ["missing_sender", "auth_expired", "permission", "load_failed", "server_unreachable", "unknown"],
    senderState: senderState,
    classify: function (value) { return canonicalCode(value); },
    describe: describe,
    mapFailure: describe,
    describeFailure: describe,
    text: textOf,
    messageFor: function (value) { return describe(value).message; },
    actionFor: function (value) { return describe(value).action; },
    sanitize: sanitizeText,
    hasFieldName: hasFieldName,
    isRawFieldName: hasFieldName,
    guardTranslator: guardTranslator,
    installTranslatorGuard: installTranslatorGuard,
    installNotificationGuard: installNotificationGuard,
    actionButton: actionButton,
    decorateStatusRegion: decorateStatusRegion,
    watchComposeStatus: watchComposeStatus,
    runAction: runAction,
    applyTo: applyTo,
  };
  /* Loaded before the composer: later `mailT` setup lookups are guarded and
   * the status watcher adds the next action after the message is written. */
  installTranslatorGuard();
  installNotificationGuard();
  if (typeof document !== "undefined" && document.addEventListener) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", watchComposeStatus);
    } else {
      watchComposeStatus();
    }
  }
})();
