"use strict";

/*
 * #3707 — Chat response-options popup.
 *
 * One named, nonmodal popover groups Model and destination, Response settings,
 * Usage and the secondary tools. It is registered with GBKeyboard while open,
 * so Escape dismisses only this surface and returns focus to the trigger.
 * On a handset it becomes a modal sheet with a scrim and Tab containment.
 * Opening never changes a capability; each control writes only its own value.
 */
(function () {
  var P = window.GBChatControlsCore;
  if (!P) return;
  var t = P.t;
  var observer = null;
  var scrim = null;

  function ensureTitle(panel) {
    var title = panel.querySelector(".chat-controls-title");
    if (!title) {
      title = document.createElement("div");
      title.className = "chat-controls-title";
      panel.insertBefore(title, panel.firstChild || null);
    }
    if (!title.id) title.id = "chatControlsTitle";
    P.localize(title, "chat-controls-title", "Chat controls");
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-labelledby", title.id);
    if (!panel.getAttribute("aria-label")) {
      panel.setAttribute("aria-label", t("chat-controls-title", "Chat controls"));
    }
    return title;
  }

  function ensureSection(panel, id, key, fallback) {
    var section = panel.querySelector("#" + id);
    if (!section) {
      section = document.createElement("section");
      section.id = id;
      section.className = "chat-controls-section";
      panel.appendChild(section);
    }
    var heading = section.querySelector(".chat-controls-section-title");
    if (!heading) {
      heading = document.createElement("div");
      heading.className = "chat-controls-section-title";
      section.insertBefore(heading, section.firstChild || null);
    }
    P.localize(heading, key, fallback);
    return section;
  }

  function ensureModelSection(panel) {
    var section = ensureSection(panel, "ccModelDestination", "chat-controls-model-section", "Model and destination");
    var row = section.querySelector(".chat-controls-model");
    if (!row) {
      row = document.createElement("div");
      row.className = "chat-controls-model";
      row.innerHTML = '<span class="chat-controls-model-summary" id="cc-model-summary"></span>' +
        '<button type="button" class="chat-controls-model-change" id="cc-model-change"></button>';
      section.appendChild(row);
    }
    P.localize(row.querySelector("#cc-model-change"), "chat-controls-model-change", "Change model");
    var summary = row.querySelector("#cc-model-summary");
    if (summary) summary.setAttribute("role", "status");
    return section;
  }

  function ensureOptions(panel, response) {
    var options = panel.querySelector("#composerResponseOptions");
    if (!options) {
      options = document.createElement("div");
      options.className = "chat-controls-options";
      options.id = "composerResponseOptions";
      options.innerHTML =
        '<label class="chat-controls-row"><input type="checkbox" id="cc-web"> ' +
        '<span data-cc-i18n="chat-controls-web-label" data-cc-i18n-fallback="Web">Web</span>' +
        '<small data-cc-i18n="chat-controls-web-hint" data-cc-i18n-fallback="Use web/search for current info">Use web/search for current info</small></label>' +
        '<label class="chat-controls-row"><input type="checkbox" id="cc-agent"> ' +
        '<span data-cc-i18n="chat-controls-agent-label" data-cc-i18n-fallback="Agent (VM)">Agent (VM)</span>' +
        '<small data-cc-i18n="chat-controls-agent-hint" data-cc-i18n-fallback="Allow workspace/VM execution">Allow workspace/VM execution</small></label>' +
        '<label class="chat-controls-row"><input type="checkbox" id="cc-app"> ' +
        '<span data-cc-i18n="chat-controls-live-label" data-cc-i18n-fallback="Live generation">Live generation</span>' +
        '<small data-cc-i18n="chat-controls-live-hint" data-cc-i18n-fallback="Generate in apps (docs/canvas) via UI hints">Generate in apps (docs/canvas) via UI hints</small></label>' +
        '<label class="chat-controls-row chat-controls-col">' +
        '<span data-cc-i18n="chat-controls-media-label" data-cc-i18n-fallback="Media type">Media type</span>' +
        '<small data-cc-i18n="chat-controls-media-hint" data-cc-i18n-fallback="Desired output/artifact">Desired output/artifact</small>' +
        '<select id="cc-media"></select></label>';
    }
    if (options.parentNode !== response) response.appendChild(options);
    var sel = options.querySelector("#cc-media");
    if (sel && sel.querySelectorAll("option").length === 0) {
      P.MEDIA_TYPES.forEach(function (mt) {
        var opt = document.createElement("option");
        opt.value = mt[0];
        opt.textContent = mt[1];
        sel.appendChild(opt);
      });
    }
    P.refreshLocalized(options);
    return options;
  }

  function ensureStructure(panel) {
    ensureTitle(panel);
    var model = ensureModelSection(panel);
    var response = ensureSection(panel, "ccResponseSettings", "chat-controls-response-section", "Response settings");
    var usage = ensureSection(panel, "ccUsageSettings", "chat-controls-usage-section", "Usage and speed");
    var tools = ensureSection(panel, "ccMoreTools", "chat-controls-tools-section", "More tools");
    ensureOptions(panel, response);
    var more = panel.querySelector("#composerMoreActions");
    if (more && more.parentNode !== tools) tools.appendChild(more);
    var desired = ["ccModelDestination", "ccResponseSettings", "ccUsageSettings", "ccMoreTools"];
    var current = Array.prototype.map.call(panel.children, function (child) { return child.id; })
      .filter(function (id) { return desired.indexOf(id) >= 0; });
    var ordered = desired.every(function (id, index) { return current[index] === id; });
    if (!ordered) {
      desired.forEach(function (id) {
        var node = panel.querySelector("#" + id);
        if (node) panel.appendChild(node);
      });
    }
    if (!scrim) {
      scrim = document.createElement("div");
      scrim.id = "chatControlsScrim";
      scrim.className = "chat-controls-scrim";
      scrim.hidden = true;
      scrim.setAttribute("aria-hidden", "true");
      var host = panel.parentNode || document.body;
      if (host) host.appendChild(scrim);
    }
    placeMeta(panel);
    return { model: model, response: response, usage: usage, tools: tools };
  }

  /* The meta strip (usage gauge + Fast) is created by 13_usage.js and
     chat-composer-actions.js appends it to the panel with a subtree observer.
     Nesting it inside the Usage section would make the two observers move the
     node back and forth forever; keep it a direct child, right after the
     Usage heading and before More tools. */
  function placeMeta(panel) {
    var meta = document.getElementById("gbParityComposerMeta");
    var usage = panel.querySelector("#ccUsageSettings");
    var tools = panel.querySelector("#ccMoreTools");
    if (!meta || !usage) return;
    if (meta.parentNode !== panel) panel.insertBefore(meta, tools || null);
    else if (tools && meta.nextElementSibling !== tools) panel.insertBefore(meta, tools);
    meta.classList.add("composer-more-meta");
  }

  function modelInfo() {
    try {
      var engine = window.GBChatAssistantParity && window.GBChatAssistantParity.engine;
      if (engine && typeof engine.current === "function") {
        var target = engine.current();
        if (target && target.label) {
          var where = typeof engine.destinationText === "function" ? engine.destinationText(target) : "";
          return { label: String(target.label), where: where || "" };
        }
      }
    } catch (e) { /* fall back to the visible model dock */ }
    var dockLabel = document.querySelector(".gb-parity-model-btn-label");
    var label = dockLabel ? String(dockLabel.textContent || "").trim() : "";
    return { label: label, where: "" };
  }

  function renderModel(panel) {
    var summary = panel.querySelector("#cc-model-summary");
    var change = panel.querySelector("#cc-model-change");
    if (!summary) return;
    var info = modelInfo();
    var text = info.label ? info.label + (info.where ? " \u00B7 " + info.where : "") :
      t("chat-controls-model-unknown", "Model not loaded");
    summary.textContent = text;
    summary.title = text;
    if (change) change.setAttribute("aria-label", t("chat-controls-model-change", "Change model") + ": " + text);
  }

  function fastOn() {
    return !!document.querySelector('.gb-parity-fast-toggle[aria-pressed="true"]');
  }

  function triggerSummary(s) {
    var parts = [];
    if (s.web) parts.push(t("chat-controls-summary-web", "Web"));
    if (s.agent) parts.push(t("chat-controls-summary-agent", "Agent"));
    if (s.appAutomation) parts.push(t("chat-controls-summary-live", "Live"));
    if (fastOn()) parts.push(t("chat-controls-summary-fast", "Fast"));
    return parts.join(" \u00B7 ");
  }

  function ensureTriggerParts(btn) {
    var label = btn.querySelector(".chat-controls-label");
    if (!label) {
      label = document.createElement("span");
      label.className = "chat-controls-label";
      var icon = btn.querySelector("svg");
      if (icon && icon.nextSibling) btn.insertBefore(label, icon.nextSibling);
      else btn.appendChild(label);
    }
    P.localize(label, "chat-controls-options", "Options");
    var summary = btn.querySelector(".chat-controls-summary");
    if (!summary) {
      summary = document.createElement("span");
      summary.className = "chat-controls-summary";
      btn.appendChild(summary);
    }
    return summary;
  }

  function render() {
    var panel = document.getElementById("chatControlsPanel");
    var btn = document.getElementById("chatControlsBtn");
    var s = P.getState();
    if (btn) {
      var summary = ensureTriggerParts(btn);
      var active = triggerSummary(s);
      summary.textContent = active;
      summary.hidden = !active;
      btn.title = t("chat-controls-title", "Chat controls") + ": " + (active || t("chat-controls-options", "Options"));
      btn.setAttribute("aria-label", t("chat-controls-title", "Chat controls") + " \u2014 " +
        t("chat-controls-options", "Options") + (active ? ": " + active : ""));
      btn.setAttribute("aria-expanded", P.panelOpen(panel) ? "true" : "false");
      btn.setAttribute("aria-controls", panel ? panel.id : "chatControlsPanel");
      btn.classList.toggle("has-agent", !!s.agent);
      var badge = btn.querySelector(".chat-controls-badge");
      if (badge && badge.parentNode) badge.parentNode.removeChild(badge);
    }
    if (!panel) return;
    ensureStructure(panel);
    renderModel(panel);
    var web = panel.querySelector("#cc-web");
    var agent = panel.querySelector("#cc-agent");
    var app = panel.querySelector("#cc-app");
    var media = panel.querySelector("#cc-media");
    if (web) web.checked = s.web;
    if (agent) agent.checked = s.agent;
    if (app) {
      app.checked = s.appAutomation;
      app.disabled = !s.agent;
      var row = app.closest ? app.closest(".chat-controls-row") : null;
      var hint = row ? row.querySelector("small") : null;
      if (hint) P.localize(hint, s.agent ? "chat-controls-live-hint" : "chat-controls-live-blocked", s.agent
        ? "Generate in apps (docs/canvas) via UI hints"
        : "Requires Agent (VM) \u2014 disabled while the VM is off");
      if (row) row.style.opacity = s.agent ? "" : "0.55";
    }
    if (media) media.value = s.mediaType;
  }

  function setSheet(panel, open) {
    var small = open && P.isSheet();
    if (panel) {
      panel.classList.toggle("is-sheet", small);
      if (small) panel.setAttribute("aria-modal", "true");
      else panel.removeAttribute("aria-modal");
    }
    if (scrim) scrim.hidden = !small;
  }

  function register(panel, on) {
    var keyboard = window.GBKeyboard;
    if (!keyboard) return;
    if (on && typeof keyboard.registerOverlay === "function") keyboard.registerOverlay(panel);
    if (!on && typeof keyboard.unregisterOverlay === "function") keyboard.unregisterOverlay(panel);
  }

  function closePanel(returnFocus) {
    var panel = document.getElementById("chatControlsPanel");
    var btn = document.getElementById("chatControlsBtn");
    if (!panel) return;
    panel.hidden = true;
    setSheet(panel, false);
    register(panel, false);
    if (btn) btn.setAttribute("aria-expanded", "false");
    if (returnFocus && btn) btn.focus({ preventScroll: true });
  }

  function openPanel(fromKeyboard) {
    var panel = document.getElementById("chatControlsPanel");
    var btn = document.getElementById("chatControlsBtn");
    if (!panel || P.panelOpen(panel)) return;
    ensureStructure(panel);
    render();
    panel.hidden = false;
    if (btn) btn.setAttribute("aria-expanded", "true");
    register(panel, true);
    setSheet(panel, true);
    if (fromKeyboard || P.isSheet()) P.focusCurrent(panel);
  }

  function togglePanel(fromKeyboard) {
    var panel = document.getElementById("chatControlsPanel");
    if (!panel) return;
    if (P.panelOpen(panel)) closePanel(true);
    else openPanel(fromKeyboard);
  }

  function ownsFocus(panel, btn, target) {
    if (!panel || !P.panelOpen(panel)) return false;
    if (target && (panel.contains(target) || btn === target || (btn && btn.contains(target)))) return true;
    var active = document.activeElement;
    return !!active && (panel.contains(active) || btn === active || (btn && btn.contains(active)));
  }

  function onDocumentClick(e) {
    var panel = document.getElementById("chatControlsPanel");
    var btn = document.getElementById("chatControlsBtn");
    if (!P.panelOpen(panel)) return;
    if (panel.contains(e.target) || (btn && btn.contains(e.target))) return;
    if (P.nestedOverlay(e.target)) return;
    closePanel(false);
  }

  function onDocumentKey(e) {
    var panel = document.getElementById("chatControlsPanel");
    var btn = document.getElementById("chatControlsBtn");
    if (!P.panelOpen(panel)) return;
    if (e.key === "Escape" || e.keyCode === 27) {
      if (!ownsFocus(panel, btn, e.target)) return;
      e.preventDefault();
      e.stopPropagation();
      closePanel(true);
      return;
    }
    if (e.key !== "Tab" || !P.isSheet()) return;
    var items = P.focusable(panel);
    if (!items.length) return;
    var at = items.indexOf(document.activeElement);
    if (e.shiftKey && at <= 0) {
      e.preventDefault();
      items[items.length - 1].focus({ preventScroll: true });
    } else if (!e.shiftKey && (at < 0 || at === items.length - 1)) {
      e.preventDefault();
      items[0].focus({ preventScroll: true });
    }
  }

  function onPanelKey(event) {
    if (event.key !== "Enter" && event.keyCode !== 13) return;
    var target = event.target;
    var tag = String(target && target.tagName || "").toUpperCase();
    if (tag === "BUTTON" || tag === "A" || tag === "SELECT" || tag === "TEXTAREA") return;
    event.preventDefault();
  }

  function wirePreferences(panel) {
    var web = panel.querySelector("#cc-web");
    var agent = panel.querySelector("#cc-agent");
    var app = panel.querySelector("#cc-app");
    var media = panel.querySelector("#cc-media");
    if (web && !web.dataset.ccBound) {
      web.dataset.ccBound = "1";
      web.addEventListener("change", function () { P.setState({ web: !!web.checked }); });
    }
    if (agent && !agent.dataset.ccBound) {
      agent.dataset.ccBound = "1";
      agent.addEventListener("change", function () { P.setState({ agent: !!agent.checked }); });
    }
    if (app && !app.dataset.ccBound) {
      app.dataset.ccBound = "1";
      app.addEventListener("change", function () {
        if (!P.getState().agent) {
          app.checked = false;
          return;
        }
        P.setState({ appAutomation: !!app.checked });
      });
    }
    if (media && !media.dataset.ccBound) {
      media.dataset.ccBound = "1";
      media.addEventListener("change", function () { P.setState({ mediaType: media.value || "auto" }); });
    }
  }

  function wireModelChange(panel) {
    var change = panel.querySelector("#cc-model-change");
    if (!change || change.dataset.ccBound) return;
    change.dataset.ccBound = "1";
    change.addEventListener("click", function () {
      var picker = document.querySelector(".gb-parity-model-btn") || document.getElementById("modelPicker");
      closePanel(false);
      if (!picker) return;
      if (typeof picker.focus === "function") picker.focus({ preventScroll: true });
      if (picker.tagName === "BUTTON" && typeof picker.click === "function") picker.click();
    });
  }

  function bind() {
    var form = document.getElementById("chatForm");
    var btn = document.getElementById("chatControlsBtn");
    if (!form || !btn || btn.dataset.ccBound) return;
    btn.dataset.ccBound = "1";
    var panel = document.getElementById("chatControlsPanel");
    if (!panel) {
      panel = document.createElement("div");
      panel.id = "chatControlsPanel";
      panel.className = "chat-controls-panel";
      var host = form.parentElement || form;
      host.style.position = host.style.position || "relative";
      host.appendChild(panel);
    }
    panel.style.display = "";
    panel.hidden = true;
    btn.setAttribute("aria-expanded", "false");
    ensureStructure(panel);
    wirePreferences(panel);
    wireModelChange(panel);

    btn.addEventListener("click", function (event) {
      event.preventDefault();
      event.stopPropagation();
      togglePanel(event.detail === 0);
    });
    document.addEventListener("click", onDocumentClick);
    document.addEventListener("keydown", onDocumentKey);
    panel.addEventListener("keydown", onPanelKey);

    window.addEventListener("gb-web-search-changed", function () {
      if (window.ChatWebSearch) P.setState({ web: !!window.ChatWebSearch.isEnabled() });
    });
    window.addEventListener("localeChanged", function () {
      P.refreshLocalized(panel);
      ensureStructure(panel);
      render();
    });
    window.addEventListener("gb-chat-session-changed", function () { P.reload(); });
    window.addEventListener("gb-chat-ready", function () { P.reload(); });
    window.addEventListener("resize", function () {
      if (P.panelOpen(panel)) setSheet(panel, true);
    });

    if (typeof MutationObserver === "function") {
      observer = new MutationObserver(function () { placeMeta(panel); });
      observer.observe(panel, { childList: true, subtree: false });
    }
    render();
  }

  window.GBChatControlsPanel = {
    render: render,
    isOpen: function () { return P.panelOpen(document.getElementById("chatControlsPanel")); },
    close: closePanel,
  };

  window.addEventListener("gb-chat-ready", bind);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bind);
  } else {
    bind();
  }
})();
