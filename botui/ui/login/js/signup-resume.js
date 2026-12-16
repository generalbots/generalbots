"use strict";
/* #4230 — pure signup/resume response classification for the login host.
 * Frontend wiring must load this before use; it performs no DOM, network,
 * storage or credential writes. The server response is the sole authority
 * for ready/pending/verification state. */
(function (root, factory) {
  var api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  root.GBSignupResume = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  var TERMINAL = {
    ready: true,
    quote_requested: true,
    needs_template_choice: true,
    failed: true,
    expired: true,
    cancelled: true
  };

  function classify(body) {
    var data = body && typeof body === "object" ? body : {};
    var state = typeof data.state === "string" && data.state ? data.state : "failed";
    var quoteOnly = data.quote_only === true;
    var verificationRequired = data.verification_required === true || state === "awaiting_verification";
    var setupPending = data.setup_pending === true ||
      state === "verified_setup_pending" ||
      state === "provisioning" ||
      state === "needs_template_choice" ||
      state === "failed";
    var ready = data.ready === true && state === "ready" && !quoteOnly &&
      !verificationRequired && !setupPending;
    var terminal = data.terminal === true || TERMINAL[state] === true;
    var request = data.private_cloud_request;
    var privateCloudRequest = quoteOnly && request &&
      typeof request === "object" && !Array.isArray(request) ? request : null;
    return {
      state: state,
      verificationRequired: verificationRequired,
      setupPending: setupPending,
      quoteOnly: quoteOnly,
      ready: ready,
      terminal: terminal,
      pollingPaused: data.polling_paused === true,
      canRetry: data.can_retry === true,
      canResend: data.can_resend === true,
      canStartOver: data.can_start_over === true,
      nextAction: typeof data.next_action === "string" ? data.next_action : (ready ? "open_home" : "verify_email"),
      firstBotId: ready && typeof data.first_bot_id === "string" ? data.first_bot_id : null,
      privateCloudRequest: privateCloudRequest,
      supportReference: typeof data.support_reference === "string" ? data.support_reference : "",
      resendAfterSeconds: typeof data.resend_after_seconds === "number" &&
        isFinite(data.resend_after_seconds) ? data.resend_after_seconds : null
    };
  }

  function canNotifyEmbeddedParent(body) {
    var c = classify(body);
    return c.ready && !c.verificationRequired && !c.setupPending && !c.quoteOnly;
  }

  function navigationTarget(body) {
    var c = classify(body);
    if (c.ready) return "home";
    if (c.state === "quote_requested" || c.quoteOnly) return "quote_request";
    if (!c.verificationRequired && c.setupPending) return "setup_pending";
    if (c.state === "cancelled" || c.state === "expired") return "sign_up";
    return "verify_email";
  }

  function nextPollDelayMs(body, clientPolls) {
    var c = classify(body);
    if (c.terminal || c.pollingPaused || c.ready) return null;
    var polls = typeof clientPolls === "number" && isFinite(clientPolls) && clientPolls > 0
      ? clientPolls
      : 0;
    if (polls >= 60) return null;
    var serverSeconds = typeof body === "object" && body &&
      typeof body.refresh_after_seconds === "number" &&
      isFinite(body.refresh_after_seconds)
      ? body.refresh_after_seconds
      : 5;
    return Math.max(1000, Math.min(serverSeconds * 1000, 30000));
  }

  var BLOCKED_KEYS = ["__proto__", "constructor", "prototype"];
  var SECRET_KEY_MARKERS = ["token", "password", "passwd", "secret", "authorization",
    "cookie", "credential", "session"];

  function isUnsafeKey(key) {
    var lower = String(key).toLowerCase();
    if (BLOCKED_KEYS.indexOf(lower) !== -1) return true;
    return SECRET_KEY_MARKERS.some(function (marker) {
      return lower.indexOf(marker) !== -1;
    });
  }

  function actionPayload(action, extra) {
    var payload = { action: action };
    if (extra && typeof extra === "object" && !Array.isArray(extra)) {
      Object.keys(extra).forEach(function (key) {
        if (isUnsafeKey(key)) return;
        payload[key] = extra[key];
      });
    }
    return payload;
  }

  return {
    classify: classify,
    canNotifyEmbeddedParent: canNotifyEmbeddedParent,
    navigationTarget: navigationTarget,
    nextPollDelayMs: nextPollDelayMs,
    actionPayload: actionPayload
  };
});
