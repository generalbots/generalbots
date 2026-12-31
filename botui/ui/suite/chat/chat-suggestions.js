function renderSuggestions(suggestions, targetEl) {
  var suggestionsEl = targetEl || document.getElementById("suggestions");
  if (!suggestionsEl) return;

  suggestionsEl.innerHTML = "";
  var usable = Array.isArray(suggestions) ? suggestions.filter(function (suggestion) {
    if (typeof suggestion === "string") return suggestion.trim().length > 0;
    return !!(suggestion && typeof suggestion === "object" &&
      typeof suggestion.text === "string" && suggestion.text.trim().length > 0);
  }) : [];
  if (!usable.length) {
    suggestionsEl.classList.remove("has-bot-suggestions");
    return;
  }
  suggestionsEl.classList.add("has-bot-suggestions");
  if (typeof hideChatEmptyState === "function") hideChatEmptyState();

  usable.forEach(function (suggestion) {
    var chip = document.createElement("button");
    chip.type = "button";
    chip.className = "suggestion-chip";
    chip.textContent = typeof suggestion === "string" ? suggestion.trim() : suggestion.text.trim();

    chip.onclick = (function (sugg) {
      return function () {
        if (window.__GB_DEBUG_SUGGESTIONS__) {
          console.debug("[SUGGESTION] Clicked:", sugg.text);
          if (sugg.action) console.debug("[SUGGESTION] Action:", sugg.action);
        }
if (sugg.action) {
try {
var actionData = typeof sugg.action === "string"
? JSON.parse(sugg.action)
: sugg.action;

if (actionData.type === "invoke_tool") {
if (actionData.prompt_for_params ||
    (Array.isArray(actionData.params) && actionData.params.length)) {
  window.sendMessage(sugg.text);
  return;
}
if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
var toolExecContext = {
  tool_name: actionData.tool,
  tool_description: actionData.description || sugg.description || "",
  tool_icon: actionData.icon || "",
  tool_params: actionData.params,
  label: sugg.text || actionData.tool,
  requestedAt: Date.now(),
};
ChatState.pendingToolExec = toolExecContext;
var msg = {
bot_id: ChatState.currentBotId,
user_id: ChatState.currentUserId,
session_id: ChatState.currentSessionId,
channel: "web",
content: actionData.tool,
        _toolContext: toolExecContext,
        _toolFlags: { tool_type: 6, from_tool: true },
message_type: 6,
active_switchers: typeof activeSwitcherIds === "function"
  ? activeSwitcherIds()
  : Array.from(ChatState.activeSwitchers || []),
timestamp: new Date().toISOString(),
};
ChatState.ws.send(JSON.stringify(msg));
} else {
window.sendMessage(sugg.text);
}
return;
} else if (actionData.type === "switch_context" && actionData.switcher) {
var switcherSet = typeof activeSwitcherSet === "function"
  ? activeSwitcherSet()
  : ChatState.activeSwitchers;
if (!switcherSet.has(actionData.switcher)) {
switcherSet.add(actionData.switcher);
if (typeof renderSwitcherChips === "function") renderSwitcherChips();
}
window.sendMessage(sugg.text);
} else if (actionData.type === "send_message") {
window.sendMessage(actionData.message || sugg.text);
} else if (actionData.type === "select_context") {
window.sendMessage(actionData.context);
            } else {
              window.sendMessage(sugg.text);
            }
          } catch (e) {
            window.sendMessage(sugg.text);
          }
        } else {
          window.sendMessage(sugg.text);
        }
      };
    })(suggestion);

    suggestionsEl.appendChild(chip);
  });
}

function renderNoSuggestions(targetEl) {
  var suggestionsEl = targetEl || document.getElementById("suggestions");
  if (!suggestionsEl) return;
  suggestionsEl.innerHTML = "";
  suggestionsEl.classList.remove("has-bot-suggestions");
  var empty = document.createElement("span");
  empty.className = "suggestions-empty-state";
  empty.setAttribute("role", "status");
  empty.setAttribute("aria-live", "polite");
  var label = "No suggestions available";
  if (typeof window !== "undefined" && typeof window.gbT === "function") {
    label = window.gbT("chat-no-suggestions-available", label);
  }
  empty.textContent = label;
  suggestionsEl.appendChild(empty);
}
