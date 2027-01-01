"use strict";


(function () {
  var MC = window.GBMultiChat;

  function resolveBotName() {
    return (
      (window.GBResolveActiveBot && GBResolveActiveBot()) ||
      (window.ChatState && window.ChatState.currentBotName) ||
      window.__INITIAL_BOT_NAME__ ||
      "default"
    );
  }

  function owner() {
    return JSON.stringify([window.GBTabs?.currentScope?.(), window.GBSession?.credentialVersion?.(),
      window.__GB_SESSION__?.user_id, resolveBotName()]);
  }
  MC.socketOwner = owner;

  function connectTab(t) {
    if (!t || MC.tabs[t.id] !== t) return;
    if (t.ws && (t.ws.readyState === WebSocket.OPEN || t.ws.readyState === WebSocket.CONNECTING) && t.sessionId) {
      return;
    }
    var generation = (t.wsGeneration || 0) + 1;
    t.wsGeneration = generation;
    t.boundSocket = null;
    var active = owner();
    var sessionId = t.sessionId;
    var botName = resolveBotName();
    function current() {
      return MC.tabs[t.id] === t && t.wsGeneration === generation &&
        t.sessionId === sessionId && owner() === active;
    }
    if (t.ws) {
      try {
        t.ws.onmessage = null;
        t.ws.onclose = null;
        t.ws.close();
      } catch (e) {   }
      t.ws = null;
    }
    var headers = {};
    var tok = MC.token();
    if (tok) headers["Authorization"] = "Bearer " + tok;
    var authUrl = "/api/auth?bot_name=" + encodeURIComponent(botName);
    if (t.sessionId) authUrl += "&session_id=" + encodeURIComponent(t.sessionId);
    else if (t.freshSession) authUrl += "&new=1";
    fetch(authUrl, { headers: headers, credentials: "same-origin", mode: "same-origin",
      cache: "no-store", redirect: "error" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (auth) {
        if (!current() || !auth || (!sessionId && !auth.session_id)) return;
        if (!t.sessionId) {
          sessionId = auth.session_id;
          t.sessionId = auth.session_id;
          t.freshSession = false;
          GBTabs.state.tabs.forEach(function (st) {
            if (st.id === t.id) st.sessionId = t.sessionId;
          });
          if (MC.activeId === t.id && typeof MC.syncActiveSession === "function") {
            MC.syncActiveSession(t);
          }
        }
        var requestedBot = auth.bot_id || "default";
        var account = auth.is_authenticated || auth.status === "authenticated" ? auth.user_id : null;

        var proto = location.protocol === "https:" ? "wss://" : "ws://";
        var url =
          proto + location.host + "/ws?session_id=" + encodeURIComponent(t.sessionId) +
          "&user_id=" + encodeURIComponent(auth.user_id || "") +
          "&bot_name=" + encodeURIComponent(botName);
        var ws = new WebSocket(url);
        t.ws = ws;

        ws.onmessage = function (event) {
          if (!current() || t.ws !== ws) {
            ws.close(1000);
            return;
          }
          try {
            var data = JSON.parse(event.data);
            if (data.type === "connected") {
              var welcomeOk = t.boundSocket !== ws && typeof window.gbChatWelcomeMatches === "function"
                ? window.gbChatWelcomeMatches(data, {
                    session: sessionId, bot: requestedBot, account: account,
                    sessionUser: window.__GB_SESSION__?.user_id || null,
                  })
                : (t.boundSocket !== ws && data.session_id === sessionId && !!data.user_id &&
                    !!data.bot_id && (requestedBot === "default" || data.bot_id === requestedBot) &&
                    account === (data.account_id ?? null) &&
                    !(window.__GB_SESSION__?.user_id && window.__GB_SESSION__.user_id !== data.account_id));
              if (!welcomeOk) {
                try { ws.close(4008, "Session mismatch"); } catch (e) { /* socket already closing */ }
                return;
              }
              t.userId = data.user_id;
              t.botId = data.bot_id;
              t.boundSocket = ws;
              t.boundOwner = active;
              t.reconnects = 0;
              if (t.needsHistoryReplay) {
                t.needsHistoryReplay = false;
                replayHistory(t);
              }
              MC.sendPending(t);
              return;
            }
            if (t.boundSocket !== ws || (data.session_id && data.session_id !== sessionId)) return;
            if (data.type === "message_received") {
              var sent = t.pendingAck?.payload;
              if (sent && (!data.session_id || data.session_id === t.sessionId) &&
                  (!data.message_id || data.message_id === sent.message_id)) MC.clearTabAck(t);
              return;
            }
            if (data.event) return;  
            if (window.GBTurn) {
              try { GBTurn.observe(data, { tabId: t.id, pane: t.pane }); }
              catch (e) {   }
            }
            if (data.message_type === 2) {
              handleBotFrame(t, data);
            }
            if (data.message_type === 9 && data.plan && window.GBUiOrchestrator) {
              window.GBUiOrchestrator.executePlan(data.plan);
            }
            if (data.type === "CUSTOM" && data.data) {
              if (typeof window.clearChatPending === "function") window.clearChatPending(t.id);
              var paneRoot = t.pane && t.pane.querySelector(".chat-pane-messages");
              var name = data.data.name;
              if (name === "gb.app" && window.AppFrame) {
                window.AppFrame.renderFromFrame(data, paneRoot);
              } else if ((name === "gb.surface" || name === "gb.plan") && window.SurfaceRenderer) {
                window.SurfaceRenderer.renderFromFrame(data, paneRoot);
              } else if (name === "gb.question" && window.SurfaceRenderer) {
                window.SurfaceRenderer.renderQuestion(data, paneRoot);
              } else if (name === "gb.surface_update" && window.SurfaceRenderer) {
                window.SurfaceRenderer.applyUpdate(data);
              }
            }
          } catch (e) {   }
        };

        ws.onclose = function () {
          if (t.ws !== ws || !current()) return;
          t.boundSocket = null;
          t.reconnects = (t.reconnects || 0) + 1;
          if (t.reconnects <= 5) {
            setTimeout(function () {
              if (current() && t.ws === ws && ws.readyState >= WebSocket.CLOSING) {
                connectTab(t);
              }
            }, 1000 * t.reconnects);
          }
        };

      })
      .catch(function () {   });
  }

  function replayHistory(t) {
    var sessionId = t.sessionId;
    var generation = t.wsGeneration;
    var active = owner();
    var history = window.GBSidebarConvos;
    var url = "/api/chat/history/sessions/" + encodeURIComponent(t.sessionId) + "/messages";
    var init = { credentials: "same-origin", mode: "same-origin", cache: "no-store" };
    var request = history && history.readMessages
      ? history.readMessages(t.sessionId)
      : (window.GBSession?.fetch ? window.GBSession.fetch(url, init) : fetch(url, init));
    request
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(function (data) {
        if (MC.tabs[t.id] !== t || t.sessionId !== sessionId ||
            t.wsGeneration !== generation || owner() !== active) return;
        if (!data || !Array.isArray(data.messages)) return;
        var msgs = t.pane && t.pane.querySelector(".chat-pane-messages");
        if (msgs) msgs.innerHTML = "";
        t.scrollback = [];
        var previousRole = "";
        var previousContent = "";
        data.messages.forEach(function (m) {
          var sender = m.role === "user" ? "user" : "bot";
          var content = typeof m.content === "string" ? m.content : "";
          if (sender === "user" && Array.isArray(m.attachments) && m.attachments.length) {
            var names = m.attachments.map(function (a) {
              return a && a.name ? String(a.name) : "";
            }).filter(Boolean);
            if (names.length) {
              var suffix = "\u{1f4ce} " + names.join(", ");
              content = content ? content + "\n\n" + suffix : suffix;
            }
          }
          if (sender === "bot" && previousRole === "bot" && previousContent === content) {
            return;
          }
          previousRole = sender;
          previousContent = content;
          pushScrollback(t, sender, content);
          MC.appendToContainer(t.pane, sender, content);
        });
        if (typeof hydrateVmAttachments === "function") {
          hydrateVmAttachments(t.pane);
        }
        if (typeof snapToBottom === "function") {
          setTimeout(snapToBottom, 250);
        }
        if (typeof stickToBottom === "function") {
          stickToBottom(2500);
        }
        MC.schedulePersist();
      })
      .catch(function () {   });
  }


  function handleBotFrame(t, data) {
    if (t.usesStockDom) return;
    if (typeof window.gbLocalizeChatError === "function") {
      data = window.gbLocalizeChatError(data);
    }
    if (data.is_complete && t.sessionId && window.GBTabs) {
      setTimeout(function () {
        if (MC.syncTabTitles) MC.syncTabTitles(true);
      }, 2000);
    }
    if (data.is_complete) {
      if (window.GBTurn) {
        GBTurn.complete(data, { tabId: t.id, pane: t.pane });
      }
      var indicator = t.pane && t.pane.querySelector && t.pane.querySelector("#thinking-indicator");
      if (indicator) indicator.remove();
      if (typeof window.clearChatPending === "function") window.clearChatPending(t.id);
      if (t.streamingEl && t.streamingEl.nodeType) {
        t.streamingEl.remove();
      }
      t.streamingEl = null;
      t.streamingContent = "";
      if (data.content && data.content.trim()) {
        var previous = t.scrollback[t.scrollback.length - 1];
        var duplicate = previous &&
          previous.sender === "bot" &&
          previous.content === data.content &&
          Date.now() - (previous.at || 0) < 4000;
        if (!duplicate) {
          MC.appendToContainer(t.pane, "bot", data.content);
          pushScrollback(t, "bot", data.content);
        }
      }
      var tabSugg = t.pane && t.pane.querySelector
        ? t.pane.querySelector(".suggestions-container")
        : null;
      if (tabSugg && data.suggestions && Array.isArray(data.suggestions) &&
          typeof renderSuggestions === "function") {
        if (data.suggestions.length) renderSuggestions(data.suggestions, tabSugg);
        else if (!String(data.content || "").trim() &&
            typeof renderNoSuggestions === "function") {
          renderNoSuggestions(tabSugg);
        }
      }
      if (data.switchers && Array.isArray(data.switchers) &&
          data.switchers.length && typeof renderBotSwitchers === "function") {
        renderBotSwitchers(data.switchers, t.id);
      }
      bumpUnread(t);
      MC.schedulePersist();
    } else if ((data.content && data.content.trim()) || data.reasoning) {
      if (window.GBTurn) GBTurn.visible({ tabId: t.id, pane: t.pane });
      t.streamingContent = (t.streamingContent || "") + (data.content || "");
      var mountedMsgs = MC.q("messages");
      var paneMsgs = t.pane ? t.pane.querySelector(".chat-pane-messages") : null;
      var activeMounted = t.id === MC.activeId && !!mountedMsgs && !!paneMsgs && mountedMsgs === paneMsgs;
      if (activeMounted) {
        if (!t.streamingEl || !t.streamingEl.nodeType || !t.streamingEl.parentNode) {
          var div = document.createElement("div");
          div.className = "message bot";
          div.innerHTML = '<div class="message-content bot-message"></div>';
          paneMsgs.appendChild(div);
          t.streamingEl = div;
        }
        if (t.streamingEl && t.streamingEl.nodeType) {
          var body = t.streamingEl.querySelector(".message-content");
          if (body) body.textContent = t.streamingContent;
          paneMsgs.scrollTop = paneMsgs.scrollHeight;
        }
      } else if (t.pane && paneMsgs) {
        if (!t.streamingEl || !t.streamingEl.nodeType || !t.streamingEl.parentNode) {
          var bgDiv = document.createElement("div");
          bgDiv.className = "message bot";
          bgDiv.innerHTML = '<div class="message-content bot-message"></div>';
          paneMsgs.appendChild(bgDiv);
          t.streamingEl = bgDiv;
        }
        var bgBody = t.streamingEl.querySelector(".message-content");
        if (bgBody) bgBody.textContent = t.streamingContent;
      } else {
        t.streamingEl = t.streamingEl || { placeholder: true };
      }
    }
  }

  function pushScrollback(t, sender, content) {
    t.scrollback.push({ sender: sender, content: content, at: Date.now() });
    if (t.scrollback.length > 100) t.scrollback.shift();
  }

  function bumpUnread(t) {
    t.unread = (t.unread || 0) + 1;
    GBTabs.unread[t.id] = true;
    if (typeof GBTabs.renderStrip === "function") GBTabs.renderStrip();
  }

  MC.connectTab = connectTab;
  MC.replayHistory = replayHistory;
  MC.pushScrollback = pushScrollback;
})();
