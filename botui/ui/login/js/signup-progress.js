/* #4230. The server owns the attempt. Never replay account creation here. */
(function () {
  "use strict";
  var api = window.GBSignupResume;
  var byId = function (id) { return document.getElementById(id); };
  var panel = byId("signup-progress");
  var form = byId("signup-form");
  if (!api || !panel || !form) return;
  var heading = byId("signup-progress-title");
  var live = byId("signup-progress-message");
  var signIn = byId("signup-progress-login");
  var buttons = Array.from(panel.querySelectorAll("button[data-action]"));
  var current = null, request = null, timer = null, polls = 0, leaving = false;
  var states = ["awaiting_verification", "verified_setup_pending", "provisioning",
    "ready", "quote_requested", "needs_template_choice", "failed", "expired", "cancelled"];

  function cancel() {
    clearTimeout(timer);
    timer = null;
    if (request) request.abort();
    request = null;
  }

  function message(text) {
    if (live.textContent !== text) live.textContent = text;
  }

  function reset() {
    cancel();
    current = null;
    polls = 0;
    var focusForm = panel.contains(document.activeElement);
    form.hidden = false;
    panel.hidden = true;
    byId("signup-btn").disabled = false;
    if (focusForm) {
      var review = window.__gbSignupReview;
      if (review && typeof review.goToStep === "function") review.goToStep(0);
      else byId("signup-name").focus();
    }
  }

  function render(body) {
    if (!body || !states.includes(body.state)) return false;
    cancel();
    if (body.state === "cancelled" || body.cancelled === true) { reset(); return true; }
    var first = panel.hidden;
    var state = api.classify(body);
    current = state;
    byId("signup-password").value = "";
    byId("signup-live").textContent = "";
    form.hidden = true;
    panel.hidden = false;
    var text = _t("signup-resume-pending", "We’re setting up your workspace.");
    if (state.verificationRequired) text = _t("auth-check-email", "Please check your email to verify your account");
    else if (state.ready) text = _t("signup-resume-ready", "Your workspace is ready. Sign in to continue.");
    else if (state.state === "quote_requested") text = _t("signup-resume-quote", "Your Private Cloud request was received. Use your support reference to follow up.");
    else if (state.state === "expired") text = _t("signup-resume-expired", "This setup session has ended.");
    else if (state.terminal || state.pollingPaused || polls >= 60) text = _t("signup-resume-paused", "Setup is paused. Check the status before trying again.");
    message(text);
    ["reference", "bot"].forEach(function (key) {
      var value = key === "bot" ? state.firstBotId : state.supportReference;
      var row = byId("signup-progress-" + key);
      row.hidden = !value;
      row.querySelector("strong").textContent = value || "";
    });
    signIn.hidden = !(state.ready || state.verificationRequired);
    var allowed = {
      status: !state.ready && state.state !== "quote_requested",
      retry: state.canRetry && state.state !== "needs_template_choice",
      template: state.canRetry && state.state === "needs_template_choice",
      resend: state.canResend && !(state.resendAfterSeconds > 0),
      start_over: state.canStartOver
    };
    var moveFocus = first;
    buttons.forEach(function (button) {
      if (!allowed[button.dataset.action] && button === document.activeElement) moveFocus = true;
      button.hidden = !allowed[button.dataset.action];
    });
    if (moveFocus) heading.focus();
    var delay = api.nextPollDelayMs(body, polls);
    if (delay !== null && !document.hidden && !leaving) {
      timer = setTimeout(function () { check("status", true); }, delay);
    }
    return true;
  }

  async function check(action, automatic) {
    if (request || leaving || (automatic && (document.hidden || polls >= 60))) return;
    clearTimeout(timer);
    if (automatic) polls++;
    var controller = new AbortController();
    request = controller;
    var timeout = setTimeout(function () { controller.abort(); }, 15000);
    if (!current) byId("signup-btn").disabled = true;
    panel.setAttribute("aria-busy", "true");
    try {
      var payload = action === "template" ? api.actionPayload("retry", { use_default_template: true }) : api.actionPayload(action);
      var response = await fetch("/api/cloud/auth/signup", {
        method: "POST", credentials: "same-origin", cache: "no-store",
        headers: { "Content-Type": "application/json" },
        signal: controller.signal, body: JSON.stringify(payload)
      });
      if (request !== controller) return;
      if (response.status === 401) { reset(); return; }
      var body = await response.json();
      if (request !== controller) return;
      if (!render(body)) throw new Error("unavailable");
    } catch (_) {
      if (request !== controller) return;
      if (current) message(_t("signup-resume-error", "We couldn’t check your setup. Try again."));
      if (action === "status" && automatic && current && polls < 60 && !document.hidden && !leaving) {
        timer = setTimeout(function () { check("status", true); }, 5000);
      }
    } finally {
      clearTimeout(timeout);
      if (request === controller) request = null;
      if (!request) panel.removeAttribute("aria-busy");
      if (!current && !request) byId("signup-btn").disabled = false;
    }
  }

  buttons.forEach(function (button) {
    button.addEventListener("click", function () {
      if (!current || button.hidden || request) return;
      var action = button.dataset.action;
      if (action === "start_over" && !window.confirm(_t("signup-resume-confirm", "Cancel this setup and start over?"))) return;
      check(action, false);
    });
  });
  document.addEventListener("visibilitychange", function () {
    clearTimeout(timer);
    if (!document.hidden && current && !current.terminal && !current.pollingPaused) check("status", true);
  });
  window.addEventListener("pagehide", function () { leaving = true; cancel(); });
  window.addEventListener("pageshow", function (event) {
    leaving = false;
    if (event.persisted) check("status", false);
  });
  window.GBSignupProgress = {
    render: render,
    beginCreate: function () {
      if (current || request) return false;
      cancel();
      polls = 0;
      return true;
    },
    recover: function () { return check("status", false); }
  };
  check("status", false);
})();
