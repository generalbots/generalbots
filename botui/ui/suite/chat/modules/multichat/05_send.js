"use strict";


(function () {
  var MC = window.GBMultiChat;


  function clearTabAck(t) {
    if (!t) return;
    if (t.ackTimer) {
      clearTimeout(t.ackTimer);
      t.ackTimer = null;
    }
    t.pendingAck = null;
  }

  function armTabAck(t, payload) {
    if (!t) return;
    clearTabAck(t);
    var ack = { payload: payload, attempts: 1 };
    t.pendingAck = ack;
    function expire() {
      if (t.pendingAck !== ack) return;
      if (t.ws && t.ws.readyState === WebSocket.OPEN) {
        t.pendingAck = null;
        return;
      }
      if (ack.attempts >= 2) {
        t.pendingAck = null;
        if (typeof notify === "function") {
          notify((typeof gbT === "function") ? gbT("chat-message-not-delivered", "Message not delivered — reconnecting") : "Message not delivered — reconnecting", "error");
        }
        return;
      }
      ack.attempts += 1;
      try {
        if (t.ws && t.ws.readyState < WebSocket.CLOSING) t.ws.close();
      } catch (e) {   }
      t.pending = t.pending || [];
      t.pending.push(ack.payload);
      MC.connectTab(t);
      t.ackTimer = setTimeout(expire, 8000);
    }
    t.ackTimer = setTimeout(expire, 7000);
  }

  MC.sendInTab = function (tabId, text, fileOrFiles) {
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
      window.armChatPending(text || (file && file.name) || "");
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
      active_switchers: Array.from(
        t.switchers instanceof Set ? t.switchers : []
      ),
      timestamp: new Date().toISOString(),
      client_capabilities: window.gbClientCapabilities
        ? window.gbClientCapabilities()
        : undefined,
    };
    function dispatch() {
      t.pending = t.pending || [];
      if (t.ws && t.ws.readyState === WebSocket.OPEN) {
        try {
          t.ws.send(JSON.stringify(payload));
          armTabAck(t, payload);
        } catch (e) {
          t.pending.push(payload);
          MC.connectTab(t);
        }
      } else {
        t.pending.push(payload);
        if (!t.ws || t.ws.readyState >= WebSocket.CLOSING) MC.connectTab(t);
      }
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
    if (!t.ws || t.ws.readyState !== WebSocket.OPEN) return;
    var qd = t.pending.splice(0, t.pending.length);
    qd.forEach(function (p) {
      try { t.ws.send(JSON.stringify(p)); } catch (e) { t.pending.push(p); }
    });
  };


  MC.clearTabAck = clearTabAck;
})();
