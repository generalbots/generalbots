"use strict";

function clearChatPending(tabId) {
  if (tabId && ChatState.pendingTabId && tabId !== ChatState.pendingTabId) return;
  ChatState.pendingResponseAt = null;
  ChatState.pendingTabId = null;
  if (ChatState.responseWatchdog) { clearTimeout(ChatState.responseWatchdog); ChatState.responseWatchdog = null; }
  if (ChatState.pendingHardTimeout) { clearTimeout(ChatState.pendingHardTimeout); ChatState.pendingHardTimeout = null; }
  if (typeof setChatStatus === "function") setChatStatus("");
}
window.clearChatPending = clearChatPending;
function clearBlockedChatTurn() { if (window.GBTurn && GBTurn.forceHide) GBTurn.forceHide(); if (typeof clearChatPending === "function") clearChatPending(); }
window.clearBlockedChatTurn = clearBlockedChatTurn;
(function () {
  function clearStale() {
    if (ChatState && ChatState.pendingResponseAt) return;
    if (typeof setChatStatus === "function") setChatStatus("");
  }
  if (typeof document !== "undefined" && document.addEventListener) {
    document.addEventListener("visibilitychange", function () { if (document.visibilityState === "visible") clearStale(); });
  }
  if (typeof window !== "undefined" && window.addEventListener) window.addEventListener("focus", clearStale);
})();

function gbRestoreBlockedComposer() { var i = document.getElementById("messageInput"), p = ChatState.lastUserTurnPayload; if (!i || !p || !p.content || i.value) return false; i.value = p.content; if (Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = ChatState.offlineQueue.filter(function (q) { return q !== p; }); ChatState.lastUserTurnPayload = null; return true; }
window.gbRestoreBlockedComposer = gbRestoreBlockedComposer;

function armChatPending(text) {
  var tabId = arguments.length > 1 ? arguments[1] : null;
  clearChatPending();
  ChatState.pendingResponseAt = Date.now();
  ChatState.pendingText = text || "";
  ChatState.pendingTabId = tabId ||
    (window.GBTabs && GBTabs.state && GBTabs.state.activeTabId) || "tab-default";
  var pendingTab = ChatState.pendingTabId;
  var slowAfter = (window.GBTurn && GBTurn.SLOW_AFTER_MS) || 12000;
  ChatState.responseWatchdog = setTimeout(function () {
    if (!ChatState.pendingResponseAt || ChatState.pendingTabId !== pendingTab) return;
    if (window.GBTurn && GBTurn.slow({ tabId: pendingTab })) return;
    var activeTab = (window.GBTabs && GBTabs.state && GBTabs.state.activeTabId) || "tab-default";
    if (pendingTab !== activeTab) return;
    if (ChatState.isStreaming && pendingTab === "tab-default") return;
    if (typeof setChatStatus === "function") setChatStatus("Waiting for the model… the provider may be busy.");
  }, slowAfter);
  if (ChatState.pendingHardTimeout) clearTimeout(ChatState.pendingHardTimeout);
  ChatState.pendingHardTimeout = setTimeout(function () {
    if (!ChatState.pendingResponseAt || ChatState.pendingTabId !== pendingTab) return;
    clearChatPending(pendingTab);
  }, 180000);
}

function scheduleChatSendCheck(sentPayload) {
  setTimeout(function () {
    var pending = ChatState.pendingSend;
    if (!pending || pending.payload !== sentPayload) return;
    if (pending.acked) {
      ChatState.pendingSend = null;
      return;
    }
    if (pending.attempts >= 3) {
      var ownerTab = pending.tabId || "tab-default";
      ChatState.pendingSend = null;
      if (Array.isArray(ChatState.offlineQueue)) {
        ChatState.offlineQueue = ChatState.offlineQueue.filter(function (queued) {
          return queued !== sentPayload;
        });
      }
      var message = (typeof gbT === "function")
        ? gbT("chat-message-not-delivered", "Message not delivered — reconnecting")
        : "Message not delivered — reconnecting";
      notify(message, "error", { reconnect: true });
      if (typeof clearChatPending === "function") clearChatPending(ownerTab);
      if (window.GBTurn && typeof GBTurn.fail === "function") GBTurn.fail(message, { tabId: ownerTab });
      return;
    }
    ChatState.pendingSend = {
      payload: sentPayload,
      at: Date.now(),
      attempts: pending.attempts + 1,
      acked: false,
      tabId: pending.tabId || "tab-default",
    };
    if (!Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = [];
    if (ChatState.offlineQueue.indexOf(sentPayload) === -1) {
      ChatState.offlineQueue.push(sentPayload);
    }
    if (typeof connectWebSocket === "function") connectWebSocket();
    scheduleChatSendCheck(sentPayload);
  }, 6000);
}
window.scheduleChatSendCheck = scheduleChatSendCheck;

function clientCapabilities() {
  var controls = (window.GBChatControls && typeof window.GBChatControls.getState === "function")
    ? window.GBChatControls.getState()
    : { web: true, mediaType: "auto", agent: true, appAutomation: true };
  var surfaces = ["text"];
  if (controls.appAutomation !== false) surfaces.push("ui_plan");
  var caps = {
    surfaces: surfaces,
    input: "text,file,audio,camera",
    locale: (function () { try { return localStorage.getItem("gb-locale") || navigator.language || "en"; } catch (e) { return "en"; } })(),
    preview_mode: !!(window.GBPreviewMode && window.GBPreviewMode.isOn()),
    max_live_apps: 2,
    ui_automation: controls.appAutomation !== false,
  };
  if (controls.mediaType && controls.mediaType !== "auto") caps.media_type = controls.mediaType;
  return caps;
}
window.gbClientCapabilities = clientCapabilities;

function sendMessage(messageContent, extra) {
  var input = document.getElementById("messageInput");
  if (!input) return;

  var content = messageContent || input.value.trim();
  var explicitProjectSend = !!(extra && extra.project_context &&
    typeof extra.project_context === "object");
  var askDraft = null;
  if (!explicitProjectSend) {
    try {
      askDraft = window.GBChatAskAbout && typeof window.GBChatAskAbout.review === "function"
        ? window.GBChatAskAbout.review() : null;
    } catch (e) { askDraft = null; }
  }
  if (askDraft && typeof askDraft.recheck === "function") {
    var verdict = null;
    try { verdict = askDraft.recheck(); } catch (e) { verdict = false; }
    if (verdict === false || (verdict && verdict.allowed === false)) {
      var staleMessage = (verdict && verdict.message) || (typeof gbT === "function"
        ? gbT("entity-chat-context-unavailable", "This selection is no longer available. Choose it again to ask about it.")
        : "This selection is no longer available. Choose it again to ask about it.");
      if (typeof notify === "function") notify(staleMessage, "error");
      if (typeof setChatStatus === "function") setChatStatus(staleMessage);
      if (typeof input.focus === "function") input.focus({ preventScroll: true });
      return;
    }
  }
  if (askDraft && typeof gbChatAskContextHasIdentity === "function" &&
      !gbChatAskContextHasIdentity(askDraft)) {
    var incompleteMessage = typeof gbT === "function"
      ? gbT("chat-ask-context-incomplete",
        "The selected project, branch or file context is missing. Retry before sending.")
      : "The selected project, branch or file context is missing. Retry before sending.";
    if (typeof notify === "function") {
      notify(incompleteMessage, "error", {
        retry: function () {
          var current = window.GBChatAskAbout && typeof window.GBChatAskAbout.review === "function"
            ? window.GBChatAskAbout.review() : null;
          if (!current || !gbChatAskContextHasIdentity(current)) return Promise.resolve(false);
          sendMessage(messageContent, extra);
          return Promise.resolve(true);
        }
      });
    }
    if (typeof setChatStatus === "function") setChatStatus(incompleteMessage);
    if (typeof input.focus === "function") input.focus({ preventScroll: true });
    return;
  }
  if (askDraft && askDraft.context) {
    if (typeof gbChatAskPreparedContent === "function") {
      content = gbChatAskPreparedContent(content, askDraft).content;
    } else {
      var askContext = gbChatAskContextLine(askDraft);
      if (askContext && content.indexOf(askDraft.context) === -1) {
        content = content ? askContext + "\n" + content : askContext;
      }
    }
  }

  var fileInput = document.getElementById("messageFile");
  var preparedAttachments = extra && extra.__preparedAttachments;
  var files = preparedAttachments
    ? preparedAttachments
    : (fileInput && fileInput.files
      ? Array.prototype.slice.call(fileInput.files)
      : []);
  var fileNames = files.map(function (file) { return file.name; }).join(", ");

  if (!content && !files.length) return;

  var blocked = (ChatState.botAccess === "auth_required" || window.chatAccessTerminal === "auth") ? "auth" : (ChatState.botAccess === "probe_error" || window.chatAccessTerminal === "probe") ? "probe" : "";
  if (blocked) {
    clearBlockedChatTurn();
    if (!messageContent) { var blockedInput = document.getElementById("messageInput"); if (blockedInput) blockedInput.value = content; }
    if (blocked === "auth") notify(chatPrivateSigninMessage(), "error");
    return;
  }

  var MAX_ATTACH_BYTES = 50 * 1024 * 1024;
  var tooBig = files.filter(function (file) { return file.size > MAX_ATTACH_BYTES; });
  if (tooBig.length) {
    var names = tooBig.map(function (file) { return file.name; }).join(", ");
    if (typeof notify === "function") {
      notify(gbT("chat-notify-attachment-too-large-50-mb-per-file-limit", "Attachment too large (50 MB per file limit): ") + names, "error");
    }
    if (fileInput) fileInput.value = "";
    return;
  }

  if (files.length && !preparedAttachments) {
    var readChip = document.getElementById("fileChip");
    var attachmentOwner = function () {
      return JSON.stringify([window.GBSession?.credentialVersion?.(), window.__GB_SESSION__?.user_id,
        ChatState.currentUserId, ChatState.currentBotId, ChatState.currentBotName,
        ChatState.currentSessionId, window.GBTabs?.state?.activeTabId]);
    };
    var originalOwner = attachmentOwner();
    var selectionCurrent = function () {
      return originalOwner === attachmentOwner() && input === document.getElementById("messageInput") &&
        fileInput === document.getElementById("messageFile") && files.length === fileInput.files.length &&
        files.every(function (file, index) { return fileInput.files[index] === file; });
    };
    if (readChip) {
      readChip.textContent = ((typeof gbT === "function") ? gbT("chat-str-preparing", "⏳ Preparing ") : "⏳ Preparing ") + fileNames + "…";
      readChip.style.display = "inline-flex";
    }
    return readAttachments(files).then(function (attachments) {
      if (!selectionCurrent()) return;
      var follow = Object.assign({}, extra || {});
      follow.__preparedAttachments = attachments;
      return sendMessage(messageContent, follow);
    }, function (error) {
      if (!selectionCurrent()) return;
      if (readChip) {
        readChip.textContent = ((typeof gbT === "function") ? gbT("chat-str-could-not-read", "⚠ Could not read ") : "⚠ Could not read ") + (error && error.message ? error.message : "");
      }
      if (typeof notify === "function") {
        notify((typeof gbT === "function") ? gbT("chat-attachment-read-failed", "Could not read an attachment. Attach it again.") : "Could not read an attachment. Attach it again.", "error", {
          retry: function () { return sendMessage(messageContent, extra); }
        });
      }
      if (typeof input.focus === "function") input.focus({ preventScroll: true });
      return undefined;
    });
  }

  if (ChatState.isStreaming && ChatState.streamingMessageId) {
    finalizeStreaming();
    ChatState.isStreaming = false;
  }

  if (!messageContent) {
    hideMentionDropdown();
    input.value = "";
    if (input.tagName === "TEXTAREA") input.style.height = "";
    if (window.GBChatDrafts && typeof window.GBChatDrafts.clear === "function") {
      window.GBChatDrafts.clear();
    }
    input.focus({ preventScroll: true });
  }

  var wasAtBottom = true;
  var pane = document.getElementById("messages");
  if (pane) wasAtBottom = pane.scrollHeight - pane.scrollTop - pane.clientHeight < 80;

  var display = content || ("📎 " + fileNames);
  if (content && fileNames) display += "\n\n📎 " + fileNames;

  var selectedMentions = Array.isArray(ChatState.selectedMentions) ? ChatState.selectedMentions : [];
  // Keep record ids tied to the visible draft. A background send, or
  // deleting a reference from the composer, must not forward its metadata.
  ChatState.selectedMentions = messageContent ? selectedMentions.filter(function (m) { return m.marker; }) : [];
  selectedMentions = selectedMentions.filter(function (m) {
    return !m.marker || (!messageContent && content.includes(m.marker));
  });

  var driveFiles = [];
  try {
    if (window.DriveModule && typeof DriveModule.getRecentFileNames === "function") {
      driveFiles = DriveModule.getRecentFileNames();
    } else if (window.__driveRecentFiles) {
      driveFiles = window.__driveRecentFiles;
    }
  } catch (e) { window.gbLogError ? gbLogError(e, "sendMessage") : console.error("sendMessage", e); }

  var modelPicker = document.getElementById("modelPicker");
  var selectedModel = modelPicker ? modelPicker.value : "auto";
  var outgoingSwitchers = typeof activeSwitcherIds === "function"
    ? activeSwitcherIds()
    : Array.from(ChatState.activeSwitchers || []);

  var controls = (window.GBChatControls && typeof window.GBChatControls.getState === "function")
    ? window.GBChatControls.getState()
    : { web: true, mediaType: "auto", agent: true, appAutomation: true };

  var isAnonymous = !!(window.__BOT_IS_PUBLIC__ && !(window.GBSecurity && GBSecurity.isAuthenticated && GBSecurity.isAuthenticated()));

  function generateTurnMessageId() {
    try { if (typeof crypto !== "undefined" && crypto && typeof crypto.randomUUID === "function") return crypto.randomUUID(); }
    catch (e) { window.gbLogError ? gbLogError(e, "generateTurnMessageId") : console.error("generateTurnMessageId", e); }
    return "m-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  var payload = {
    bot_id: ChatState.currentBotId,
    user_id: ChatState.currentUserId,
    session_id: ChatState.currentSessionId,
    channel: "web",
    content: content,
    message_type: MessageType.USER,
    message_id: generateTurnMessageId(),
    client_id: ChatState.clientId,
    active_switchers: outgoingSwitchers,
    drive_context: (!isAnonymous && driveFiles.length > 0 && (!window.GBPrivacy || GBPrivacy.getSettings().save_memory !== false)) ? { source: "user_drive", untrusted: true, files: driveFiles.slice(0, 20) } : undefined,
    index_all_drive: (function () { try { return localStorage.getItem("gb-index-all-drive") !== "false"; } catch (e) { return true; } })(),
    model_preference: selectedModel !== "auto" ? selectedModel : undefined,
    client_capabilities: clientCapabilities(),
    web_search: (typeof controls.web === "boolean") ? controls.web : (window.ChatWebSearch ? window.ChatWebSearch.isEnabled() : true),
    agent_enabled: controls.agent !== false,
    ui_automation: controls.appAutomation !== false,
    media_type: controls.mediaType || "auto",
    mentions: selectedMentions.map(function (mention) {
      return { kind: mention.kind, id: mention.id, label: mention.name, project_id: mention.project_id || null };
    }),
    selection: (window.GBSelection && typeof window.GBSelection.snapshot === "function")
      ? window.GBSelection.snapshot()
      : undefined,
    timestamp: new Date().toISOString(),
  };

  if (extra && typeof extra === "object") {
    Object.keys(extra).forEach(function (key) {
      if (key !== "__preparedAttachments" && extra[key] !== undefined) payload[key] = extra[key];
    });
  }

  var explicitProjectContext = !!(payload.project_context && typeof payload.project_context === "object" && payload.project_context.project_id);
  var projectMention = explicitProjectContext ? null : selectedMentions.find(function (mention) {
    return mention.kind === "project" && mention.id;
  });
  if (!explicitProjectContext && !projectMention && !selectedMentions.some(function (m) { return m.marker; }) && Array.isArray(ChatState.projectCatalog)) {
    var directMatch = content.match(/(?:^|\s)@([A-Za-z0-9][A-Za-z0-9_.-]*)/);
    if (directMatch) {
      var directName = directMatch[1].toLowerCase();
      var directProject = ChatState.projectCatalog.find(function (project) {
        return String(project.name || "").toLowerCase() === directName;
      });
      if (directProject) {
        projectMention = {
          id: directProject.id || directProject.project_id,
          name: directProject.name,
        };
      }
    }
  }
  if (!explicitProjectContext && !projectMention && typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
    var vibeName = String(window.currentProject || "").trim();
    var vibeMatch = content.match(/(?:^|\s)@([A-Za-z0-9][A-Za-z0-9_.-]*)/);
    if (vibeMatch && vibeName && vibeMatch[1].toLowerCase() === vibeName.toLowerCase()) {
      projectMention = { id: window.currentProjectId, name: vibeName };
    }
  }
  if (projectMention) {
    payload.project_context = {
      project_id: String(projectMention.id),
      project_name: String(projectMention.name || ""),
    };
    payload.project_id = payload.project_context.project_id;
    payload.project_name = payload.project_context.project_name;
  }

  ChatState.lastUserTurnPayload = payload;

  var lateBlocked = (ChatState.botAccess === "auth_required" || window.chatAccessTerminal === "auth") ? "auth" : (ChatState.botAccess === "probe_error" || window.chatAccessTerminal === "probe") ? "probe" : "";
  if (lateBlocked) {
    clearBlockedChatTurn();
    if (!messageContent) { var lateInput = document.getElementById("messageInput"); if (lateInput) lateInput.value = content; }
    if (lateBlocked === "auth") notify(chatPrivateSigninMessage(), "error");
    return;
  }

  addMessage("user", display);
  if (window.GBTurn) {
    GBTurn.start(content || fileNames);
    var activeTurn = typeof GBTurn.active === "function" ? GBTurn.active() : null;
    if (activeTurn) activeTurn.payload = payload;
  } else if (typeof showThinkingIndicator === "function") showThinkingIndicator();
  if (wasAtBottom) {
    ChatState.isUserScrolling = false;
    ChatState.isUserAtBottom = true;
    scrollToBottom(false);
  }

  var finalSend = function () {
    var sentPayload = payload;
    var sentOk = false;
    try {
      ChatState.ws.send(JSON.stringify(sentPayload));
      sentOk = true;
    } catch (sendError) {
      if (window.gbLogError) gbLogError(sendError, "sendMessage");
      else console.error("sendMessage", sendError);
      if (!Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = [];
      if (ChatState.offlineQueue.indexOf(sentPayload) === -1) {
        ChatState.offlineQueue.push(sentPayload);
      }
      notify((typeof gbT === "function") ? gbT("chat-reconnecting-queued", "Reconnecting — your message will be sent when the connection is back.") : "Reconnecting — your message will be sent when the connection is back.", "info", { reconnect: true });
      if (typeof connectWebSocket === "function") connectWebSocket();
    }
    armChatPending(content || "");
    ChatState.pendingSend = {
      payload: sentPayload,
      at: Date.now(),
      attempts: 1,
      acked: false,
      tabId: ChatState.pendingTabId || "tab-default",
    };
    scheduleChatSendCheck(sentPayload);
    if (files.length) {
      var attachSent = (typeof gbT === "function")
        ? (files.length === 1 ? gbT("chat-attachment-sent", "Attachment sent: ") : gbT("chat-attachments-sent", "Attachments sent: "))
        : (files.length === 1 ? "Attachment sent: " : "Attachments sent: ");
      notify(attachSent + fileNames, "success");
    }
    if (fileInput) { fileInput.value = ""; }
    var chip = document.getElementById("fileChip");
    if (chip) { chip.style.display = "none"; chip.textContent = ""; chip.title = ""; }
    window.GBChatStagedFiles?.dismiss?.();
    if (sentOk) {
      window.dispatchEvent(new CustomEvent("gb-chat-message-sent", {
        detail: {
          session_id: ChatState.currentSessionId,
          content_length: (content || "").length,
          model: selectedModel,
        },
      }));
    }
  };

  function readAttachments(list) {
    return Promise.all(list.map(function (attachment) {
      return new Promise(function (resolve, reject) {
        var reader = new FileReader();
        reader.onerror = function () { reject(new Error(attachment.name)); };
        reader.onload = function () {
          resolve({
            name: attachment.name,
            content_base64: String(reader.result).split(",")[1] || reader.result,
          });
        };
        reader.readAsDataURL(attachment);
      });
    }));
  }

  function trackQueuedSend(queuedPayload, label) {
    if (ChatState.botAccess === "auth_required" || ChatState.botAccess === "probe_error" || window.chatAccessTerminal) return;
    armChatPending(label || "");
    ChatState.pendingSend = {
      payload: queuedPayload,
      at: Date.now(),
      attempts: 1,
      acked: false,
      tabId: ChatState.pendingTabId || "tab-default",
    };
    scheduleChatSendCheck(queuedPayload);
  }
  if (preparedAttachments) {
    payload.files = preparedAttachments;
    payload.file = preparedAttachments[0];
    if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
      finalSend();
    } else {
      notify((typeof gbT === "function") ? gbT("chat-attachment-queued", "Connection is back shortly — attachment queued") : "Connection is back shortly — attachment queued", "info");
      queueOfflineMessage(payload);
      trackQueuedSend(payload, content || "attachment");
    }
  } else if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
    finalSend();
  } else {
    queueOfflineMessage(payload);
    trackQueuedSend(payload, content || "");
  }
}

