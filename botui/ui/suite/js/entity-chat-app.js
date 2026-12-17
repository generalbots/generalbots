"use strict";
/* App-side panel for the shared Chat handoff (#3491-#3495).
 *
 * The handoff itself always goes through window.GBEntityChat.handoff(): a
 * draft placed in the Chat composer, never sent. This adapter only builds the local
 * panel (removable chip + editable question), re-checks the reference and
 * passes a short context line - never ids, secrets, URLs or file bodies. */
(function (window, document) {
  if (!window || window.GBAppAssist) return;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    text = text == null ? "" : String(text);
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function node(tag, className, text) {
    var el = document.createElement(tag);
    if (className) el.className = className;
    if (text != null) el.textContent = text;
    return el;
  }

  function mount(root, options) {
    var opts = options || {};
    if (!root) return null;
    var contextLabel = String(opts.context || "");
    var attached = !!contextLabel && opts.optIn !== true;
    var draft = String(opts.question || t("entity-chat-question-placeholder", "Ask a question…"));
    var lastFocus = null;

    var panel = node("aside", "gb-assist-panel");
    panel.hidden = true;
    panel.setAttribute("role", "complementary");
    panel.setAttribute("aria-label", t("entity-chat-open", "Ask assistant"));

    var head = node("header", "gb-assist-head");
    head.appendChild(node("span", "gb-assist-title", t("entity-chat-open", "Ask assistant")));
    var closeBtn = node("button", "gb-assist-close", "\u00d7");
    closeBtn.type = "button";
    closeBtn.setAttribute("aria-label", t("action-close", "Close"));
    head.appendChild(closeBtn);
    panel.appendChild(head);

    var chip = node("div", "gb-assist-chip");
    chip.hidden = !attached || !contextLabel;
    var chipLabel = node("span", "gb-assist-chip-label", contextLabel);
    var chipRemove = node("button", "gb-assist-chip-remove", "\u00d7");
    chipRemove.type = "button";
    chipRemove.setAttribute("aria-label", t("entity-chat-remove-context", "Remove context"));
    chip.appendChild(chipLabel);
    chip.appendChild(chipRemove);
    panel.appendChild(chip);

    var optInBtn = node("button", "gb-assist-optin", opts.optInLabel || t("entity-chat-use-context", "Use this item as context"));
    optInBtn.type = "button";
    optInBtn.hidden = !opts.optIn || attached || !contextLabel;
    panel.appendChild(optInBtn);

    var label = node("label", "gb-assist-field");
    label.appendChild(node("span", "gb-assist-label", t("entity-chat-question-label", "Your question")));
    var input = node("textarea", "gb-assist-input");
    input.rows = 3;
    input.value = draft;
    input.setAttribute("placeholder", t("entity-chat-question-placeholder", "Ask a question…"));
    label.appendChild(input);
    panel.appendChild(label);

    var status = node("p", "gb-assist-status", t("entity-chat-note", "You review and send the message in Chat. Nothing is sent automatically."));
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    panel.appendChild(status);

    var actions = node("footer", "gb-assist-actions");
    var send = node("button", "gb-assist-open", t("entity-chat-send", "Open in Chat"));
    send.type = "button";
    actions.appendChild(send);
    panel.appendChild(actions);
    root.appendChild(panel);

    function sync() {
      chip.hidden = !attached || !contextLabel;
      chipLabel.textContent = contextLabel;
      optInBtn.hidden = !opts.optIn || attached || !contextLabel;
    }

    function open() {
      lastFocus = document.activeElement;
      if (typeof opts.onOpen === "function") opts.onOpen(api);
      panel.hidden = false;
      input.focus();
    }

    function close() {
      panel.hidden = true;
      if (lastFocus && typeof lastFocus.focus === "function") lastFocus.focus();
    }

    function setContext(nextLabel) {
      contextLabel = String(nextLabel || "");
      attached = !!contextLabel && opts.optIn !== true;
      draft = input.value || draft;
      sync();
    }

    closeBtn.addEventListener("click", close);
    chipRemove.addEventListener("click", function () {
      attached = false;
      sync();
      status.dataset.state = "";
      status.textContent = t("entity-chat-context-removed", "Context removed — this message will not reference the item.");
    });
    optInBtn.addEventListener("click", function () {
      attached = true;
      sync();
      status.dataset.state = "";
      status.textContent = t("entity-chat-context-added", "One item attached. Review it before opening Chat.");
    });
    input.addEventListener("input", function () { draft = input.value; });
    panel.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        event.stopPropagation();
        close();
      }
    });
    send.addEventListener("click", function () {
      var question = String(input.value || "").trim();
      if (!question) {
        status.dataset.state = "error";
        status.textContent = t("entity-chat-question-required", "Type a question before opening Chat.");
        input.focus();
        return;
      }
      if (opts.optIn && !attached) {
        status.dataset.state = "error";
        status.textContent = t("entity-chat-optin-required", "Choose the item first to attach it.");
        return;
      }
      send.disabled = true;
      status.dataset.state = "busy";
      status.textContent = t("entity-chat-checking", "Checking access…");
      var recheck = typeof opts.recheck === "function" ? opts.recheck() : Promise.resolve(true);
      Promise.resolve(recheck).then(function (allowed) {
        if (allowed === false) throw new Error(t("entity-chat-context-unavailable", "This selection is no longer available."));
        var context = attached ? contextLabel : "";
        var api = window.GBEntityChat;
        if (!api || typeof api.handoff !== "function") {
          throw new Error(t("entity-chat-chat-unavailable",
            "Chat is not available here. Your question was kept."));
        }
        var started = api.handoff(opts.appName || String(opts.app || "App"), context, question, {
          draftKey: opts.draftKey,
          draftStore: opts.draftStore,
          recheck: opts.recheck,
          onUnavailable: function () {
            status.dataset.state = "error";
            status.textContent = t("entity-chat-chat-unavailable",
              "Chat is not available here. Your question was kept.");
          }
        });
        if (!started || started.ok === false) {
          throw new Error((started && started.reason) ||
            t("entity-chat-chat-unavailable", "Chat is not available here. Your question was kept."));
        }
        status.dataset.state = "ok";
        status.textContent = t("entity-chat-no-auto-note", "For review only. Nothing was sent or executed.");
      }).catch(function (err) {
        status.dataset.state = "error";
        status.textContent = (err && err.message) || t("entity-chat-chat-unavailable", "Chat is not available here.");
      }).then(function () {
        send.disabled = false;
      });
    });

    var button = typeof opts.button === "string" ? document.querySelector(opts.button) : opts.button;
    function onButtonClick() { open(); }
    function onDocumentKeydown(event) {
      if (!event.altKey || String(event.key).toLowerCase() !== "c") return;
      if (!button || !button.isConnected) return;
      event.preventDefault();
      open();
    }
    if (button) {
      button.addEventListener("click", onButtonClick);
      button.setAttribute("aria-keyshortcuts", "Alt+C");
    }
    document.addEventListener("keydown", onDocumentKeydown);
    sync();
    return {
      open: open,
      close: close,
      setContext: setContext,
      setQuestion: function (text) {
        draft = String(text || "");
        input.value = draft;
      },
      isOpen: function () { return !panel.hidden; },
      dispose: function () {
        document.removeEventListener("keydown", onDocumentKeydown);
        if (button) {
          button.removeEventListener("click", onButtonClick);
          button.removeAttribute("aria-keyshortcuts");
        }
        if (panel.parentNode) panel.parentNode.removeChild(panel);
      }
    };
  }

  window.GBAppAssist = { mount: mount };
})(window, document);
