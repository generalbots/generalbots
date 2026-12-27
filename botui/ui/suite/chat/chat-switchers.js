"use strict";

function mcSwitcherTab(tabId) {
  var MC = window.GBMultiChat;
  if (!MC || !MC.tabs) return null;
  var id = tabId || MC.activeId;
  var tab = id ? MC.tabs[id] : null;
  return tab && !tab.usesStockDom ? tab : null;
}

function activeSwitcherSet() {
  var tab = mcSwitcherTab(null);
  if (tab) {
    if (!(tab.switchers instanceof Set)) tab.switchers = new Set();
    return tab.switchers;
  }
  if (!(ChatState.activeSwitchers instanceof Set)) {
    ChatState.activeSwitchers = new Set();
  }
  return ChatState.activeSwitchers;
}

function activeSwitcherIds() {
  return Array.from(activeSwitcherSet());
}

function switcherDefinitionsFor(tab) {
  if (tab) {
    if (!Array.isArray(tab.switcherDefinitions)) tab.switcherDefinitions = [];
    return tab.switcherDefinitions;
  }
  if (!Array.isArray(ChatState.switcherDefinitions)) {
    ChatState.switcherDefinitions = [];
  }
  return ChatState.switcherDefinitions;
}

function switcherChipsContainer(tab) {
  if (tab) {
    return tab.pane ? tab.pane.querySelector(".switchers-chips") : null;
  }
  return document.querySelector("footer .switchers-chips") ||
    document.getElementById("switcherChips");
}

function switcherBoxContainer(tab) {
  if (tab) {
    return tab.pane ? tab.pane.querySelector(".switchers-container") : null;
  }
  return document.querySelector("footer .switchers-container") ||
    document.getElementById("switchers");
}

function switcherScopeVisible(tab) {
  if (tab) return true;
  var MC = window.GBMultiChat;
  if (!MC || !MC.tabs || !MC.activeId) return true;
  var active = MC.tabs[MC.activeId];
  return !active || active.usesStockDom;
}

function renderSwitcherChips(tabId) {
  var tab = mcSwitcherTab(tabId);
  var container = switcherChipsContainer(tab);
  if (!container) return;
  var definitions = switcherDefinitionsFor(tab);
  var active = tab ? tab.switchers : ChatState.activeSwitchers;
  if (!(active instanceof Set)) {
    active = new Set();
    if (tab) tab.switchers = active;
    else ChatState.activeSwitchers = active;
  }
  container.innerHTML = definitions.map(function (sw) {
    var isActive = active.has(sw.id);
    var id = escapeHtml(sw.id);
    var icon = escapeHtml(sw.icon || '\u{1F500}');
    var label = escapeHtml(sw.label);
    var color = escapeHtml(sw.color || 'var(--id-fill)');
    return '<div class="switcher-chip' + (isActive ? ' active' : '') + '" ' +
      'data-switch-id="' + id + '" ' +
      'style="--switcher-color: ' + color + '; ' +
      (isActive ? 'color: white; background: ' + color + '; ' : '') + '">' +
      '<span class="switcher-chip-icon">' + icon + '</span>' +
      '<span>' + label + '</span></div>';
  }).join('');
}

function toggleSwitcher(switcherId, tabId) {
  var tab = mcSwitcherTab(tabId);
  var active = tab ? tab.switchers : ChatState.activeSwitchers;
  if (!(active instanceof Set)) {
    active = tab ? (tab.switchers = new Set()) : (ChatState.activeSwitchers = new Set());
  }
  if (active.has(switcherId)) {
    active.delete(switcherId);
  } else {
    active.add(switcherId);
  }
  renderSwitcherChips(tab ? tab.id : (tabId || undefined));

  var input = document.getElementById("messageInput");
  var inputText = input ? input.value.trim() : "";

  if (inputText) {
    window.sendMessage(inputText);
    return;
  }
  var payload = {
    bot_id: (tab && tab.botId) || ChatState.currentBotId,
    user_id: (tab && tab.userId) || ChatState.currentUserId,
    session_id: tab ? tab.sessionId : ChatState.currentSessionId,
    channel: "web",
    content: "",
    message_type: MessageType.SWITCHER_TOGGLE,
    active_switchers: Array.from(active),
    timestamp: new Date().toISOString(),
  };
  if (tab) {
    if (tab.ws && tab.ws === tab.boundSocket && tab.ws.readyState === WebSocket.OPEN &&
        tab.boundOwner === window.GBMultiChat?.socketOwner?.()) {
      try { tab.ws.send(JSON.stringify(payload)); } catch (e) {   }
    }
    return;
  }
  if (ChatState.ws && ChatState.ws.readyState === WebSocket.OPEN) {
    ChatState.ws.send(JSON.stringify(payload));
  }
}

function renderBotSwitchers(switchers, tabId) {
  if (!switchers || switchers.length === 0) return;
  var tab = mcSwitcherTab(tabId);
  var definitions = switcherDefinitionsFor(tab);
  var existingIds = {};
  definitions.forEach(function (sw) { existingIds[sw.id] = true; });
  switchers.forEach(function (sw) {
    if (!existingIds[sw.id]) {
      definitions.push({
        id: sw.id,
        label: sw.label || sw.id,
        icon: sw.icon || SWITCHER_ICONS[sw.id] || "\u{1F500}",
        color: sw.color || "var(--id-fill)",
      });
      existingIds[sw.id] = true;
    }
  });
  var scope = tab ? tab.id : "tab-default";
  renderSwitcherChips(scope);
  var container = switcherBoxContainer(tab);
  if (container && definitions.length > 0 && switcherScopeVisible(tab)) {
    container.style.display = '';
  }
  var chipsContainer = switcherChipsContainer(tab);
  if (chipsContainer && !chipsContainer.dataset.hasClickHandler) {
    chipsContainer.addEventListener("click", function (e) {
      var chip = e.target.closest(".switcher-chip");
      if (chip) {
        var switcherId = chip.getAttribute("data-switch-id");
        if (switcherId) toggleSwitcher(switcherId, scope);
      }
    });
    chipsContainer.dataset.hasClickHandler = "true";
  }
}
