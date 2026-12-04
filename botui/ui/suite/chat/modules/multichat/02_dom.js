"use strict";


(function () {
  var MC = window.GBMultiChat;

  function makePane() {
    var pane = document.createElement("div");
    pane.className = "chat-pane";
    pane.style.cssText =
      "display:flex;flex-direction:column;flex:1;min-height:0;overflow:hidden;";
    var msgs = document.createElement("section");
    msgs.className = "chat-pane-messages";
    msgs.setAttribute("role", "log");
    msgs.setAttribute("aria-live", "polite");
    msgs.setAttribute("data-chat-messages", "pane");
    msgs.style.cssText = window.getComputedStyle(MC.q("messages") || pane).cssText;
    msgs.style.cssText =
      "flex:1;overflow-y:auto;overflow-x:hidden;padding:16px;display:flex;" +
      "flex-direction:column;gap:16px;scrollbar-width:thin;justify-content:flex-start;align-items:stretch;";
    var sugg = document.createElement("div");
    sugg.className = "suggestions-container";
    sugg.style.cssText = "display:flex;flex-wrap:wrap;gap:8px;";
    var switchers = document.createElement("div");
    switchers.className = "switchers-container";
    switchers.style.cssText = "display:none;";
    var switchersLabel = document.createElement("div");
    switchersLabel.className = "switchers-label";
    switchersLabel.textContent = gbT("chat-format-label", "Format:");
    var switcherChips = document.createElement("div");
    switcherChips.className = "switchers-chips";
    switchers.appendChild(switchersLabel);
    switchers.appendChild(switcherChips);
    pane.appendChild(msgs);
    pane.appendChild(sugg);
    pane.appendChild(switchers);
    return pane;
  }

  function appendToContainer(container, sender, content, msgId) {
    if (!container) return null;
    var msgs = container.__msgs || container.querySelector(".chat-pane-messages");
    if (!msgs) return null;
    var consentReq = null;
    if (sender !== "user" && typeof window.GBConsentExtract === "function") {
      consentReq = window.GBConsentExtract(content);
    }
    var displayContent = consentReq && typeof window.GBConsentStrip === "function"
      ? window.GBConsentStrip(content)
      : content;
    var div = document.createElement("div");
    div.className = "message " + (sender === "user" ? "user" : "bot");
    if (msgId) div.id = msgId;
    var inner = document.createElement("div");
    inner.className =
      "message-content " + (sender === "user" ? "user-message" : "bot-message");
    if (sender === "user") {
      var processed = typeof renderMentionInMessage === "function"
        ? renderMentionInMessage(MC.esc(content))
        : MC.esc(content);
      inner.innerHTML = '<div class="gb-message-text">' + processed + "</div>";
    } else if (typeof marked !== "undefined" && marked.parse) {
      try {
        if (!window.GBSanitize || typeof window.GBSanitize.html !== "function") {
          inner.textContent = displayContent;
        } else {
          var parsed = window.GBSanitize.html(marked.parse(displayContent || ""));
          if (typeof renderVmFileLinks === "function") {
            parsed = renderVmFileLinks(parsed);
          }
          if (typeof renderDeepLinks === "function") {
            parsed = renderDeepLinks(parsed);
          }
          inner.innerHTML = parsed;
        }
      } catch (e) {
        inner.textContent = displayContent;
      }
    } else {
      inner.textContent = displayContent;
    }
    div.appendChild(inner);
    if (consentReq && typeof window.GBBuildConsentCard === "function") {
      inner.appendChild(window.GBBuildConsentCard(consentReq));
    }
    if (sender === "user" && typeof collapseUserMessageIfNeeded === "function") {
      collapseUserMessageIfNeeded(div, content);
    }
    if (!msgId || String(msgId).indexOf("streaming-") !== 0) {
      if (typeof attachMessageTimestamp === "function") {
        attachMessageTimestamp(div, Date.now());
      }
    }
    if (sender !== "user" && displayContent && displayContent.trim()) {
      if (typeof createCopyButton === "function") div.appendChild(createCopyButton(displayContent));
      if (typeof createSpeakButton === "function") div.appendChild(createSpeakButton(displayContent));
    }
    msgs.appendChild(div);
    if (typeof mergeWorkspaceOutput === "function") mergeWorkspaceOutput(div);
    if (sender !== "user" && typeof polishOutputBlocks === "function") {
      polishOutputBlocks(inner);
    }
    msgs.scrollTop = msgs.scrollHeight;
    if (sender !== "user") {
      if (typeof hydrateVmAttachments === "function") {
        hydrateVmAttachments(div);
      } else {
        var cards = div.querySelectorAll(".gb-attachment");
        for (var ci = 0; ci < cards.length; ci++) {
          if (typeof vmBindAttachment === "function") vmBindAttachment(cards[ci]);
        }
      }
      setTimeout(function () {
        if (!div.isConnected || typeof hydrateVmAttachments !== "function") return;
        hydrateVmAttachments(div);
      }, 500);
    }
    return div;
  }

  MC.makePane = makePane;
  MC.appendToContainer = appendToContainer;
})();
