"use strict";

function clearChatPending() {
  ChatState.pendingResponseAt = null;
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
  clearChatPending();
  ChatState.pendingResponseAt = Date.now();
  ChatState.pendingText = text || "";
  var slowAfter = (window.GBTurn && GBTurn.SLOW_AFTER_MS) || 12000;
  ChatState.responseWatchdog = setTimeout(function () {
    if (!ChatState.pendingResponseAt) return;
    if (window.GBTurn && GBTurn.slow()) return;
    if (ChatState.isStreaming) return;
    if (typeof setChatStatus === "function") setChatStatus("Waiting for the model… the provider may be busy.");
  }, slowAfter);
  if (ChatState.pendingHardTimeout) clearTimeout(ChatState.pendingHardTimeout);
  ChatState.pendingHardTimeout = setTimeout(function () {
    if (!ChatState.pendingResponseAt) return;
    clearChatPending();
  }, 180000);
}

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

function gbChatAskContextLine(draft) {
  try {
    if (!draft && window.GBChatAskAbout && typeof window.GBChatAskAbout.review === "function") {
      draft = window.GBChatAskAbout.review();
    }
    if (!draft || !draft.context) return "";
    var template = typeof gbT === "function"
      ? gbT("entity-chat-context", "Context: {context}", { context: draft.context })
      : "Context: {context}";
    return String(template == null ? "Context: {context}" : template).replace(
      /\{\s*\$?\s*context\s*\}/g, function () { return String(draft.context); });
  } catch (e) { return ""; }
}
window.gbChatAskContextLine = gbChatAskContextLine;

function sendMessage(messageContent, extra) {
  var input = document.getElementById("messageInput");
  if (!input) return;

  var content = messageContent || input.value.trim();
  var askDraft = null;
  try {
    askDraft = window.GBChatAskAbout && typeof window.GBChatAskAbout.review === "function"
      ? window.GBChatAskAbout.review() : null;
  } catch (e) { askDraft = null; }
  var askContext = askDraft && askDraft.context ? gbChatAskContextLine(askDraft) : "";
  if (askContext && content && content.indexOf(askDraft.context) === -1) content = askContext + "\n" + content;

  var fileInput = document.getElementById("messageFile");
  var files = fileInput && fileInput.files
    ? Array.prototype.slice.call(fileInput.files)
    : [];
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

  if (ChatState.isStreaming && ChatState.streamingMessageId) {
    finalizeStreaming();
    ChatState.isStreaming = false;
  }

  if (!messageContent) {
    hideMentionDropdown();
    input.value = "";
    if (input.tagName === "TEXTAREA") input.style.height = "";
    input.focus({ preventScroll: true });
  }

  var wasAtBottom = true;
  var pane = document.getElementById("messages");
  if (pane) wasAtBottom = pane.scrollHeight - pane.scrollTop - pane.clientHeight < 80;

  var display = content || ("📎 " + fileNames);
  if (content && fileNames) display += "\n\n📎 " + fileNames;

  var selectedMentions = Array.isArray(ChatState.selectedMentions) ? ChatState.selectedMentions : [];
  ChatState.selectedMentions = [];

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
      if (extra[key] !== undefined) payload[key] = extra[key];
    });
  }

  var explicitProjectContext = !!(payload.project_context && typeof payload.project_context === "object" && payload.project_context.project_id);
  var projectMention = explicitProjectContext ? null : selectedMentions.find(function (mention) {
    return mention.kind === "project" && mention.id;
  });
  if (!explicitProjectContext && !projectMention && Array.isArray(ChatState.projectCatalog)) {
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
  if (window.GBTurn) GBTurn.start(content || fileNames);
  else if (typeof showThinkingIndicator === "function") showThinkingIndicator();
  if (wasAtBottom) {
    ChatState.isUserScrolling = false;
    ChatState.isUserAtBottom = true;
    scrollToBottom(false);
  }

  var finalSend = function () {
    var sentPayload = payload;
    ChatState.ws.send(JSON.stringify(sentPayload));
    armChatPending(content || "");
    ChatState.pendingSend = {
      payload: sentPayload,
      at: Date.now(),
      attempts: 1,
      acked: false,
    };
    setTimeout(function () {
      var pending = ChatState.pendingSend;
      if (!pending || pending.payload !== sentPayload) return;
      if (pending.acked) {
        ChatState.pendingSend = null;
        return;
      }
      if (pending.attempts >= 3) {
        ChatState.pendingSend = null;
        notify((typeof gbT === "function") ? gbT("chat-message-not-delivered", "Message not delivered — reconnecting") : "Message not delivered — reconnecting", "error", { reconnect: true });
        return;
      }
      ChatState.pendingSend = {
        payload: sentPayload,
        at: Date.now(),
        attempts: pending.attempts + 1,
        acked: false,
      };
      if (!Array.isArray(ChatState.offlineQueue)) ChatState.offlineQueue = [];
      ChatState.offlineQueue.push(sentPayload);
      if (typeof connectWebSocket === "function") connectWebSocket();
    }, 6000);
    if (files.length) {
      var attachSent = (typeof gbT === "function")
        ? (files.length === 1 ? gbT("chat-attachment-sent", "Attachment sent: ") : gbT("chat-attachments-sent", "Attachments sent: "))
        : (files.length === 1 ? "Attachment sent: " : "Attachments sent: ");
      notify(attachSent + fileNames, "success");
    }
    if (fileInput) { fileInput.value = ""; }
    var chip = document.getElementById("fileChip");
    if (chip) { chip.style.display = "none"; chip.textContent = ""; }
    window.dispatchEvent(new CustomEvent("gb-chat-message-sent", {
      detail: {
        session_id: ChatState.currentSessionId,
        content_length: (content || "").length,
        model: selectedModel,
      },
    }));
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

  if (files.length && ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
    var activeChip = document.getElementById("fileChip");
    if (activeChip) {
      activeChip.textContent = gbT("chat-str-preparing", "⏳ Preparing ") + fileNames + "…";
      activeChip.style.display = "inline-flex";
    }
    readAttachments(files).then(function (attachments) {
      payload.files = attachments;
      payload.file = attachments[0];
      finalSend();
    }).catch(function (error) {
      if (activeChip) activeChip.textContent = gbT("chat-str-could-not-read", "⚠ Could not read ") + error.message;
      notify((typeof gbT === "function") ? gbT("chat-attachment-read-failed", "Could not read an attachment. Attach it again.") : "Could not read an attachment. Attach it again.", "error");
    });
  } else if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
    finalSend();
  } else if (files.length) {
    notify((typeof gbT === "function") ? gbT("chat-attachment-queued", "Connection is back shortly — attachment queued") : "Connection is back shortly — attachment queued", "info");
    readAttachments(files).then(function (attachments) {
      payload.files = attachments;
      payload.file = attachments[0];
      queueOfflineMessage(payload);
    }).catch(function () {
      notify((typeof gbT === "function") ? gbT("chat-attachment-read-failed", "Could not read an attachment. Attach it again.") : "Could not read an attachment. Attach it again.", "error");
    });
  } else {
    queueOfflineMessage(payload);
  }
}

