/*
 * #4159 — ghost completion at the caret.
 *
 * Opt-in per field (`data-gb-ghost="on"`) or globally (`gb.ai.ghost=1`),
 * prose/markdown only. The local trigram predictor is the offline fallback and
 * is always labelled as local; typing is never blocked, IME compositions and
 * running transforms suppress the ghost. Tab accepts, Esc dismisses.
 */
(function (window, document) {
  "use strict";

  var state = { timer: null, node: null, field: null, suggestion: "", composing: false };

  function clear() {
    if (state.timer && window.clearTimeout) window.clearTimeout(state.timer);
    if (state.node && state.node.parentNode) state.node.parentNode.removeChild(state.node);
    state.timer = null;
    state.node = null;
    state.field = null;
    state.suggestion = "";
  }

  function valueOf(field) {
    return typeof field.value === "string" ? field.value : String(field.textContent || "");
  }

  function enabled(field) {
    if (field.getAttribute && field.getAttribute("data-gb-ghost") === "on") return true;
    try {
      return !!(window.localStorage && window.localStorage.getItem("gb.ai.ghost") === "1");
    } catch (error) {
      return false;
    }
  }

  function eligible(field) {
    var ai = window.GB && window.GB.ai;
    return !!(ai && field && field.tagName && !ai.isExcluded(field));
  }

  function show(field) {
    clear();
    if (!eligible(field) || !enabled(field)) return null;
    var semantic = window.GB.ai.semanticsOf(field);
    if (semantic !== "prose" && semantic !== "markdown") return null;
    var tools = window.GBAiTools;
    if (!tools || !tools.ghost) return null;
    var result = tools.ghost({
      text: valueOf(field),
      semantics: semantic,
      enabled: true,
      composing: state.composing,
      busy: window.GB.ai.isBusy(),
      locale: field.lang || "en",
    });
    if (result.status !== "local" || !result.suggestion) return null;
    var node = document.createElement("span");
    node.className = "gb-field-wizard-ghost gb-field-ghost";
    node.textContent = result.suggestion;
    node.setAttribute("role", "status");
    node.setAttribute("aria-label", typeof window.gbT === "function" ? window.gbT("field-wizard-ghost-hint", "Tab to accept") : "Tab to accept");
    if (field.parentNode) field.parentNode.appendChild(node);
    state.node = node;
    state.field = field;
    state.suggestion = result.suggestion;
    return node;
  }

  function accept() {
    var field = state.field;
    var suggestion = state.suggestion;
    if (!field || !suggestion) { clear(); return false; }
    var caret = typeof field.selectionStart === "number" ? field.selectionStart : valueOf(field).length;
    var before = valueOf(field).slice(0, caret);
    var text = suggestion;
    if (before && !/\s$/.test(before)) text = " " + text;
    clear();
    if (window.GBFieldEditor) window.GBFieldEditor.applyText(field, { kind: "selection", start: caret, end: caret }, text);
    return true;
  }

  function onInput(event) {
    var field = event.target;
    clear();
    if (!eligible(field) || !enabled(field)) return;
    var semantic = window.GB.ai.semanticsOf(field);
    if (semantic !== "prose" && semantic !== "markdown") return;
    state.timer = window.setTimeout(function () { show(field); }, 500);
  }

  function onKey(event) {
    if (!state.node) return;
    if (event.isComposing || state.composing) return;
    if (event.key === "Tab") {
      if (event.preventDefault) event.preventDefault();
      accept();
    } else if (event.key === "Escape") {
      clear();
    } else {
      clear();
    }
  }

  function init() {
    document.addEventListener("input", onInput);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("compositionstart", function () { state.composing = true; clear(); });
    document.addEventListener("compositionend", function () { state.composing = false; });
    document.addEventListener("click", function (event) {
      if (state.node && event.target !== state.node) clear();
    });
  }

  window.GBFieldGhost = { show: show, accept: accept, clear: clear, init: init };
  if (document && document.addEventListener) init();
})(window, document);
