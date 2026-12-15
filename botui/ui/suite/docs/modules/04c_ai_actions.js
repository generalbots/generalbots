"use strict";

/*
 * #3861 — choosing Summarize/Expand/Improve/Simplify re-fetched the whole
 * Docs AI modal body. The form came back with the original selection in its
 * textarea, so every edit made before the action change disappeared, and the
 * four action buttons were removed with the replaced body.
 *
 * The action controls and the source field now stay mounted. Selecting an
 * action updates the existing form in place (endpoint, action/prompt fields
 * and localized submit label); the textarea value, selection, caret and scroll
 * are untouched. The source resets only when the assistant is opened again on
 * a new document selection.
 */
(function (window, document) {
  var MODAL_PATH = "/suite/docs/modals/ai";
  var FORM_PATH = "/suite/docs/forms/ai";
  var REQUEST_PREFIX = "/api/docs/ai/";
  var ACTIONS = {
    summarize: {
      labelKey: "docs-ai-action-summarize", label: "Summarize",
      preparingKey: "docs-ai-preparing-summarize", preparing: "Preparing summary…"
    },
    expand: {
      labelKey: "docs-ai-action-expand", label: "Expand",
      preparingKey: "docs-ai-preparing-expand", preparing: "Preparing expansion…"
    },
    improve: {
      labelKey: "docs-ai-action-improve", label: "Improve",
      preparingKey: "docs-ai-preparing-improve", preparing: "Preparing improvement…"
    },
    simplify: {
      labelKey: "docs-ai-action-simplify", label: "Simplify",
      preparingKey: "docs-ai-preparing-simplify", preparing: "Preparing simplification…"
    }
  };
  var state = {
    pendingSource: null,
    sourceSelection: "",
    liveSelection: ""
  };

  function label(key, fallback) {
    var text = "";
    try {
      text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    } catch (error) {
      text = fallback;
    }
    return text && text !== key ? text : fallback;
  }

  function actionKey(name) {
    return Object.prototype.hasOwnProperty.call(ACTIONS, name) ? name : "improve";
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function modalFor(node) {
    return node && node.closest ? (node.closest("#ai-modal") || node.closest(".dc-modal")) : null;
  }

  function aiForm(node) {
    if (!node) return null;
    if (node.tagName === "FORM" && node.hasAttribute("data-docs-ai-form")) return node;
    if (node.closest) {
      var own = node.closest("form[data-docs-ai-form]");
      if (own) return own;
    }
    if (node.querySelector) {
      var found = node.querySelector("form[data-docs-ai-form]");
      if (found) return found;
    }
    var modal = modalFor(node);
    return modal && modal.querySelector ? modal.querySelector("form[data-docs-ai-form]") : null;
  }

  function sourceField(form) {
    return form ? form.querySelector("textarea[data-docs-ai-source], textarea[name='selected_text']") : null;
  }

  function resultField(form) {
    return form ? form.querySelector("[data-docs-ai-result], #ai-result-modal") : null;
  }

  function statusField(form) {
    return form ? form.querySelector("[data-docs-ai-status]") : null;
  }

  function insideAssistant(node) {
    if (!node) return false;
    var element = node.nodeType === 3 ? node.parentNode : node;
    return Boolean(element && element.closest && element.closest("#ai-modal, .dc-modal"));
  }

  function selectedDocumentText() {
    var selection = null;
    try {
      selection = window.getSelection ? window.getSelection() : null;
    } catch (error) {
      selection = null;
    }
    if (!selection || !selection.rangeCount) return "";
    // Selecting text inside the passage textarea is not a document selection;
    // it must not replace the user's pending edit.
    if (insideAssistant(selection.anchorNode) || insideAssistant(selection.focusNode)) return "";
    var text = "";
    try { text = String(selection); } catch (error) { text = ""; }
    return text && text.trim() ? text : "";
  }

  /* #3941/#3944 — the title-bar Chat handoff asks Docs for the current
     selection at activation time. It never broadens the context to the whole
     document and remains safe when nothing is selected. */
  window.GBAppContext = window.GBAppContext || {};
  if (typeof window.GBAppContext.forApp !== "function") {
    window.GBAppContext.forApp = function (appId) {
      if (String(appId || "").toLowerCase() !== "docs") return "";
      var selected = selectedDocumentText();
      return selected ? "Selected Docs passage: " + selected.slice(0, 240) : "Docs document with no selected passage.";
    };
  }

  function announce(form, message) {
    var status = statusField(form);
    if (status) status.textContent = message || "";
  }

  function pressAction(form, action) {
    var modal = modalFor(form) || (form && form.parentNode);
    var buttons = modal && modal.querySelectorAll ? modal.querySelectorAll("button[data-docs-ai-action]") : [];
    for (var i = 0; i < buttons.length; i += 1) {
      var name = buttons[i].getAttribute("data-docs-ai-action");
      buttons[i].setAttribute("aria-pressed", name === action ? "true" : "false");
      buttons[i].classList.toggle("is-active", name === action);
    }
  }

  function localizeActions(scope) {
    var host = scope && scope.querySelectorAll ? scope : document;
    var buttons = host.querySelectorAll("button[data-docs-ai-action]");
    for (var i = 0; i < buttons.length; i += 1) {
      var action = actionKey(buttons[i].getAttribute("data-docs-ai-action"));
      buttons[i].textContent = label(ACTIONS[action].labelKey, ACTIONS[action].label);
      buttons[i].setAttribute("aria-pressed", action === "improve" ? "true" : "false");
    }
    var submit = host.querySelectorAll("[data-docs-ai-submit]");
    for (var j = 0; j < submit.length; j += 1) {
      var form = submit[j].closest ? submit[j].closest("form") : null;
      var current = actionKey(form && form.getAttribute("data-docs-ai-selected"));
      submit[j].textContent = label(ACTIONS[current].labelKey, ACTIONS[current].label);
    }
  }

  function configure(form, name) {
    if (!form) return;
    var action = actionKey(name);
    var source = sourceField(form);
    var selectionStart = source && typeof source.selectionStart === "number" ? source.selectionStart : null;
    var selectionEnd = source && typeof source.selectionEnd === "number" ? source.selectionEnd : null;
    var scrollTop = source ? source.scrollTop : 0;

    form.setAttribute("data-docs-ai-selected", action);
    form.setAttribute("hx-post", REQUEST_PREFIX + action);
    var actionField = form.querySelector("[data-docs-ai-action-field]");
    if (actionField) actionField.value = action;
    var promptField = form.querySelector("[data-docs-ai-prompt-field]");
    if (promptField) promptField.value = action;
    var submit = form.querySelector("[data-docs-ai-submit]");
    if (submit) submit.textContent = label(ACTIONS[action].labelKey, ACTIONS[action].label);
    pressAction(form, action);
    announce(form, label(ACTIONS[action].preparingKey, ACTIONS[action].preparing));

    // No DOM replacement happened, so this is belt-and-braces for browsers
    // that move the caret when a nearby button receives focus.
    if (source && selectionStart !== null && source.setSelectionRange) {
      try { source.setSelectionRange(selectionStart, selectionEnd); } catch (error) { /* keep value */ }
    }
    if (source) source.scrollTop = scrollTop;
    var result = resultField(form);
    if (result && result.textContent && result.textContent.trim()) {
      result.setAttribute("data-docs-ai-result-action", result.getAttribute("data-docs-ai-result-action") || action);
    }
  }

  function resetSource(form, text) {
    var source = sourceField(form);
    if (!source) return;
    source.value = text || "";
    if (source.setSelectionRange) {
      try { source.setSelectionRange(source.value.length, source.value.length); } catch (error) { /* ignore */ }
    }
    state.sourceSelection = text || "";
    state.liveSelection = text || "";
    state.pendingSource = null;
  }

  function onActionClick(event) {
    var target = event && event.target;
    var button = target && target.closest ? target.closest("[data-docs-ai-action]") : null;
    if (!button) return;
    var form = aiForm(button);
    if (!form) return;
    if (event.preventDefault) event.preventDefault();
    // #3861 — an action switch is never allowed to replace the source. A
    // document selection made while the assistant is open is recorded for the
    // destination notice, but only reopening the assistant seeds a new passage.
    configure(form, button.getAttribute("data-docs-ai-action"));
    if (button.focus) button.focus({ preventScroll: true });
  }

  function onSelectionChange() {
    var modal = document.querySelector ? document.querySelector("#ai-modal") : null;
    if (!modal) return;
    var text = selectedDocumentText();
    if (!text) return;
    state.liveSelection = text;
  }

  function onConfigRequest(event) {
    var detail = event && event.detail || {};
    var path = pathOf(detail);
    if (path === MODAL_PATH) {
      var text = selectedDocumentText();
      state.pendingSource = text;
      state.sourceSelection = text;
      state.liveSelection = text;
      return;
    }
    var parameters = detail.parameters || {};
    if (path === FORM_PATH) {
      if (state.pendingSource !== null) parameters.text = state.pendingSource;
      return;
    }
    if (path.indexOf(REQUEST_PREFIX) !== 0) return;
    var form = aiForm(detail.elt || detail.target);
    if (!form) return;
    var action = actionKey(form.getAttribute("data-docs-ai-selected"));
    var source = sourceField(form);
    parameters.action = action;
    parameters.prompt = action;
    parameters.selected_text = source ? source.value : "";
    var result = resultField(form);
    if (result) result.setAttribute("data-docs-ai-result-action", action);
  }

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    var path = pathOf(detail);
    if (path !== MODAL_PATH && path !== FORM_PATH) return;
    var scope = detail.target || detail.elt || document;
    localizeActions(scope);
    var form = aiForm(scope) || aiForm(document.getElementById("docs-modal-container"));
    if (!form) return;
    var action = actionKey(form.getAttribute("data-docs-ai-selected"));
    pressAction(form, action);
    var submit = form.querySelector("[data-docs-ai-submit]");
    if (submit) submit.textContent = label(ACTIONS[action].labelKey, ACTIONS[action].label);
    if (path === FORM_PATH) {
      if (state.pendingSource !== null) resetSource(form, state.pendingSource);
      else state.sourceSelection = sourceField(form) ? sourceField(form).value : "";
      state.liveSelection = state.sourceSelection;
    }
  }

  document.addEventListener("click", onActionClick, true);
  document.addEventListener("selectionchange", onSelectionChange);
  document.addEventListener("htmx:configRequest", onConfigRequest);
  document.addEventListener("htmx:afterSwap", onAfterSwap);

  window.DocsAiActions = {
    actions: ACTIONS,
    configure: configure,
    localize: localizeActions,
    state: state
  };
})(window, document);
