"use strict";


(function () {
  var MC = window.GBMultiChat;


  var sendOwners = new WeakMap();

  function belongsToTab(t, payload) {
    var original = sendOwners.get(payload);
    return MC.tabs[t.id] === t && original && original.tab === t &&
      original.owner === MC.socketOwner() &&
      (!payload.session_id || payload.session_id === t.sessionId) &&
      (!payload.bot_id || payload.bot_id === "default" || payload.bot_id === t.botId) &&
      (!payload.user_id || payload.user_id === t.userId);
  }

  function ready(t, payload) {
    if (!belongsToTab(t, payload) || !t.ws || t.ws !== t.boundSocket ||
        t.boundOwner !== MC.socketOwner() || t.ws.readyState !== WebSocket.OPEN) return false;
    payload.session_id = t.sessionId;
    payload.user_id = t.userId;
    payload.bot_id = t.botId;
    return true;
  }

  function clearTabAck(t) {
    if (!t) return;
    if (t.ackTimer) {
      clearTimeout(t.ackTimer);
      t.ackTimer = null;
    }
    t.pendingAck = null;
  }

  function queueTabPayload(t, payload) {
    if (!t || !payload) return;
    t.pending = t.pending || [];
    if (t.pending.indexOf(payload) === -1) t.pending.push(payload);
  }

  function newMessageId() {
    try {
      if (typeof crypto !== "undefined" && crypto && typeof crypto.randomUUID === "function") {
        return crypto.randomUUID();
      }
    } catch (e) {   }
    return "m-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2, 10);
  }

  function armTabAck(t, payload) {
    if (!t) return;
    clearTabAck(t);
    var ack = { payload: payload, attempts: 1 };
    t.pendingAck = ack;
    function expire() {
      if (t.pendingAck !== ack) return;
      if (!belongsToTab(t, payload)) {
        clearTabAck(t);
        t.pending = (t.pending || []).filter(function (item) { return item !== payload; });
        return;
      }
      if (ack.attempts >= 3) {
        t.pendingAck = null;
        t.pending = (t.pending || []).filter(function (queued) { return queued !== ack.payload; });
        var message = (typeof gbT === "function") ? gbT("chat-message-not-delivered", "Message not delivered — reconnecting") : "Message not delivered — reconnecting";
        if (typeof notify === "function") notify(message, "error", { reconnect: true });
        if (typeof window.clearChatPending === "function") window.clearChatPending(t.id);
        if (window.GBTurn && typeof GBTurn.fail === "function") GBTurn.fail(message, { tabId: t.id });
        return;
      }
      ack.attempts += 1;
      try {
        if (t.ws && t.ws.readyState < WebSocket.CLOSING) t.ws.close();
      } catch (e) {   }
      queueTabPayload(t, ack.payload);
      MC.connectTab(t);
      t.ackTimer = setTimeout(expire, 8000);
    }
    t.ackTimer = setTimeout(expire, 7000);
  }

  MC.sendInTab = function (tabId, text, fileOrFiles, extra) {
    var t = MC.tabs[tabId];
    if (!t) return;
    var files = Array.isArray(fileOrFiles)
      ? fileOrFiles.filter(Boolean)
      : (fileOrFiles ? [fileOrFiles] : []);
    var file = files[0] || null;
    text = (text || "").trim();
    if (!text && !files.length) return;
    var display = text || ("📎 " + file.name);
    if (typeof window.armChatPending === "function") {
      window.armChatPending(text || (file && file.name) || "", tabId);
    }
    MC.appendToContainer(t.pane, "user", display);
    if (window.GBTurn) {
      GBTurn.start(text || (file && file.name) || "", {
        tabId: t.id,
        pane: t.pane,
        sessionId: t.sessionId,
      });
    } else if (typeof showThinkingIndicator === "function") {
      showThinkingIndicator();
    }
    MC.pushScrollback(t, "user", display);
    MC.schedulePersist();
    var payload = {
      bot_id: t.botId || "default",
      user_id: t.userId || "",
      session_id: t.sessionId,
      channel: "web",
      content: text,
      message_type: 1,
      message_id: newMessageId(),
      client_id: (window.ChatState && ChatState.clientId) || undefined,
      active_switchers: Array.from(
        t.switchers instanceof Set ? t.switchers : []
      ),
      timestamp: new Date().toISOString(),
      client_capabilities: window.gbClientCapabilities
        ? window.gbClientCapabilities()
        : undefined,
    };
    // Approval callbacks can target a project other than the active tab's
    // default context. Preserve the reviewed identity on the per-tab wire
    // payload so the server rechecks and executes that same project.
    var projectContext = extra && extra.project_context;
    var projectId = projectContext && typeof projectContext.project_id === "string"
      ? projectContext.project_id.trim()
      : "";
    if (projectId) {
      payload.project_context = {
        project_id: projectId,
        project_name: typeof projectContext.project_name === "string"
          ? projectContext.project_name
          : "",
      };
      payload.project_id = projectId;
      payload.project_name = payload.project_context.project_name;
    }
    sendOwners.set(payload, { tab: t, owner: MC.socketOwner() });
    var activeTurn = window.GBTurn && typeof GBTurn.active === "function"
      ? GBTurn.active({ tabId: t.id })
      : null;
    if (activeTurn) activeTurn.payload = payload;
    function dispatch() {
      if (!belongsToTab(t, payload)) return;
      if (ready(t, payload)) {
        try {
          t.ws.send(JSON.stringify(payload));
        } catch (e) {
          queueTabPayload(t, payload);
          armTabAck(t, payload);
          MC.connectTab(t);
          return;
        }
      } else {
        queueTabPayload(t, payload);
        MC.connectTab(t);
      }
      armTabAck(t, payload);
    }
    if (files.length) {
      var readers = files.map(function (attachment) {
        return new Promise(function (resolve, reject) {
          var reader = new FileReader();
          reader.onerror = function () { reject(attachment.name); };
          reader.onload = function () {
            resolve({
              name: attachment.name,
              content_base64: String(reader.result).split(",")[1] || reader.result,
            });
          };
          reader.readAsDataURL(attachment);
        });
      });
      Promise.all(readers)
        .then(function (attachments) {
          payload.files = attachments;
          payload.file = attachments[0];
          dispatch();
        })
        .catch(function () {
          notify((typeof gbT === "function") ? gbT("chat-attachment-read-failed", "Could not read an attachment. Attach it again.") : "Could not read an attachment. Attach it again.", "error");
        });
    } else {
      dispatch();
    }
  };
  (function () {
    setInterval(function () {
      Object.keys(MC.tabs).forEach(function (id) {
        var t = MC.tabs[id];
        if (t && t.pending && t.pending.length && t.ws && t.ws.readyState === WebSocket.OPEN) {
          MC.sendPending(t);
        }
      });
    }, 1000);
  })();

  MC.tabByElement = function (el) {
    var id = el && el.getAttribute ? el.getAttribute("data-tab-id") : null;
    return id ? MC.tabs[id] || null : null;
  };

  MC.sendPending = function (t) {
    if (!t.pending || !t.pending.length) return;
    if (!t.ws || t.ws !== t.boundSocket || t.ws.readyState !== WebSocket.OPEN) return;
    var qd = t.pending.splice(0, t.pending.length);
    qd.forEach(function (p) {
      if (!ready(t, p)) return;
      try { t.ws.send(JSON.stringify(p)); }
      catch (e) { queueTabPayload(t, p); }
    });
  };

  MC.resendInTab = function (tabId, payload) {
    var t = MC.tabs[tabId];
    if (!t || !payload || !belongsToTab(t, payload)) return;
    if (!payload.message_id) payload.message_id = newMessageId();
    if (ready(t, payload)) {
      try {
        t.ws.send(JSON.stringify(payload));
      } catch (e) {
        queueTabPayload(t, payload);
        MC.connectTab(t);
      }
    } else {
      queueTabPayload(t, payload);
      MC.connectTab(t);
    }
    if (typeof window.armChatPending === "function") {
      window.armChatPending(payload.content || "", tabId);
    }
    armTabAck(t, payload);
    if (window.GBTurn) {
      GBTurn.start(payload.content || "", {
        tabId: t.id,
        pane: t.pane,
        sessionId: t.sessionId,
        payload: payload,
      });
    } else if (typeof showThinkingIndicator === "function") {
      showThinkingIndicator();
    }
  };


  MC.clearTabAck = clearTabAck;
})();
