function chatNotice(message, type) {
  if (typeof window.showToast === "function") {
    window.showToast(message, type);
    return;
  }
  if (window.GBToasts && typeof window.GBToasts.show === "function") {
    window.GBToasts.show("Chat", message, type || "info");
    return;
  }
  if (window.gbLog && typeof window.gbLog.info === "function") {
    window.gbLog.info(message);
    return;
  }
}

function gbChatText(key, fallback) {
  return typeof gbT === "function" ? gbT(key, fallback) : fallback;
}

function getChatMessageText(div) {
  if (!div) return "";
  if (div.dataset && typeof div.dataset.originalContent === "string" && div.dataset.originalContent) {
    return div.dataset.originalContent;
  }
  var textEl = div.querySelector(".gb-message-text");
  if (textEl) return (textEl.innerText || textEl.textContent || "").trim();
  var content = div.querySelector(".message-content");
  return (content ? (content.innerText || content.textContent || "") : (div.innerText || div.textContent || "")).trim();
}

function getPreviousUserMessage(div) {
  if (!div) return null;
  var prev = div.previousElementSibling;
  while (prev) {
    if (prev.classList && prev.classList.contains("message") && prev.classList.contains("user")) return prev;
    prev = prev.previousElementSibling;
  }
  var msgs = document.querySelectorAll("#messages .message.user");
  return msgs.length ? msgs[msgs.length - 1] : null;
}

function gbChatConfirm(message, title, onConfirm) {
  if (window.GBModal && typeof window.GBModal.confirm === "function") {
    try {
      window.GBModal.confirm(message, title || gbChatText("chat-confirm-title", "Confirm"), function () { onConfirm && onConfirm(); });
      return;
    } catch (e) { window.gbLogError ? gbLogError(e, "gbChatConfirm") : console.error("gbChatConfirm", e); }
  }
  chatNotice(gbChatText("chat-confirm-unavailable", "Confirmation unavailable"), "warning");
}

function attachMessageActions(div, sender, content) {
  if (!div || !div.classList || !div.classList.contains("message")) return;
  if (div.querySelector(".message-actions")) return;
  if (!div.hasAttribute("tabindex")) div.tabIndex = 0;
  var text = (typeof content === "string" && content.trim()) ? content : getChatMessageText(div);
  var bar = document.createElement("div");
  bar.className = "message-actions";
  bar.setAttribute("role", "toolbar");
  bar.setAttribute("aria-label", gbChatText("chat-message-actions", "Message actions"));

  function makeBtn(action, label, handler, icon) {
    var b = document.createElement("button");
    b.type = "button";
    b.className = "message-action-btn message-action-" + action;
    if (icon && window.GBIcons && typeof window.GBIcons.html === "function") {
      b.innerHTML = window.GBIcons.html(icon, 12) + " " +
        '<span class="message-action-label"></span>';
      b.querySelector(".message-action-label").textContent = label;
    } else {
      b.textContent = label;
    }
    b.title = label;
    b.setAttribute("aria-label", label);
    b.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      handler(b);
    });
    bar.appendChild(b);
    return b;
  }

  makeBtn("reply", gbChatText("chat-reply", "Reply"), function () {
    if (window.GBChatAskAbout && typeof window.GBChatAskAbout.replyTo === "function") {
      window.GBChatAskAbout.replyTo(div, sender);
    } else {
      chatNotice(gbChatText("chat-ask-about-unavailable", "Reply is unavailable here"), "warning");
    }
  }, "chat");

  makeBtn("ask", gbChatText("chat-ask-about", "Ask about this"), function () {
    if (window.GBChatAskAbout && typeof window.GBChatAskAbout.askAbout === "function") {
      window.GBChatAskAbout.askAbout(div, sender);
    } else {
      chatNotice(gbChatText("chat-ask-about-unavailable", "Quote is unavailable here"), "warning");
    }
  }, "message");

  makeBtn("copy", gbChatText("chat-copy", "Copy"), function (btn) {
    var t = getChatMessageText(div) || text || "";
    var idleLabel = btn.getAttribute("aria-label") || gbChatText("chat-copy", "Copy");
    var idleTitle = btn.title || idleLabel;
    gbCopyText(t).then(function (ok) {
      if (ok) {
        // #3859 — announce the copied state on the same button (no node
        // replacement) so focus and the control's identity survive.
        btn.setAttribute("data-copied", "1");
        btn.setAttribute("aria-label", gbChatText("chat-copied", "Copied"));
        btn.title = gbChatText("chat-copied", "Copied");
        chatNotice(gbChatText("chat-message-copied", "Message copied"), "success");
        setTimeout(function () {
          try {
            btn.removeAttribute("data-copied");
            btn.setAttribute("aria-label", idleLabel);
            btn.title = idleTitle;
          } catch (e) { window.gbLogError ? gbLogError(e, "setTimeout") : console.error("setTimeout", e); }
        }, 1200);
      } else {
        chatNotice(gbChatText("chat-copy-failed", "Copy failed"), "warning");
      }
    });
  });

  makeBtn("edit", gbChatText("chat-edit", "Edit"), function (btn) {
    // #3857 — edit the message itself; never move its text into the composer
    // or dispatch an input event that could overwrite the saved draft.
    if (window.GBChatMessageEdit && typeof window.GBChatMessageEdit.open === "function") {
      window.GBChatMessageEdit.open(div, sender, btn);
    } else {
      chatNotice(gbChatText("chat-edit-unavailable", "Editing is unavailable here"), "warning");
    }
  });

  makeBtn("regenerate", gbChatText("chat-regenerate", "Regenerate"), function () {
    var sourceUser = sender === "user" ? div : getPreviousUserMessage(div);
    if (!sourceUser) {
      chatNotice(gbChatText("chat-regenerate-no-source", "No previous user message to regenerate"), "warning");
      return;
    }
    var payload = sourceUser._gbRetryPayload || null;
    if (payload && typeof window.gbResendChatPayload === "function") {
      window.gbResendChatPayload(payload);
      return;
    }
    var t = getChatMessageText(sourceUser).replace(/(?:^|\n)📎\s+[^\n]+$/gm, "").trim();
    if (t && typeof window.sendMessage === "function") {
      window.sendMessage(t);
    } else {
      chatNotice(gbChatText("chat-regenerate-unavailable", "Cannot regenerate this turn"), "warning");
    }
  });

  makeBtn("delete", gbChatText("chat-delete", "Delete"), function () {
    gbChatConfirm(
      gbChatText("chat-delete-message-confirm", "Delete this message from the conversation?"),
      gbChatText("chat-delete-title", "Delete message"),
      function () {
        if (div && div.parentNode) div.parentNode.removeChild(div);
        if (window.ChatState && div.dataset && div.dataset.messageId) {
          try {
            if (Array.isArray(ChatState.localMessages)) {
              ChatState.localMessages = ChatState.localMessages.filter(function (m) { return m && m.id !== div.dataset.messageId; });
            }
          } catch (e) { window.gbLogError ? gbLogError(e, "makeBtn") : console.error("makeBtn", e); }
        }
        if (typeof updateScrollButton === "function") try { updateScrollButton(); } catch (e) { window.gbLogError ? gbLogError(e, "makeBtn") : console.error("makeBtn", e); }
      }
    );
  });

  var host = div.querySelector(".message-content") || div;
  host.appendChild(bar);
}

/* #3859 — finalizing a streamed turn replaces the streaming bubble with the
   settled message. The action bar itself must keep focus, so remember which
   action the keyboard user had focused and focus the same action on the
   settled message once it is mounted. */
function gbChatActionName(button) {
  if (!button || !button.classList || !button.classList.contains("message-action-btn")) return "";
  var names = String(button.className || "").split(/\s+/);
  for (var i = 0; i < names.length; i++) {
    var match = /^message-action-(.+)$/.exec(names[i]);
    if (match && match[1] && match[1] !== "btn") return match[1];
  }
  return "";
}

function gbChatFocusedAction() {
  var active = document.activeElement;
  var action = gbChatActionName(active);
  if (!action) return null;
  var host = active.parentNode;
  while (host && !(host.classList && host.classList.contains("message"))) host = host.parentNode;
  if (!host) return null;
  if (String(host.id || "").indexOf("streaming-") !== 0) return null;
  return { action: action };
}

function gbChatActionOwner(button) {
  var host = button && button.parentNode;
  while (host && !(host.classList && host.classList.contains("message"))) host = host.parentNode;
  return host || null;
}

/* The action bar is hidden by default (`visibility: hidden`) until the message
   is hovered or focus-within. A hidden button cannot take focus, so reveal the
   bar for the duration of the focus move and let `:focus-within` keep it
   visible afterwards. Returns true only when focus really landed on the
   button — never assume `focus()` worked. */
function gbChatFocusAction(button) {
  var host = gbChatActionOwner(button);
  if (!host) return false;
  if (host.classList) host.classList.add("gb-actions-open");
  try {
    button.focus({ preventScroll: true });
  } catch (e) {
    try { button.focus(); } catch (inner) { /* focus is best effort */ }
  }
  if (document.activeElement !== button && typeof host.focus === "function") {
    try { host.focus({ preventScroll: true }); } catch (e) { /* focus is best effort */ }
    // Focusing the bubble makes it :focus-within, which also reveals the bar.
    try { button.focus({ preventScroll: true }); } catch (e) { /* focus is best effort */ }
  }
  if (document.activeElement !== button) {
    if (host.classList) host.classList.remove("gb-actions-open");
    return false;
  }
  if (host.classList && typeof button.addEventListener === "function") {
    var clearReveal = function () {
      if (typeof button.removeEventListener === "function") {
        button.removeEventListener("blur", clearReveal);
      }
      host.classList.remove("gb-actions-open");
    };
    button.addEventListener("blur", clearReveal);
  }
  return true;
}

function gbChatRestoreActionFocus(token) {
  if (!token || !token.action) return false;
  var buttons = document.querySelectorAll(".message-action-" + token.action);
  for (var i = buttons.length - 1; i >= 0; i--) {
    var button = buttons[i];
    if (!button || button.disabled || typeof button.focus !== "function") continue;
    if (gbChatFocusAction(button)) return true;
  }
  return false;
}

var GB_USER_COLLAPSE_CHARS = 600;
var GB_USER_COLLAPSE_LINES = 8;

function shouldCollapseUserMessage(text) {
  if (!text) return false;
  return text.length > GB_USER_COLLAPSE_CHARS ||
    text.split("\n").length > GB_USER_COLLAPSE_LINES;
}

function collapseUserMessageIfNeeded(div, text) {
  var textBox = div && div.querySelector(".gb-message-text");
  if (!textBox || !shouldCollapseUserMessage(text)) return;
  var showMoreLabel = (typeof gbT === "function") ? gbT("chat-show-more", "Show more") : "Show more";
  var showLessLabel = (typeof gbT === "function") ? gbT("chat-show-less", "Show less") : "Show less";
  var toggle = document.createElement("button");
  toggle.type = "button";
  toggle.className = "gb-message-toggle";
  toggle.textContent = showMoreLabel;
  toggle.setAttribute("aria-expanded", "false");
  textBox.classList.add("gb-message-collapsed");
  toggle.addEventListener("click", function () {
    var collapsed = textBox.classList.toggle("gb-message-collapsed");
    toggle.textContent = collapsed ? showMoreLabel : showLessLabel;
    toggle.setAttribute("aria-expanded", collapsed ? "false" : "true");
  });
  textBox.parentNode.insertBefore(toggle, textBox.nextSibling);
}

function renderToolExecHeader(toolExec) {
  if (!toolExec) return "";
  var toolLabel = (typeof gbT === "function") ? gbT("chat-tool", "tool") : "tool";
  var toolResultLabel = (typeof gbT === "function") ? gbT("chat-tool-result", "Tool result") : "Tool result";
  var paramLabel = (typeof gbT === "function") ? gbT("chat-param", "param") : "param";
  var paramsLabel = (typeof gbT === "function") ? gbT("chat-params", "params") : "params";
  var name = String(toolExec.tool_name || toolExec.name || toolExec.label || toolLabel);
  var desc = String(toolExec.tool_description || toolExec.description || "");
  var icon = String(toolExec.tool_icon || "").trim();
  var params = toolExec.tool_params || toolExec.params;
  var metaParts = [];
  if (icon) metaParts.push(icon);
  if (Array.isArray(params) && params.length) {
    metaParts.push(params.length + " " + (params.length === 1 ? paramLabel : paramsLabel));
  }
  var detail = desc || metaParts.join(" · ");
  if (window.ChatCodeUX && typeof window.ChatCodeUX.toolCardHtml === "function") {
    return window.ChatCodeUX.toolCardHtml({
      id: toolExec.id || ("tool-exec-" + Date.now()),
      tool_name: name,
      status: "done",
      argsDetail: detail,
      summary: toolResultLabel,
    });
  }
  function esc(v) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(v);
    return String(v == null ? "" : v)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }
  return '<div class="gb-tool-card gb-tool-done" data-tool-kind="tool-exec">' +
    '<span class="gb-tool-icon gb-tool-done" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("check", 14) : "") + '</span>' +
    '<div class="gb-tool-info">' +
    '<div class="gb-tool-name">' + esc(name) + '</div>' +
    (detail ? '<div class="gb-tool-args">' + esc(detail) + '</div>' : '') +
    '<div class="gb-tool-summary">' + esc(toolResultLabel) + '</div>' +
    '</div></div>';
}

function renderChatEmptyState() {
  var messages = document.getElementById("messages");
  if (!messages) return;
  if (messages.querySelector(".message")) return;
  var existing = document.getElementById("gb-chat-empty");
  if (existing) return;
  var botName = (ChatState.currentBotId || "your assistant");
  var card = document.createElement("div");
  card.id = "gb-chat-empty";
  card.className = "gb-chat-empty";
  card.setAttribute("role", "status");
  var title = document.createElement("p");
  title.className = "gb-chat-empty-title";
  title.textContent = tr(
    "chat-empty-title",
    "Start a conversation with " + botName
  );
  var hint = document.createElement("p");
  hint.className = "gb-chat-empty-hint";
  hint.textContent = tr(
    "chat-empty-desc",
    "Type a message below, or pick a suggestion when your bot offers one."
  );
  card.appendChild(title);
  card.appendChild(hint);
  var actions = document.createElement("div");
  actions.className = "gb-chat-empty-actions";
  var action = document.createElement("button");
  action.type = "button";
  action.className = "gb-chat-empty-action";
  action.textContent = tr("chat-empty-action", "Write the first message");
  action.addEventListener("click", function () {
    var input = document.getElementById("messageInput");
    if (input && typeof input.focus === "function") input.focus();
  });
  actions.appendChild(action);
  // #3542 — goal planning is discoverable even though its launcher is gone.
  var plan = document.createElement("button");
  plan.type = "button";
  plan.id = "gb-chat-empty-plan";
  plan.className = "gb-chat-empty-action gb-chat-empty-plan";
  plan.textContent = tr("chat-empty-plan", "Plan a goal");
  plan.setAttribute("aria-expanded", "false");
  plan.setAttribute("aria-controls", "gb-chat-empty-goal");
  var goalPanel = document.createElement("div");
  goalPanel.id = "gb-chat-empty-goal";
  goalPanel.className = "gb-chat-empty-goal";
  goalPanel.hidden = true;
  plan.addEventListener("click", function () {
    var open = goalPanel.hidden;
    goalPanel.hidden = !open;
    plan.setAttribute("aria-expanded", open ? "true" : "false");
    if (!open) {
      goalPanel.innerHTML = "";
      delete goalPanel.dataset.gbPlanReady;
      goalPanel.hidden = true;
      return;
    }
    if (!goalPanel.dataset.gbPlanReady) {
      goalPanel.dataset.gbPlanReady = "1";
      var handle = window.GBEntityChat &&
        typeof window.GBEntityChat.attachGoal === "function"
        ? window.GBEntityChat.attachGoal(goalPanel, {
          title: tr("chat-plan-goal-title", "Plan a goal")
        })
        : null;
      if (!handle) {
        goalPanel.textContent = tr("chat-plan-goal-unavailable",
          "Goal planning is unavailable in Chat right now. Your draft was kept.");
      }
    }
    var question = goalPanel.querySelector(".gb-entity-question");
    if (question && typeof question.focus === "function") question.focus();
  });
  actions.appendChild(plan);
  card.appendChild(actions);
  card.appendChild(goalPanel);
  messages.appendChild(card);
}

function hideChatEmptyState() {
  var card = document.getElementById("gb-chat-empty");
  if (card && card.parentNode) card.parentNode.removeChild(card);
}

