
function gbChatStatus(payload) {
  try {
    if (window.GBStatus && typeof window.GBStatus.set === "function") {
      window.GBStatus.set("chat", payload);
    }
  } catch (e) {   }
}
function gbChatStatusText(key, fallback) {
  return window.gbT ? window.gbT(key, fallback) : fallback;
}

function gbChatAnnounce(key, fallback) {
  try {
    var el = document.getElementById("gb-toast-live-polite");
    if (!el) return;
    var text = gbChatStatusText(key, fallback);
    el.textContent = "";
    setTimeout(function () {
      el.textContent = text;
      setTimeout(function () {
        if (el.textContent === text) el.textContent = "";
      }, 1500);
    }, 40);
  } catch (e) {   }
}
function gbWatchToolCards() {
  if (window.__gbToolCardAnnouncer || !window.ChatCodeUX ||
      typeof ChatCodeUX.appendCard !== "function") return;
  window.__gbToolCardAnnouncer = true;
  var append = ChatCodeUX.appendCard;
  ChatCodeUX.appendCard = function (tool) {
    var card = append.apply(this, arguments);
    if (!card) return card;
    var seen = ChatState._gbAnnouncedTools ||
      (ChatState._gbAnnouncedTools = Object.create(null));
    var id = String((tool && tool.id) || (tool && (tool.tool_name || tool.name)) || "tool");
    if (!seen[id]) {
      seen[id] = true;
      gbChatAnnounce("chat-tool-result-ready", "Tool result available");
    }
    return card;
  };
}
var streamRenderTimer = null;
var gbStreamPending = false;
/* #3849 — every raw delta reaches the accumulator before any visibility gate.
   A whitespace-only chunk (" ", "\n", "\n\n") is part of the answer, so the
   buffer keeps it and the next visible chunk grows the same text. Only the
   bubble/paint is gated by whether the accumulated text is visible yet. */
function gbStreamDelta(data, key) {
  return data && typeof data[key] === "string" ? data[key] : "";
}
function gbAccumulateStream(data) {
  var content = gbStreamDelta(data, "content");
  var reasoning = gbStreamDelta(data, "reasoning");
  if (!content && !reasoning) return false;
  if (!ChatState.isStreaming && !gbStreamPending) {
    gbStreamPending = true;
    ChatState.currentStreamingContent = "";
    ChatState.currentReasoning = "";
    ChatState.streamingBuffer = "";
  }
  ChatState.currentStreamingContent =
    (ChatState.currentStreamingContent || "") + content;
  ChatState.currentReasoning = (ChatState.currentReasoning || "") + reasoning;
  ChatState.streamingBuffer = ChatState.currentStreamingContent;
  return true;
}
function flushStreamingRender() {
  ChatState.lastRenderTime = Date.now();
  updateStreaming(ChatState.currentStreamingContent);
}
function clearStreamRenderTimer() {
  if (streamRenderTimer) {
    clearTimeout(streamRenderTimer);
    streamRenderTimer = null;
  }
}
function updateStreaming(content) {
  var el = document.getElementById(ChatState.streamingMessageId);
  if (!el && window.GBChatVirtual && typeof window.GBChatVirtual.ensureById === "function") {
    el = window.GBChatVirtual.ensureById(ChatState.streamingMessageId);
  }
  if (!el) return;
  var msgContent = el.querySelector(".message-content");
  var previewContent = (window.GBLiveArtifact &&
    window.GBLiveArtifact.lastBlock(content))
    ? stripLiveArtifactBlock(content)
    : content;
  if (typeof window.GBConsentStrip === "function") {
    previewContent = window.GBConsentStrip(previewContent);
  }
  var cleanContent = stripMarkdownBlocks(previewContent);
  var parsed;
  var mathSlots = null;
  if (typeof marked !== "undefined" && marked.parse) {
    var math = window.GBChatMath ? GBChatMath.extract(cleanContent) : null;
    mathSlots = math ? math.slots : null;
    parsed = marked.parse(math ? math.text : cleanContent);
  } else {
    var isHtml = /<\/?[a-zA-Z][^>]*>|<!--|-->/i.test(cleanContent);
    parsed = isHtml ? cleanContent : escapeHtml(cleanContent);
  }
  parsed = GBSanitize.html(parsed);
  parsed = convertNumberedLists(parsed);
  parsed = renderInlineMarkdown(parsed);
  parsed = typeof normalizeHardBreaks === "function" ? normalizeHardBreaks(parsed) : parsed;
  parsed = renderMentionInMessage(parsed);
  if (typeof renderDeepLinks === "function") parsed = renderDeepLinks(parsed);
  if (typeof renderVmFileLinks === "function") parsed = renderVmFileLinks(parsed);
  if (mathSlots && mathSlots.length && window.GBChatMath) {
    parsed = GBChatMath.restore(parsed, mathSlots);
  }
  if (el) {
    el.setAttribute("aria-hidden", "true");
    el.setAttribute("aria-busy", "true");
    if (el.dataset) el.dataset.originalContent = content;
  }
  var log = document.getElementById("messages");
  if (log) log.setAttribute("aria-busy", "true");
  var toolExecHeader = "";
  if (el && el.dataset && el.dataset.gbToolExecHeader) {
    toolExecHeader = el.dataset.gbToolExecHeader;
  } else if (msgContent) {
    var existingToolCard = msgContent.querySelector(".gb-tool-card[data-tool-kind='tool-exec']");
    if (existingToolCard) toolExecHeader = existingToolCard.outerHTML;
  }
  if (!msgContent) return;
  var thinkingHtml = renderThinkingSection(ChatState.currentReasoning);
  reconcileStreamingContent(msgContent, thinkingHtml + toolExecHeader, parsed);
  if (window.GBLiveArtifact) window.GBLiveArtifact.render(el, content);
  if (window.ChatCodeUX) {
    ChatCodeUX.enhance(msgContent);
    var toolCards = ChatCodeUX.extractToolCards(content);
    toolCards.forEach(function (tool) {
      if (tool.status) ChatCodeUX.appendCard(tool);
    });
  }
  if (ChatState.isUserAtBottom) scrollToBottom(false);
}
function finalizeStreaming() {
  var sid = ChatState.streamingMessageId;
  var el = sid ? document.getElementById(sid) : null;
  if (!el && sid && window.GBChatVirtual && typeof window.GBChatVirtual.ensureById === "function") {
    el = window.GBChatVirtual.ensureById(sid);
  }
  if (el) {
    if (window.GBChatVirtual && typeof window.GBChatVirtual.remove === "function") {
      try { window.GBChatVirtual.remove(el); } catch (e) { window.gbLogError ? gbLogError(e, "finalizeStreaming") : console.error("finalizeStreaming", e); }
    }
    el.remove();
  } else if (sid && window.GBChatVirtual && typeof window.GBChatVirtual.remove === "function") {
    try {
      var items = window.GBChatVirtual._items ? window.GBChatVirtual._items() : [];
      for (var i = 0; i < items.length; i++) {
        if (items[i] && items[i].el && items[i].el.id === sid) {
          window.GBChatVirtual.remove(items[i].el);
          break;
        }
      }
    } catch (e) { window.gbLogError ? gbLogError(e, "finalizeStreaming") : console.error("finalizeStreaming", e); }
  }
  var transcript = document.getElementById("messages");
  if (transcript) transcript.removeAttribute("aria-busy");
  ChatState.streamingMessageId = null;
  ChatState.currentStreamingContent = "";
  ChatState.currentReasoning = "";
  ChatState.streamingBuffer = "";
  gbStreamPending = false;
}
function gbFinishTurn(data, completed) {
  if (window.GBTurn) {
    GBTurn.complete(data, {
      content: completed ? completed.content : "",
      reasoning: completed ? completed.reasoning : "",
    });
  } else if (typeof hideThinkingIndicator === "function") {
    hideThinkingIndicator();
  }
  if (typeof window.clearChatPending === "function") window.clearChatPending();
}
function gbApplySuggestionFrame(data, allowEmptyState) {
  if (!data) return;
  if (data.suggestions && Array.isArray(data.suggestions) && data.suggestions.length > 0) {
    renderSuggestions(data.suggestions);
  } else if (allowEmptyState && Array.isArray(data.suggestions) &&
      typeof renderNoSuggestions === "function") {
    renderNoSuggestions();
  }
  if (data.switchers && Array.isArray(data.switchers) && data.switchers.length > 0) {
    renderBotSwitchers(data.switchers, "tab-default");
  }
}
var GB_CHAT_ERROR_KEYS = {
  model_unreachable: "error-model-unreachable",
  model_auth: "error-model-auth",
  model_rate_limited: "error-model-rate-limited",
  model_error: "error-model-error",
  timeout: "error-model-timeout",
  context_exceeded: "error-model-context",
  local_busy: "error-model-busy",
  local_not_ready: "error-model-not-ready"
};
/* #4734 — the server may localize a classified error for the account locale,
   which can differ from the UI locale (for example a zh-CN default while the
   person reads pt-BR). Prefer the localized catalogue text for stable codes. */
function gbLocalizeChatError(data) {
  if (!data || typeof data !== "object" || !data.error_code) return data;
  var key = GB_CHAT_ERROR_KEYS[String(data.error_code)];
  if (!key) return data;
  var fallback = typeof data.content === "string" && data.content.trim() ? data.content : "";
  var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  if (!text || text === key || text === data.content) return data;
  var copy = {};
  Object.keys(data).forEach(function (name) { copy[name] = data[name]; });
  copy.content = text;
  return copy;
}
window.gbLocalizeChatError = gbLocalizeChatError;
function processMessage(data) {
  data = gbLocalizeChatError(data);
  if (data.thinking) {
    if (window.GBTurn) GBTurn.thinking();
    else if (!ChatState.isStreaming) showThinkingIndicator();
    gbChatStatus({ state: "running", text: gbChatStatusText("status-thinking", "Thinking…") });
    return;
  }
  if (data.is_complete) {
    if (window.GBTurn && GBTurn.stale(data)) return;
    var actionFocus = typeof gbChatFocusedAction === "function" ? gbChatFocusedAction() : null;
    var accumulated =
      (ChatState.isStreaming || gbStreamPending)
        ? (ChatState.currentStreamingContent || "")
        : "";
    var finalContent =
      accumulated.trim() !== ""
        ? accumulated
        : (data.content || "");
    var finalReasoning = data.reasoning || ChatState.currentReasoning || "";
    var hasAnswer = (finalContent && finalContent.trim() !== "") ||
      (finalReasoning && finalReasoning.trim() !== "");
    if (!hasAnswer && !ChatState.isStreaming) {
      gbStreamPending = false;
      ChatState.currentStreamingContent = "";
      ChatState.currentReasoning = "";
      ChatState.streamingBuffer = "";
      if (window.GBTurn) GBTurn.touch();
      gbApplySuggestionFrame(data, true);
      return;
    }
    if (ChatState.isStreaming) {
      clearStreamRenderTimer();
      finalizeStreaming();
    }
    var completed = finalContent && finalContent.trim() !== ""
      ? { content: finalContent, reasoning: "" }
      : { content: "", reasoning: finalReasoning };
    var previous = ChatState.lastCompletedTurn;
    var duplicateCompletion = previous &&
      previous.content === completed.content &&
      previous.reasoning === completed.reasoning &&
      Date.now() - previous.at < 60000;
    if (duplicateCompletion) {
      gbFinishTurn(data, completed);
      if (actionFocus && typeof gbChatRestoreActionFocus === "function") {
        gbChatRestoreActionFocus(actionFocus);
      }
      gbApplySuggestionFrame(data, false);
      return;
    }
    var retryable = !!(data.error || data.is_error || data.failed || data.retryable ||
      data.status === "error" || data.turn_status === "error" || data.turn_status === "failed");
    var messageMeta = {};
    if (retryable) messageMeta.retryable = true;
    if (ChatState.pendingToolExec) {
      messageMeta.toolExec = ChatState.pendingToolExec;
      ChatState.pendingToolExec = null;
    }
    if (!retryable && !messageMeta.toolExec) messageMeta = null;
    if (completed.content) {
      addMessage("bot", completed.content, null, finalReasoning, null, messageMeta);
      if (TTSState.autoSpeak) speakText(completed.content);
    } else if (completed.reasoning && completed.reasoning.trim() !== "") {
      addMessage("bot", "", null, completed.reasoning, null, messageMeta);
      if (TTSState.autoSpeak) speakText(completed.reasoning);
    }
    if (actionFocus && typeof gbChatRestoreActionFocus === "function") {
      gbChatRestoreActionFocus(actionFocus);
    }
    ChatState.lastCompletedTurn = {
      content: completed.content,
      reasoning: completed.reasoning,
      at: Date.now(),
    };
    try {
      var bots = document.querySelectorAll("#messages .message.bot");
      var lastBot = bots.length ? bots[bots.length - 1] : null;
      if (lastBot && typeof hydrateVmAttachments === "function") {
        hydrateVmAttachments(lastBot);
      }
      if (lastBot && typeof enforceNoVmFileLinks === "function") {
        enforceNoVmFileLinks(lastBot);
      }
      if (lastBot && window.ChatCodeUX && typeof ChatCodeUX.collapseLong === "function") {
        ChatCodeUX.collapseLong(lastBot);
      }
    } catch (e) {   }
    ChatState.isStreaming = false;
    ChatState.currentStreamingContent = "";
    ChatState.currentReasoning = "";
    ChatState.streamingBuffer = "";
    gbStreamPending = false;
    ChatState._gbStreamStartAnnounced = false;
    ChatState._gbAnnouncedTools = null;
    gbChatStatus({ state: "ready" });
    gbFinishTurn(data, completed);
    gbChatAnnounce("chat-response-ready", "Response ready");
    try {
      window.dispatchEvent(new CustomEvent("gb-chat-bot-complete", {
        detail: { content: finalContent || finalReasoning || "" },
      }));
    } catch (e) {   }
    gbApplySuggestionFrame(data, false);
  } else if (gbAccumulateStream(data)) {
    var visibleContent = (ChatState.currentStreamingContent || "").trim() !== "";
    var visibleReasoning = (ChatState.currentReasoning || "").trim() !== "";
    if (!visibleContent && !visibleReasoning) return;
    if (window.GBTurn) GBTurn.visible();
    if (!ChatState.isStreaming) {
      gbStreamPending = false;
      ChatState.isStreaming = true;
      ChatState.streamingMessageId = "streaming-" + Date.now();
      var streamMeta = null;
      if (ChatState.pendingToolExec) {
        streamMeta = { toolExec: ChatState.pendingToolExec };
        ChatState.pendingToolExec = null;
      }
      addMessage("bot", ChatState.currentStreamingContent, ChatState.streamingMessageId, ChatState.currentReasoning, null, streamMeta);
      ChatState._gbAnnouncedTools = null;
      if (!ChatState._gbStreamStartAnnounced) {
        ChatState._gbStreamStartAnnounced = true;
        gbChatAnnounce("chat-response-started", "Assistant is responding");
      }
      ChatState.lastRenderTime = Date.now();
      gbChatStatus({ state: "running", text: gbChatStatusText("status-generating", "Generating…") });
    } else {
      var now = Date.now();
      var wait = ChatState.renderInterval - (now - ChatState.lastRenderTime);
      if (wait <= 0) {
        clearStreamRenderTimer();
        flushStreamingRender();
      } else if (!streamRenderTimer) {
        streamRenderTimer = setTimeout(function () {
          streamRenderTimer = null;
          if (ChatState.isStreaming) flushStreamingRender();
        }, wait);
      }
    }
  }
}
gbWatchToolCards();
