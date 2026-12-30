/*
 * Accessible sidebar/selection UI for Docs, Sheets and Slides (#4798).
 * Dynamic content is always written with textContent; nothing is logged.
 */
(function (global) {
  "use strict";

  var LANGUAGES = [
    "English", "Portuguese", "Spanish", "French", "German",
    "Italian", "Japanese", "Korean", "Russian", "Chinese"
  ];

  function tr(state, key, params) {
    var i18n = global.GBOfficeI18n;
    return i18n ? i18n.t(state.locale, key, params) : key;
  }

  function make(tag, attrs, text) {
    var node = document.createElement(tag);
    if (attrs) {
      Object.keys(attrs).forEach(function (name) {
        if (name === "className") node.className = attrs[name];
        else if (name === "text") node.textContent = attrs[name];
        else node.setAttribute(name, attrs[name]);
      });
    }
    if (text != null) node.textContent = text;
    return node;
  }

  function create(hooks) {
    var callbacks = hooks || {};
    var state = {
      app: "docs",
      locale: "en",
      language: "English",
      enabled: true,
      busy: false,
      open: false,
      actions: [],
      lastAction: null,
      hasResult: false,
      canApply: false
    };
    var root = null;
    var panel = null;
    var launcher = null;
    var chip = null;
    var actionHost = null;
    var statusNode = null;
    var resultSection = null;
    var resultText = null;
    var hintNode = null;
    var applyButton = null;
    var copyButton = null;
    var titleNode = null;
    var appBadge = null;
    var privacyNode = null;
    var languageLabel = null;
    var languageSelect = null;
    var closeButton = null;
    var resultTitle = null;
    var launcherLabel = null;
    var schemeMedia = null;

    function t(key, params) { return tr(state, key, params); }

    function syncScheme() {
      if (!root) return;
      var dark = Boolean(schemeMedia && schemeMedia.matches);
      root.setAttribute("data-gb-office-scheme", dark ? "dark" : "light");
    }

    function watchScheme() {
      var scope = typeof global.matchMedia === "function"
        ? global : (global.window || null);
      if (!scope || typeof scope.matchMedia !== "function") return;
      try {
        schemeMedia = scope.matchMedia("(prefers-color-scheme: dark)");
      } catch (error) {
        schemeMedia = null;
      }
      if (schemeMedia && typeof schemeMedia.addEventListener === "function") {
        schemeMedia.addEventListener("change", syncScheme);
      }
    }

    function build() {
      if (document.getElementById("gb-office-root")) {
        root = document.getElementById("gb-office-root");
        syncScheme();
        return;
      }
      root = make("div", { id: "gb-office-root", className: "gb-office-root" });
      syncScheme();

      launcher = make("button", {
        id: "gb-office-launcher",
        className: "gb-office-launcher",
        type: "button",
        "aria-expanded": "false",
        "aria-controls": "gb-office-panel"
      });
      var logo = make("img", {
        src: chrome.runtime.getURL("icons/icon48.png"),
        alt: "",
        "aria-hidden": "true"
      });
      launcherLabel = make("span", { className: "gb-office-launcher-label" });
      launcher.appendChild(logo);
      launcher.appendChild(launcherLabel);
      launcher.addEventListener("click", function () {
        if (callbacks.onToggle) callbacks.onToggle();
      });

      panel = make("aside", {
        id: "gb-office-panel",
        className: "gb-office-panel",
        role: "complementary",
        "aria-label": "General Bots",
        hidden: "hidden"
      });

      var header = make("div", { className: "gb-office-header" });
      titleNode = make("strong", { className: "gb-office-title" });
      appBadge = make("span", { className: "gb-office-badge" });
      closeButton = make("button", {
        className: "gb-office-close",
        type: "button"
      });
      closeButton.addEventListener("click", function () {
        if (callbacks.onClose) callbacks.onClose();
      });
      header.appendChild(titleNode);
      header.appendChild(appBadge);
      header.appendChild(closeButton);

      var body = make("div", { className: "gb-office-body" });
      privacyNode = make("p", { className: "gb-office-privacy" });
      body.appendChild(privacyNode);

      var languageRow = make("div", { className: "gb-office-language" });
      languageLabel = make("label", {
        className: "gb-office-label",
        for: "gb-office-language-select"
      });
      languageSelect = make("select", {
        id: "gb-office-language-select",
        className: "gb-office-select"
      });
      LANGUAGES.forEach(function (language) {
        var option = make("option", { value: language }, language);
        languageSelect.appendChild(option);
      });
      languageSelect.addEventListener("change", function () {
        state.language = languageSelect.value;
        if (callbacks.onLanguage) callbacks.onLanguage(state.language);
      });
      languageRow.appendChild(languageLabel);
      languageRow.appendChild(languageSelect);
      body.appendChild(languageRow);

      actionHost = make("div", {
        className: "gb-office-actions",
        role: "group"
      });
      body.appendChild(actionHost);

      resultSection = make("section", { className: "gb-office-result" });
      resultSection.hidden = true;
      resultTitle = make("h3", { className: "gb-office-result-title" });
      resultText = make("div", {
        className: "gb-office-result-text",
        tabindex: "0",
        role: "region",
        "aria-label": t("office-result-title")
      });
      hintNode = make("p", { className: "gb-office-hint" });
      var resultActions = make("div", { className: "gb-office-result-actions" });
      applyButton = make("button", {
        className: "gb-office-btn gb-office-btn-primary",
        type: "button"
      });
      applyButton.addEventListener("click", function () {
        if (callbacks.onApply) callbacks.onApply();
      });
      copyButton = make("button", {
        className: "gb-office-btn gb-office-btn-secondary",
        type: "button"
      });
      copyButton.addEventListener("click", function () {
        if (callbacks.onCopy) callbacks.onCopy();
      });
      resultActions.appendChild(applyButton);
      resultActions.appendChild(copyButton);
      resultSection.appendChild(resultTitle);
      resultSection.appendChild(resultText);
      resultSection.appendChild(hintNode);
      resultSection.appendChild(resultActions);
      body.appendChild(resultSection);

      statusNode = make("div", {
        className: "gb-office-status",
        role: "status",
        "aria-live": "polite"
      });
      body.appendChild(statusNode);

      panel.appendChild(header);
      panel.appendChild(body);
      root.appendChild(panel);

      chip = make("button", {
        id: "gb-office-selection-chip",
        className: "gb-office-chip",
        type: "button",
        hidden: "hidden"
      });
      chip.addEventListener("click", function () {
        if (callbacks.onOpenFromSelection) callbacks.onOpenFromSelection();
      });
      root.appendChild(chip);
      root.appendChild(launcher);

      (document.body || document.documentElement).appendChild(root);
      document.addEventListener("keydown", onKeydown);
    }

    function onKeydown(event) {
      if (event.key === "Escape" && state.open) {
        event.preventDefault();
        if (callbacks.onClose) callbacks.onClose();
      } else if (event.altKey && event.shiftKey && (event.key === "G" || event.key === "g")) {
        event.preventDefault();
        if (callbacks.onToggle) callbacks.onToggle();
      }
    }

    function applyLocale() {
      if (!panel) return;
      document.getElementById("gb-office-panel").setAttribute("aria-label", t("office-title"));
      launcherLabel.textContent = t("office-launcher");
      launcher.setAttribute("aria-label", t("office-launcher"));
      launcher.setAttribute("title", t("office-launcher"));
      closeButton.textContent = "×";
      closeButton.setAttribute("aria-label", t("office-close"));
      closeButton.setAttribute("title", t("office-close"));
      titleNode.textContent = t("office-title");
      appBadge.textContent = t("office-app-" + state.app);
      privacyNode.textContent = t("office-privacy");
      languageLabel.textContent = t("office-label-language");
      resultTitle.textContent = t("office-result-title");
      applyButton.textContent = t("office-apply");
      copyButton.textContent = t("office-copy");
      hintNode.textContent = t("office-readonly-hint");
      chip.textContent = t("office-launcher");
      renderActions();
      if (!state.hasResult && !statusNode.dataset.key) {
        statusNode.textContent = t("office-status-idle");
      }
    }

    function renderActions() {
      if (!actionHost) return;
      actionHost.textContent = "";
      var core = global.GBOffice;
      var list = core ? core.actionsFor(state.app) : [];
      state.actions = list;
      list.forEach(function (actionId) {
        var button = make("button", {
          className: "gb-office-action",
          type: "button",
          "data-office-action": actionId
        }, t("office-action-" + actionId.replace(/[A-Z]/g, function (c) {
          return "-" + c.toLowerCase();
        })));
        button.disabled = state.busy || !state.enabled;
        button.addEventListener("mousedown", function (event) {
          if (event && typeof event.preventDefault === "function") event.preventDefault();
        });
        button.addEventListener("click", function () {
          if (callbacks.onAction) callbacks.onAction(actionId);
        });
        actionHost.appendChild(button);
      });
      languageSelect.disabled = state.busy || !state.enabled;
      languageSelect.value = state.language;
    }

    function setBusy(busy) {
      state.busy = Boolean(busy);
      renderActions();
      if (applyButton) applyButton.disabled = state.busy;
      if (copyButton) copyButton.disabled = state.busy;
      if (languageSelect) languageSelect.disabled = state.busy || !state.enabled;
    }

    function setStatus(key, kind, params) {
      if (!statusNode) return;
      statusNode.dataset.key = key || "";
      statusNode.dataset.kind = kind || "info";
      statusNode.textContent = key ? t(key, params) : "";
    }

    function setApp(app) {
      state.app = app;
      if (appBadge) appBadge.textContent = t("office-app-" + app);
      renderActions();
    }

    function configure(settings) {
      var next = settings || {};
      state.locale = (global.GBOfficeI18n && next.locale)
        ? global.GBOfficeI18n.resolveLocale(next.locale) : state.locale;
      state.language = next.officeTargetLanguage || state.language || "English";
      var appKey = "office" + state.app.charAt(0).toUpperCase() + state.app.slice(1) + "Enabled";
      state.enabled = next.officeAssistantEnabled !== false && next[appKey] !== false;
      if (languageSelect && LANGUAGES.indexOf(state.language) < 0) {
        var custom = make("option", { value: state.language }, state.language);
        languageSelect.appendChild(custom);
      }
      applyLocale();
      if (!state.enabled) {
        hideChip();
        if (state.open) {
          state.open = false;
          panel.hidden = true;
          launcher.setAttribute("aria-expanded", "false");
        }
      }
      renderActions();
    }

    function openPanel() {
      if (!panel || !state.enabled) return;
      state.open = true;
      panel.hidden = false;
      launcher.setAttribute("aria-expanded", "true");
      hideChip();
      if (!state.hasResult && !statusNode.dataset.key) setStatus("office-status-idle", "info");
      var first = actionHost.querySelector("button");
      if (first && typeof first.focus === "function") first.focus();
    }

    function closePanel() {
      if (!panel) return;
      state.open = false;
      panel.hidden = true;
      launcher.setAttribute("aria-expanded", "false");
    }

    function togglePanel() {
      if (state.open) closePanel();
      else openPanel();
    }

    function showChip(rect) {
      if (!chip || !state.enabled || state.open) return;
      chip.hidden = false;
      if (rect) {
        var left = Math.max(8, Math.min((global.innerWidth || 1024) - 170, rect.left));
        var top = Math.max(8, Math.min((global.innerHeight || 768) - 44, rect.bottom + 6));
        chip.style.left = left + "px";
        chip.style.top = top + "px";
      }
    }

    function hideChip() {
      if (chip) chip.hidden = true;
    }

    function clearResult() {
      state.hasResult = false;
      state.canApply = false;
      state.lastAction = null;
      if (resultSection) resultSection.hidden = true;
      if (resultText) resultText.textContent = "";
      if (applyButton) applyButton.hidden = false;
      if (hintNode) hintNode.hidden = true;
    }

    function showResult(options) {
      var info = options || {};
      state.hasResult = true;
      state.lastAction = info.actionId || null;
      state.canApply = Boolean(info.canApply);
      resultSection.hidden = false;
      resultText.textContent = String(info.text || "");
      applyButton.hidden = !state.canApply;
      hintNode.hidden = state.canApply || Boolean(info.statusKey);
      resultSection.dataset.action = state.lastAction || "";
      setStatus(
        info.statusKey || "office-status-done",
        info.statusKind || "success"
      );
    }

    function getState() { return state; }
    function setLanguage(language) { state.language = language || "English"; }

    function destroy() {
      document.removeEventListener("keydown", onKeydown);
      if (schemeMedia && typeof schemeMedia.removeEventListener === "function") {
        schemeMedia.removeEventListener("change", syncScheme);
      }
      if (root && root.parentNode) root.parentNode.removeChild(root);
      root = null;
    }

    watchScheme();
    build();
    applyLocale();
    return {
      configure: configure,
      setApp: setApp,
      openPanel: openPanel,
      closePanel: closePanel,
      togglePanel: togglePanel,
      showChip: showChip,
      hideChip: hideChip,
      setBusy: setBusy,
      setStatus: setStatus,
      showResult: showResult,
      clearResult: clearResult,
      getState: getState,
      setLanguage: setLanguage,
      destroy: destroy,
      isOpen: function () { return state.open; }
    };
  }

  global.GBOfficeUI = { create: create, LANGUAGES: LANGUAGES };
})(globalThis);
