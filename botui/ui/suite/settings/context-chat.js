"use strict";
/* #3470/#3471/#3472 — one contextual-chat handoff for settings, About and
   Vibe. It only ever puts non-secret context (section or component type and a
   preference/file key) plus an editable question into the Chat draft. It never
   sends, never executes, preserves an existing draft, and rechecks access when
   the reference is resolved. */
(function () {
  var panel = null;
  var returnFocus = null;
  var context = null;

  function applyParams(text, params) {
    if (!params) return String(text == null ? "" : text);
    return Object.keys(params).reduce(function (out, name) {
      var pattern = new RegExp("\\{\\s*\\$?\\s*" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
      return out.replace(pattern, String(params[name] == null ? "" : params[name]));
    }, String(text == null ? "" : text));
  }

  function t(key, fallback, params) {
    var value = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (value == null) value = fallback == null ? key : fallback;
    return applyParams(value, params);
  }

  function escapeText(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function buildPanel() {
    if (panel) return panel;
    panel = document.createElement("div");
    panel.className = "gb-context-chat";
    panel.id = "gbContextChat";
    panel.hidden = true;
    panel.innerHTML =
      '<div class="gb-context-chat-card" role="dialog" aria-modal="false" aria-labelledby="gbContextChatTitle">' +
      '<div class="gb-context-chat-head">' +
      '<h2 id="gbContextChatTitle"></h2>' +
      '<button type="button" class="gb-context-chat-close" data-context-close aria-label="" title=""></button>' +
      "</div>" +
      '<div class="gb-context-chat-chip" data-context-chip></div>' +
      '<label class="gb-context-chat-label" for="gbContextChatQuestion"></label>' +
      '<textarea id="gbContextChatQuestion" rows="4" spellcheck="true"></textarea>' +
      '<p class="gb-context-chat-status" role="status" aria-live="polite"></p>' +
      '<div class="gb-context-chat-actions">' +
      '<button type="button" class="btn-secondary" data-context-cancel></button>' +
      '<button type="button" class="btn-primary" data-context-open></button>' +
      "</div></div>";
    document.body.appendChild(panel);
    panel.querySelector("[data-context-close]").addEventListener("click", close);
    panel.querySelector("[data-context-cancel]").addEventListener("click", close);
    panel.querySelector("[data-context-open]").addEventListener("click", handoff);
    panel.addEventListener("keydown", function (event) {
      if (event.key === "Escape" || event.key === "Esc") {
        event.preventDefault();
        close();
      }
    });
    return panel;
  }

  function setText(selector, value) {
    var node = panel && panel.querySelector(selector);
    if (node) node.textContent = value;
  }

  function status(message, isError) {
    var node = panel && panel.querySelector(".gb-context-chat-status");
    if (!node) return;
    node.textContent = message || "";
    node.dataset.state = isError ? "error" : "info";
  }

  function contextLabel(ctx) {
    var section = escapeText(ctx.section || ctx.type || "");
    var key = escapeText(ctx.key || "");
    var extra = escapeText(ctx.context || "");
    var base = key ? t("settings-context-chip", "{section} · {key}", { section: section, key: key }) : section;
    return extra ? base + " · " + extra.slice(0, 160) : base;
  }

  function sharedEntityId(ctx) {
    var raw = [ctx.section || ctx.type || "app", ctx.key || ""].join("-").toLowerCase();
    return ("gbctx-" + raw).replace(/[^a-z0-9_.:-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 118) || "gbctx-app";
  }

  function sharedMount(ctx) {
    if (!window.GBEntityChat || typeof window.GBEntityChat.mount !== "function") return false;
    var label = escapeText(ctx.key || ctx.section || ctx.type || "app");
    window.GBEntityChat.mount({
      title: t("settings-context-title", "Ask about this"),
      entity: {
        type: ctx.type === "component" ? "app" : (ctx.type || "app"),
        id: sharedEntityId(ctx),
        name: label
      },
      context: contextLabel(ctx),
      question: ctx.question || t("settings-context-default-question", "Explain what this setting affects."),
      recheck: function () {
        if (!window.GBSession || !window.GBSession.auth) {
          return { allowed: true };
        }
        var auth = window.GBSession.auth;
        if (auth.is_authenticated === true || auth.status === "authenticated") return { allowed: true };
        return {
          allowed: false,
          message: t("settings-context-denied", "Chat is unavailable for this session. Sign in and try again.")
        };
      }
    });
    return true;
  }

  function open(options) {
    var ctx = options || {};
    if (!ctx.section && !ctx.key) return;
    if (sharedMount(ctx)) return;
    context = ctx;
    buildPanel();
    returnFocus = document.activeElement;
    setText("#gbContextChatTitle", t("settings-context-title", "Ask about this"));
    setText(".gb-context-chat-label", t("settings-context-question", "Your question"));
    setText("[data-context-cancel]", t("action-cancel", "Cancel"));
    setText("[data-context-open]", t("settings-context-open", "Open in Chat"));
    setText("[data-context-close]", "");
    var closeBtn = panel.querySelector("[data-context-close]");
    closeBtn.setAttribute("aria-label", t("action-close", "Close"));
    closeBtn.title = t("action-close", "Close");
    closeBtn.innerHTML = '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg>';
    var chip = panel.querySelector("[data-context-chip]");
    chip.textContent = "";
    var chipText = document.createElement("span");
    chipText.textContent = contextLabel(ctx);
    var remove = document.createElement("button");
    remove.type = "button";
    remove.className = "gb-context-chat-remove";
    remove.setAttribute("aria-label", t("settings-context-remove", "Remove context"));
    remove.title = t("settings-context-remove", "Remove context");
    remove.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg>';
    remove.addEventListener("click", function () {
      context.key = "";
      chipText.textContent = contextLabel(context);
    });
    chip.appendChild(chipText);
    chip.appendChild(remove);
    var question = panel.querySelector("#gbContextChatQuestion");
    question.value = ctx.question || t("settings-context-default-question", "Explain what this setting affects.");
    status("", false);
    panel.hidden = false;
    question.focus();
    question.setSelectionRange(question.value.length, question.value.length);
  }

  function close() {
    if (!panel) return;
    panel.hidden = true;
    context = null;
    if (returnFocus && typeof returnFocus.focus === "function") returnFocus.focus();
  }

  function chatInput() {
    return document.querySelector("#window-body-chat #messageInput") ||
      document.querySelector("#messageInput");
  }

  function openChat() {
    var manager = window.WindowManager;
    if (manager && typeof manager.openDeepLink === "function") {
      manager.openDeepLink("chat", {}, {});
      return true;
    }
    if (window.VibeWindows && typeof window.VibeWindows.openAssistant === "function") {
      window.VibeWindows.openAssistant();
      return true;
    }
    return false;
  }

  function access() {
    if (window.GBSession && typeof window.GBSession.ready === "function") {
      return window.GBSession.ready().then(function () {
        return !!(window.GBSession.isAuthenticated && window.GBSession.isAuthenticated());
      }).catch(function () { return false; });
    }
    return fetch("/api/auth?bot_name=" + encodeURIComponent(window.__INITIAL_BOT_NAME__ || "default"), {
      credentials: "same-origin",
      cache: "no-store"
    }).then(function (response) {
      return response.ok ? response.json() : null;
    }).then(function (data) {
      return !!(data && data.is_authenticated === true);
    }).catch(function () { return false; });
  }

  function waitForInput(tries) {
    var input = chatInput();
    if (input) return Promise.resolve(input);
    if (tries <= 0) return Promise.resolve(null);
    return new Promise(function (resolve) {
      window.setTimeout(function () { resolve(waitForInput(tries - 1)); }, 120);
    });
  }

  function checkRecheck() {
    if (!context || typeof context.recheck !== "function") return Promise.resolve({ allowed: true });
    try {
      return Promise.resolve(context.recheck()).catch(function () { return { allowed: false }; });
    } catch (e) {
      return Promise.resolve({ allowed: false });
    }
  }

  function handoff() {
    if (!context) return;
    var question = (panel.querySelector("#gbContextChatQuestion").value || "").trim();
    if (!question) {
      status(t("settings-context-question-required", "Write a question first."), true);
      return;
    }
    status(t("settings-context-checking", "Checking access…"), false);
    checkRecheck().then(function (verdict) {
      if (verdict === false || (verdict && verdict.allowed === false)) {
        status((verdict && verdict.message) || t("settings-context-denied", "This selection is no longer available. Pick it again."), true);
        return null;
      }
      return access();
    }).then(function (allowed) {
      if (allowed === null || allowed === undefined) return;
      if (!allowed) {
        status(t("settings-context-denied", "Chat is unavailable for this session. Sign in and try again."), true);
        return;
      }
      if (!openChat()) {
        status(t("settings-context-no-chat", "Chat could not be opened in this window."), true);
        return;
      }
      return waitForInput(40).then(function (input) {
        if (!input) {
          status(t("settings-context-no-chat", "Chat could not be opened in this window."), true);
          return;
        }
        var marker = t("settings-context-marker", "Context: {section} · {key}", {
          section: escapeText(context.section || context.type || ""),
          key: escapeText(context.key || "")
        });
        var extra = escapeText(context.context || "");
        if (extra && extra.indexOf(marker) === -1) marker += " · " + extra;
        var previous = input.value || "";
        var separator = previous && !/\s$/.test(previous) ? "\n" : "";
        input.value = previous + separator + marker + "\n" + question;
        input.setSelectionRange(input.value.length, input.value.length);
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.focus({ preventScroll: true });
        close();
      });
    });
  }

  var lastControl = null;
  document.addEventListener("focusin", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    if (!target.closest("[data-gb-app='settings']")) return;
    var control = target.closest("input, select, textarea, button");
    if (control && (control.name || control.id)) lastControl = control;
  });

  function activeSection() {
    var section = document.querySelector(".settings-section.active");
    return section && section.id ? section.id.replace(/-section$/, "") : "settings";
  }

  function sectionKey() {
    if (lastControl && lastControl.isConnected) {
      return lastControl.name || lastControl.id || "";
    }
    var control = document.querySelector(".settings-section.active [name], .settings-section.active [id^='settings-']");
    return control ? (control.name || control.id || "") : "";
  }

  function enhanceSettings() {
    var section = document.querySelector(".settings-section.active");
    if (!section) return;
    var header = section.querySelector(".section-header");
    if (!header || header.querySelector(".gb-context-chat-open")) return;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "btn-secondary btn-sm gb-context-chat-open";
    button.textContent = t("settings-context-explain", "Explain what this setting affects");
    button.addEventListener("click", function () {
      open({
        section: activeSection(),
        key: sectionKey(),
        question: t("settings-context-default-question", "Explain what this setting affects.")
      });
    });
    header.appendChild(button);
  }

  document.addEventListener("htmx:load", enhanceSettings);
  document.addEventListener("htmx:afterSwap", enhanceSettings);
  document.addEventListener("click", function (event) {
    var nav = event.target && event.target.closest && event.target.closest(".settings-nav a[href^='#']");
    if (nav) window.setTimeout(enhanceSettings, 30);
  }, true);
  window.addEventListener("gb-settings-section", function () { window.setTimeout(enhanceSettings, 30); });
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", enhanceSettings);
  else enhanceSettings();

  window.GBContextChat = { open: open, close: close };
})();
