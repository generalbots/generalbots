(function () {
  "use strict";

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }

  function storageGet(key) {
    try {
      return window.localStorage.getItem(key) || "";
    } catch (e) {
      return "";
    }
  }

  function storageSet(key, value) {
    try {
      window.localStorage.setItem(key, value);
    } catch (e) {
      window.__gbLogError && window.__gbLogError(e, "entity-chat.storage");
    }
  }

  function visibleChatInput() {
    var inputs = document.querySelectorAll("#messageInput, textarea#messageInput");
    for (var i = 0; i < inputs.length; i++) {
      var input = inputs[i];
      if (input && input.isConnected && input.offsetParent !== null) return input;
    }
    return null;
  }

  function openChat(message) {
    var input = visibleChatInput();
    if (input) {
      var existing = String(input.value || "");
      input.value = existing.trim() ? existing.replace(/\s+$/, "") + "\n\n" + message : message;
      input.dispatchEvent(new Event("input", { bubbles: true }));
      try { input.focus({ preventScroll: true }); } catch (e) { input.focus(); }
      return "draft";
    }
    if (typeof window.openDeepLink === "function") {
      window.openDeepLink("chat", { message: message });
      return "chat";
    }
    if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
      window.WindowManager.openDeepLink("chat", { message: message });
      return "chat";
    }
    try {
      var bot = (window.GBSession && window.GBSession.botName && window.GBSession.botName()) || "default";
      window.location.assign("/chat/" + encodeURIComponent(bot) + "?message=" + encodeURIComponent(message));
      return "navigate";
    } catch (e) {
      return "unavailable";
    }
  }

  function sessionReady() {
    var S = window.GBSession;
    if (!S || typeof S.probe !== "function") return Promise.resolve(true);
    return S.probe(undefined, true).then(function (auth) {
      return !!(auth && (auth.is_authenticated === true || auth.status === "authenticated"));
    }).catch(function () { return false; });
  }

  function buildMessage(question, context) {
    var parts = [];
    if (question.trim()) parts.push(question.trim());
    if (context && (context.label || context.detail)) {
      parts.push(t("entity-chat-context-prefix", "Context:") + " " + (context.label || ""));
      if (context.detail) parts.push(context.detail);
    }
    parts.push(t("entity-chat-no-auto-note", "For review only. Nothing was sent or executed."));
    return parts.join("\n");
  }

  function mount(options) {
    var opts = options || {};
    var appId = String(opts.appId || "entity");
    var root = typeof opts.root === "string" ? document.getElementById(opts.root) : opts.root;
    if (!root) return null;
    if (root.__gbEntityChat) return root.__gbEntityChat;
    var draftKey = "gb.entity-chat." + appId + ".draft";
    var openKey = "gb.entity-chat." + appId + ".open";
    var state = { context: null, open: false, preview: null };

    root.classList.add("gb-entity-chat-mount");
    root.innerHTML = "";

    var trigger = el("button", "gb-entity-chat-trigger");
    trigger.type = "button";
    trigger.setAttribute("aria-expanded", "false");
    trigger.setAttribute("aria-controls", "gb-entity-chat-panel-" + appId);
    trigger.innerHTML = '<span aria-hidden="true">\u2728</span><span></span>';
    trigger.lastChild.textContent = t("entity-chat-open", "Ask assistant");

    var panel = el("section", "gb-entity-chat");
    panel.id = "gb-entity-chat-panel-" + appId;
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-modal", "false");
    panel.hidden = true;

    var head = el("div", "gb-entity-chat-head");
    var title = el("h4", "gb-entity-chat-title", t("entity-chat-title", "Ask about this selection"));
    var close = el("button", "gb-entity-chat-close", "\u00d7");
    close.type = "button";
    close.setAttribute("aria-label", t("action-close", "Close"));
    head.appendChild(title);
    head.appendChild(close);

    var chipRow = el("div", "gb-entity-chat-chip-row");
    var chip = el("span", "gb-entity-chat-chip");
    var chipText = el("span", "gb-entity-chat-chip-text", "");
    var chipRemove = el("button", "gb-entity-chat-chip-remove", "\u00d7");
    chipRemove.type = "button";
    chipRemove.setAttribute("aria-label", t("entity-chat-remove-context", "Remove context"));
    chip.appendChild(chipText);
    chip.appendChild(chipRemove);
    chipRow.appendChild(chip);

    var suggestions = el("div", "gb-entity-chat-suggestions");
    var question = el("textarea", "gb-entity-chat-question");
    question.rows = 3;
    question.placeholder = t("entity-chat-question-placeholder", "Ask a question about the selected item…");
    question.setAttribute("aria-label", t("entity-chat-question-label", "Your question"));
    question.value = storageGet(draftKey);

    var preview = el("div", "gb-entity-chat-preview");
    preview.hidden = true;
    preview.setAttribute("role", "status");
    preview.setAttribute("aria-live", "polite");

    var note = el("p", "gb-entity-chat-note", t("entity-chat-note", "You review and send the message in Chat. Nothing is sent automatically."));

    var foot = el("div", "gb-entity-chat-foot");
    var cancel = el("button", "gb-entity-chat-secondary", t("action-cancel", "Cancel"));
    cancel.type = "button";
    var send = el("button", "gb-entity-chat-primary", t("entity-chat-send", "Open in Chat"));
    send.type = "button";

    foot.appendChild(cancel);
    foot.appendChild(send);
    panel.appendChild(head);
    panel.appendChild(chipRow);
    panel.appendChild(suggestions);
    panel.appendChild(question);
    panel.appendChild(preview);
    panel.appendChild(note);
    panel.appendChild(foot);

    root.appendChild(trigger);
    root.appendChild(panel);

    function setSuggestions(list) {
      suggestions.innerHTML = "";
      (list || []).forEach(function (item) {
        var button = el("button", "gb-entity-chat-suggestion", item.label || item.key || "");
        button.type = "button";
        button.setAttribute("data-suggestion", item.id || "");
        button.addEventListener("click", function () {
          if (typeof item.onSelect === "function") {
            item.onSelect(api);
            return;
          }
          question.value = item.question || item.label || "";
          storageSet(draftKey, question.value);
          question.focus();
        });
        suggestions.appendChild(button);
      });
      suggestions.hidden = !suggestions.children.length;
    }

    function renderContext() {
      var ctx = state.context;
      chipRow.hidden = !ctx;
      chipText.textContent = ctx ? (ctx.label || "") : "";
      chip.title = ctx && ctx.detail ? ctx.detail : "";
    }

    function showPreview(previewData) {
      state.preview = previewData || null;
      preview.innerHTML = "";
      preview.hidden = !previewData;
      if (!previewData) return;
      var text = el("p", "gb-entity-chat-preview-text", previewData.message || "");
      preview.appendChild(text);
      if (previewData.onApply) {
        var apply = el("button", "gb-entity-chat-primary", previewData.applyLabel || t("entity-chat-apply-preview", "Apply preview"));
        apply.type = "button";
        apply.addEventListener("click", function () {
          previewData.onApply();
          showPreview(null);
        });
        preview.appendChild(apply);
      }
      if (previewData.onDiscard) {
        var discard = el("button", "gb-entity-chat-secondary", t("entity-chat-discard-preview", "Discard"));
        discard.type = "button";
        discard.addEventListener("click", function () {
          previewData.onDiscard();
          showPreview(null);
        });
        preview.appendChild(discard);
      }
    }

    function resolveContext() {
      var ctx = typeof opts.getContext === "function" ? opts.getContext(api) : state.context;
      if (typeof opts.resolve === "function") {
        return Promise.resolve(opts.resolve(ctx, api)).then(function (next) {
          return next === undefined ? ctx : next;
        });
      }
      return Promise.resolve(ctx);
    }

    function openPanel() {
      state.open = true;
      panel.hidden = false;
      trigger.setAttribute("aria-expanded", "true");
      storageSet(openKey, "1");
      resolveContext().then(function (ctx) {
        state.context = ctx || null;
        renderContext();
        var missing = !state.context || state.context.unavailable;
        if (missing) {
          showPreview({ message: t("entity-chat-context-unavailable", "This selection is no longer available. Choose it again to ask about it.") });
        }
        question.disabled = missing;
        send.disabled = missing;
        question.focus();
      });
      if (opts.suggestions) setSuggestions(opts.suggestions);
    }

    function closePanel() {
      state.open = false;
      panel.hidden = true;
      trigger.setAttribute("aria-expanded", "false");
      storageSet(openKey, "0");
      showPreview(null);
      if (opts.onClose) opts.onClose(api);
    }

    var api = {
      open: openPanel,
      close: closePanel,
      setContext: function (ctx) {
        state.context = ctx || null;
        renderContext();
      },
      refresh: function () {
        if (!state.open) return;
        resolveContext().then(function (ctx) {
          state.context = ctx || null;
          renderContext();
        });
      },
      setSuggestions: setSuggestions,
      showPreview: showPreview,
      isOpen: function () { return state.open; },
      trigger: trigger,
      panel: panel
    };
    root.__gbEntityChat = api;

    trigger.addEventListener("click", function () {
      if (state.open) closePanel(); else openPanel();
    });
    close.addEventListener("click", closePanel);
    cancel.addEventListener("click", closePanel);
    chipRemove.addEventListener("click", function () {
      state.context = null;
      renderContext();
      if (opts.onContextRemoved) opts.onContextRemoved(api);
    });
    question.addEventListener("input", function () {
      storageSet(draftKey, question.value);
    });

    send.addEventListener("click", function () {
      var text = question.value.trim();
      if (!text) {
        question.focus();
        showPreview({ message: t("entity-chat-question-required", "Type a question before opening Chat.") });
        return;
      }
      sessionReady().then(function (authenticated) {
        if (!authenticated) {
          showPreview({ message: t("entity-chat-signin-required", "Sign in again to continue in Chat.") });
          return;
        }
        return resolveContext().then(function (ctx) {
          state.context = ctx || state.context;
          var message = buildMessage(text, state.context);
          var result = openChat(message);
          if (result === "unavailable") {
            showPreview({ message: t("entity-chat-chat-unavailable", "Chat is not available here. Your question was kept.") });
            return;
          }
          closePanel();
        });
      });
    });

    if (storageGet(openKey) === "1" && !opts.closedByDefault) openPanel();

    return api;
  }

  window.GBEntityChat = {
    mount: mount,
    openChat: openChat,
    buildMessage: buildMessage
  };
})();
