/*
 * #4159 — field wizard adapters.
 *
 * Context menu, clipboard bridge, read-only selection brush and keyboard
 * triggers. All of them call the same wizard + transform bus; none of them
 * forks an action, prompt or i18n key. The chat composer is never eligible.
 */
(function (window, document) {
  "use strict";

  var state = { initialized: false, context: null, brush: null };

  function wizard() { return window.GB.fieldWizard; }

  function t(key, fallback, params) {
    var text = "";
    try {
      text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    text = text && text !== key ? text : fallback;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function make(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function eligible(field) { return !!(wizard() && wizard().isEligible(field)); }

  function fieldValue(field) {
    if (!field) return "";
    return typeof field.value === "string" ? field.value : String(field.textContent || "");
  }

  function fieldId(field) {
    return String((field && (field.id || field.name || (field.getAttribute && field.getAttribute("data-gb-field-id")))) || "field");
  }

  function provenanceFor(field) {
    var provenance = window.GB && window.GB.ai && window.GB.ai.provenance;
    return provenance && provenance.latest ? provenance.latest(fieldId(field)) : null;
  }

  function sendToChat(field, text) {
    var value = String(text == null ? "" : text);
    if (!value.trim()) return false;
    var source = t("field-wizard-context-source", "Source: {app}", {
      app: (field && field.getAttribute && field.getAttribute("data-gb-app")) || "suite",
    });
    var quote = "> " + value.split("\n").join("\n> ") + "\n\n" + source;
    if (window.GBOpen && typeof window.GBOpen.app === "function") {
      window.GBOpen.app("chat", { prompt: quote, source: fieldId(field) }, { focus: true });
      return true;
    }
    if (window.navigator && window.navigator.clipboard && window.navigator.clipboard.writeText) {
      window.navigator.clipboard.writeText(value);
      return true;
    }
    return false;
  }

  function contextItems(field) {
    if (!eligible(field)) return [];
    var items = [
      { id: "improve", key: "field-wizard-context-improve", label: "Improve with GB" },
      { id: "send", key: "field-wizard-context-send", label: "Send to GB…" },
    ];
    if (provenanceFor(field)) {
      items.push({ id: "revert", key: "field-wizard-provenance-revert", label: "Revert AI edit" });
    }
    return items;
  }

  function closeContext() {
    if (state.context && state.context.parentNode) state.context.parentNode.removeChild(state.context);
    state.context = null;
  }

  function showContext(field, x, y) {
    closeContext();
    var menu = make("div", "gb-field-wizard-menu gb-field-wizard-context");
    menu.setAttribute("role", "menu");
    contextItems(field).forEach(function (item) {
      var button = make("button", "gb-field-wizard-action", t(item.key, item.label));
      button.setAttribute("type", "button");
      button.addEventListener("click", function () {
        closeContext();
        if (item.id === "send") {
          sendToChat(field, fieldValue(field));
        } else if (item.id === "revert") {
          var provenance = window.GB.ai.provenance;
          var result = provenance && provenance.revert(provenanceFor(field));
          if (result && result.ok) {
            if (result.text != null) wizard().applyText(field, wizard().fieldScope(field), result.text);
            else if (document.execCommand) document.execCommand("undo");
            if (field.removeAttribute) field.removeAttribute("data-gb-ai-applied");
          }
        } else {
          wizard().setField(field);
          wizard().run("improve");
        }
      });
      menu.appendChild(button);
    });
    menu.style.left = Number(x || 0) + "px";
    menu.style.top = Number(y || 0) + "px";
    (document.body || document.documentElement).appendChild(menu);
    state.context = menu;
    return menu;
  }

  function attachContextMenu() {
    document.addEventListener("contextmenu", function (event) {
      var field = event.target;
      if (!eligible(field)) return;
      if (event.ctrlKey || event.metaKey) {
        if (event.preventDefault) event.preventDefault();
        wizard().open(field);
        return;
      }
      if (event.preventDefault) event.preventDefault();
      showContext(field, event.clientX, event.clientY);
    });
  }

  function pasteBar(field, info) {
    var bridge = wizard();
    if (!bridge) return null;
    var bar = make("div", "gb-field-wizard-paste");
    bar.setAttribute("role", "toolbar");
    bar.setAttribute("aria-label", t("field-wizard-paste-title", "Pasted text"));
    var entries = [
      { id: "keep", key: "field-wizard-paste-keep", label: "Keep formatting" },
      { id: "clean", key: "field-wizard-paste-clean", label: "Clean text" },
      { id: "markdown", key: "field-wizard-paste-markdown", label: "As Markdown" },
    ];
    if (info && info.tabular) entries.push({ id: "table", key: "field-wizard-paste-table", label: "As table" });
    entries.push({ id: "explain", key: "field-wizard-paste-explain", label: "Explain" });
    entries.forEach(function (entry) {
      var button = make("button", "gb-field-wizard-paste-btn", t(entry.key, entry.label));
      button.setAttribute("type", "button");
      button.addEventListener("click", function () {
        if (bar.parentNode) bar.parentNode.removeChild(bar);
        if (entry.id === "keep") return;
        var scope = bridge.setField(field);
        if (entry.id === "explain") {
          var explainScope = bridge.fieldScope(field);
          window.GB.ai.transform({
            text: fieldValue(field), action: "explain", scope: explainScope,
            field: { element: field, app: "suite", semantics: window.GB.ai.semanticsOf(field) },
            locale: field.lang || "en",
          }).then(function (result) {
            if (!result || result.status !== "ok") return;
            var card = make("div", "gb-field-wizard-ghost gb-field-wizard-explain", result.text);
            card.setAttribute("role", "status");
            if (field.parentNode) field.parentNode.appendChild(card);
            if (window.setTimeout) window.setTimeout(function () { if (card.parentNode) card.parentNode.removeChild(card); }, 12000);
          });
          return;
        }
        var value = fieldValue(field);
        var action = entry.id === "clean" ? "fix" : entry.id;
        var text = action === "markdown" ? value.replace(/\r\n/g, "\n") : window.GB.ai.localTransform(action, value, {});
        if (text) bridge.preview(field, scope, { text: text, model: "local", provider: "local" }, action);
      });
      bar.appendChild(button);
    });
    (document.body || document.documentElement).appendChild(bar);
    return bar;
  }

  function attachPaste() {
    document.addEventListener("paste", function (event) {
      if (event.shiftKey) return;
      var field = event.target;
      if (!eligible(field) || !event.clipboardData) return;
      var text = event.clipboardData.getData ? event.clipboardData.getData("text/plain") : "";
      var types = event.clipboardData.types || [];
      var tools = window.GBAiTools;
      var info = tools && tools.classifyPaste ? tools.classifyPaste(text, types) : { offer: false };
      if (!info.offer) return;
      if (window.setTimeout) window.setTimeout(function () { pasteBar(field, info); }, 0);
    });
  }

  function brushActions() {
    return ["summarize", "explain", "task", "email", "issue", "copy-markdown"];
  }

  function hideBrush() {
    if (state.brush && state.brush.parentNode) state.brush.parentNode.removeChild(state.brush);
    state.brush = null;
  }

  function attachBrush() {
    document.addEventListener("selectionchange", function () {
      var selection = window.getSelection && window.getSelection();
      if (!selection || selection.isCollapsed || !String(selection).trim()) { hideBrush(); return; }
      var anchor = selection.anchorNode;
      var element = anchor && (anchor.nodeType === 1 ? anchor : anchor.parentElement);
      if (!element || !element.closest) return;
      if (element.closest('input,textarea,[contenteditable=""],[contenteditable="true"],.gb-composer-inner')) { hideBrush(); return; }
      if (!element.closest("[data-gb-readonly],[data-gb-ai-readonly],.gb-readonly,article[data-readonly]")) return;
      hideBrush();
      var bar = make("div", "gb-field-wizard-brush");
      bar.setAttribute("role", "toolbar");
      brushActions().forEach(function (id) {
        var key = "field-wizard-brush-" + (id === "copy-markdown" ? "copy" : id);
        var fallback = id === "copy-markdown" ? "Copy as Markdown" : id.charAt(0).toUpperCase() + id.slice(1);
        var button = make("button", "gb-field-wizard-brush-btn", t(key, fallback));
        button.setAttribute("type", "button");
        button.addEventListener("click", function () {
          if (id === "copy-markdown") {
            if (window.navigator && window.navigator.clipboard) window.navigator.clipboard.writeText(String(selection));
          } else {
            sendToChat(element, String(selection));
          }
          hideBrush();
        });
        bar.appendChild(button);
      });
      (document.body || document.documentElement).appendChild(bar);
      state.brush = bar;
    });
    document.addEventListener("scroll", hideBrush, true);
  }

  function init() {
    if (state.initialized || !wizard()) return;
    state.initialized = true;
    attachContextMenu();
    attachPaste();
    attachBrush();
  }

  window.GBFieldWizardAdapters = {
    init: init,
    sendToChat: sendToChat,
    contextItems: contextItems,
    showContext: showContext,
    pasteBar: pasteBar,
    brushActions: brushActions,
  };
  window.GB = window.GB || {};
  window.GB.fieldWizardAdapters = window.GBFieldWizardAdapters;
  if (document && document.addEventListener) init();
})(window, document);
