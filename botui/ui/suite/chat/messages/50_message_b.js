function addMessage(sender, content, msgId, reasoning, timestamp, meta) {
  var messages = ChatState.appendTarget || document.getElementById("messages");
  if (!messages) return;
  var liveMessages = document.getElementById("messages");
  if (sender === "bot") {
    var hasVisibleAnswer = (content && content.trim() !== "") ||
      (reasoning && reasoning.trim() !== "");
    if (hasVisibleAnswer && !ChatState.suppressPersist) {
      if (typeof window.clearChatPending === "function") window.clearChatPending();
      if (window.GBTurn) GBTurn.visible();
      else if (typeof hideThinkingIndicator === "function") hideThinkingIndicator();
    }
  }
  var wasNearBottom = liveMessages &&
    (liveMessages.scrollHeight - liveMessages.scrollTop - liveMessages.clientHeight) < 140;
  var isStreamingChunk = msgId && String(msgId).indexOf("streaming-") === 0;
  if (content && sender && !ChatState.suppressPersist && !isStreamingChunk) {
    persistLocalMessage(sender, content);
  }

  var div = document.createElement("div");
  div.className = "message " + sender;
  if (msgId) div.id = msgId;
  var addressableId = msgId ||
    ("msg-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 8));
  div.dataset.messageId = String(addressableId);
  div.dataset.role = sender;
  if (typeof content === "string") div.dataset.originalContent = content;
  var retryable = !!(meta && (
    meta.retryable || meta.error || meta.failed || meta.isError || meta.is_error ||
    meta.status === "error" || meta.status === "failed" ||
    meta.turn_status === "error" || meta.turn_status === "failed"
  ));
  if (!retryable && meta && typeof meta === "object" && meta.dataset && meta.dataset.gbRetryable === "1") retryable = true;
  if (retryable) div.dataset.gbRetryable = "1";
  hideChatEmptyState();
  var messageTs = null;
  if (typeof timestamp === "number") {
    messageTs = timestamp;
  } else if (timestamp) {
    var parsedTs = Date.parse(timestamp);
    if (!isNaN(parsedTs)) messageTs = parsedTs;
  }
  if (!messageTs && !ChatState.suppressPersist) messageTs = Date.now();
  function stampMessage() {
    if (messageTs && typeof attachMessageTimestamp === "function") {
      attachMessageTimestamp(div, messageTs);
    }
  }

  if (sender !== "user") setChatStatus("");
  var toolExecMeta = (sender === "bot" && meta && meta.toolExec) ? meta.toolExec : null;
  if (toolExecMeta) {
    div.dataset.gbToolExecHeader = renderToolExecHeader(toolExecMeta);
  }
  var userAttachmentName = null;
  if (sender === "user") {
    ChatState.lastCompletedTurn = null;
    if (ChatState && ChatState.lastUserTurnPayload) {
      div._gbRetryPayload = ChatState.lastUserTurnPayload;
    }
    var shownContent = content || "";
    var attachmentMatch = shownContent.match(/(?:^|\n)📎\s+([^\n]+)\s*$/);
    if (attachmentMatch) {
      userAttachmentName = attachmentMatch[1].trim();
      shownContent = shownContent.replace(attachmentMatch[0], "").trim();
    }
    var processedContent = renderMentionInMessage(escapeHtml(shownContent));
    div.innerHTML = '<div class="message-content user-message"><div class="gb-message-text">' +
      processedContent + "</div></div>";
    collapseUserMessageIfNeeded(div, shownContent);
    if (userAttachmentName) {
      var attachmentNames = userAttachmentName.split(/,\s+/).filter(Boolean);
      attachmentNames.forEach(function (singleName, index) {
        var restored = document.createElement("div");
        restored.className = "gb-attachment-restored";
        var restoredLabel = document.createElement("span");
        restoredLabel.textContent = "📎 " + singleName;
        restored.appendChild(restoredLabel);
        var order = document.createElement("span");
        order.className = "gb-attachment-order";
        order.textContent = String(index + 1);
        restored.appendChild(order);
        var badge = document.createElement("span");
        badge.className = "gb-content-type-badge gb-type-badge";
        badge.textContent = (typeof vmContentTypeBadge === "function")
          ? vmContentTypeBadge(singleName)
          : String(singleName).split(".").pop().toUpperCase();
        restored.appendChild(badge);
        var desc = document.createElement("span");
        desc.className = "gb-attachment-desc gb-attachment-minor";
        desc.textContent = (typeof vmAttachmentDescription === "function")
          ? vmAttachmentDescription(singleName)
          : "Uploaded file";
        restored.appendChild(desc);
        if (/(\.docx|\.xlsx|\.pptx|\.pdf|\.png|\.jpe?g|\.gif|\.webp|\.txt|\.md|\.csv|\.json|\.log)$/i.test(singleName)) {
          var previewLabel = (typeof gbT === "function") ? gbT("chat-preview", "Preview") : "Preview";
          var previewButton = document.createElement("button");
          previewButton.type = "button";
          previewButton.className = "gb-attachment-btn";
          previewButton.textContent = previewLabel;
          previewButton.addEventListener("click", function () {
            toggleUserAttachmentPreview(restored, singleName);
          });
          restored.appendChild(previewButton);
        }
        div.querySelector(".message-content").appendChild(restored);
      });
    }
    enrichMentionIds(div);
  } else {
    var thinkingHtml = renderThinkingSection(reasoning);
    var embeddedApp = extractEmbeddedApp(content);
    content = stripToolCallJson(stripClientPlan(content));
    var livePreview = (sender === "bot" && window.GBLiveArtifact)
      ? window.GBLiveArtifact.lastBlock(content)
      : null;
    var cleanContent = stripMarkdownBlocks(
      livePreview ? stripLiveArtifactBlock(content) : content
    );
    if (embeddedApp) {
      div.innerHTML = '<div class="message-content bot-message">' + thinkingHtml + renderToolExecHeader(toolExecMeta) + "</div>";
      div.querySelector(".message-content").appendChild(
        renderInlineArtifact(embeddedApp.html, embeddedApp.title)
      );
      messages.appendChild(div);
      stampMessage();
      if (ChatState.isUserAtBottom && !ChatState.suppressPersist) scrollToBottom(false);
      if (!ChatState.suppressPersist) stickToBottom(1400);
      return;
    }
    if (!livePreview && looksLikeHtmlDocument(content)) {
      div.innerHTML = '<div class="message-content bot-message">' + thinkingHtml + renderToolExecHeader(toolExecMeta) + "</div>";
      div.querySelector(".message-content").appendChild(renderInlineArtifact(content));
      messages.appendChild(div);
      stampMessage();
      if (ChatState.isUserAtBottom && !ChatState.suppressPersist) scrollToBottom(false);
      return;
    }
    var parsed;
    var mathSlots = null;
    if (typeof marked !== "undefined" && marked.parse) {
      var math = window.GBChatMath ? GBChatMath.extract(cleanContent) : null;
      mathSlots = math ? math.slots : null;
      parsed = marked.parse(math ? math.text : cleanContent);
    } else {
      var hasHtmlTags = /<\/?[a-zA-Z][^>]*>|<!--|-->/i.test(cleanContent);
      parsed = hasHtmlTags ? cleanContent : escapeHtml(cleanContent);
    }
    parsed = GBSanitize.html(parsed);
    parsed = convertNumberedLists(parsed);
    parsed = renderInlineMarkdown(parsed);
    parsed = typeof normalizeHardBreaks === "function" ? normalizeHardBreaks(parsed) : parsed;
    parsed = renderMentionInMessage(parsed);
    parsed = renderDeepLinks(parsed);
    if (typeof renderVmFileLinks === "function") parsed = renderVmFileLinks(parsed);
    if (mathSlots && mathSlots.length) parsed = GBChatMath.restore(parsed, mathSlots);
    div.innerHTML = '<div class="message-content bot-message">' + thinkingHtml + renderToolExecHeader(toolExecMeta) + parsed + "</div>";

  }

  messages.appendChild(div);
  if (window.GBChatVirtual && typeof window.GBChatVirtual.onAfterAppend === "function") {
    try { window.GBChatVirtual.onAfterAppend(div); } catch (e) {   }
  }
  if (sender === "bot" && window.GBLiveArtifact) {
    window.GBLiveArtifact.render(div, content);
  }
  var mergedOutput = typeof mergeWorkspaceOutput === "function" &&
    mergeWorkspaceOutput(div);
  if (!mergedOutput && sender !== "user") polishOutputBlocks(div);

  if (
    sender === "bot" &&
    div.isConnected &&
    !(msgId && String(msgId).indexOf("streaming-") === 0) &&
    typeof hydrateVmAttachments === "function"
  ) {
    hydrateVmAttachments(div);
  }
  if (sender === "bot" && typeof enforceNoVmFileLinks === "function") {
    enforceNoVmFileLinks(div);
  }
  if (sender === "bot" && window.ChatCodeUX) {
    ChatCodeUX.enhance(div);
    if (typeof ChatCodeUX.collapseLong === "function") ChatCodeUX.collapseLong(div);
    var toolCards = ChatCodeUX.extractToolCards(content);
    toolCards.forEach(function (tool) {
      if (tool.status) ChatCodeUX.appendCard(tool);
    });
  }
  if (sender === "bot") {
    setTimeout(function () {
      if (div.isConnected && typeof hydrateVmAttachments === "function") hydrateVmAttachments(div);
    }, 500);
  }
  if (sender === "bot") {
    var isRetryable = !!(div.dataset && div.dataset.gbRetryable === "1");
    if (isRetryable) {
      var retryBtn = document.createElement("button");
      retryBtn.type = "button";
      retryBtn.className = "gb-retry-btn";
      retryBtn.textContent = (typeof gbT === "function") ? gbT("chat-retry", "Retry") : "Retry";
      retryBtn.addEventListener("click", function () {
        var sourceUser = null;
        var prev = div.previousElementSibling;
        while (prev) {
          if (prev.classList && prev.classList.contains("message") && prev.classList.contains("user")) {
            sourceUser = prev;
            break;
          }
          prev = prev.previousElementSibling;
        }
        if (!sourceUser) {
          var users = messages.querySelectorAll(".message.user");
          sourceUser = users.length ? users[users.length - 1] : null;
        }
        var payload = sourceUser && sourceUser._gbRetryPayload ? sourceUser._gbRetryPayload : null;
        if (payload && typeof window.gbResendChatPayload === "function") {
          window.gbResendChatPayload(payload);
          return;
        }
        var text = "";
        if (sourceUser && sourceUser.dataset && typeof sourceUser.dataset.originalContent === "string") {
          text = sourceUser.dataset.originalContent.trim();
        } else if (sourceUser) {
          text = (sourceUser.querySelector(".gb-message-text") || sourceUser.querySelector(".message-content") || sourceUser).innerText.trim();
        }
        if (text) {
          text = text.replace(/(?:^|\n)📎\s+[^\n]+$/gm, "").trim();
        }
        if (text && typeof window.sendMessage === "function") {
          window.sendMessage(text);
        }
      });
      var retryTarget = div.querySelector(".message-content");
      if (retryTarget) retryTarget.appendChild(retryBtn);
    }
  }

  if (sender === "bot" && content) {
    var artifact = window.GBArtifacts && window.GBArtifacts.detect(content);
    if (artifact) {
      var artifactBtn = document.createElement("button");
      artifactBtn.className = "gb-artifact-btn";
      artifactBtn.textContent = (typeof gbT === "function") ? gbT("chat-open-as-document", "Open as document") : "Open as document";
      artifactBtn.addEventListener("click", function () {
        var msgContent = div.querySelector(".message-content");
        openArtifactPanel(content, msgContent);
      });
      var msgContent = div.querySelector(".message-content");
      if (msgContent) msgContent.appendChild(artifactBtn);
    }
  }

  attachMessageActions(div, sender, content);

  if (ChatState.isUserAtBottom !== false && !ChatState.suppressPersist) {
    scrollToBottom(false);
    stickToBottom(sender === "user" ? 300 : 1400);
  } else {
    updateScrollButton();
  }

  setupMentionClickHandlers(div);
  if (!ChatState.suppressPersist && typeof scheduleScrollbarMarkers === "function") scheduleScrollbarMarkers();
}

function isTagBalanced(html) {
  if (!html) return true;
  var lastChevronOpen = html.lastIndexOf('<');
  var lastChevronClose = html.lastIndexOf('>');
  if (lastChevronOpen > lastChevronClose) return false;
  return true;
}
