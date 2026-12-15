"use strict";

/*
 * #3841 — the Sheets AI request had no transport state: a failed, cancelled or
 * retried submission left the dialog silent, and the user could not tell an
 * offline failure from an answer that was still on its way.
 *
 * This module owns only the transport strip under the prompt. The range picker
 * and the workbook binding live in 01f_ai_range.js / 01c_ai_request.js; the
 * answer itself is still rendered by 01_sidebar_a.js.
 */
(function () {
  var PANEL_ID = "ai-panel";
  var REQUEST_PATH = "/api/sheet/ai";

  function report(error, context) {
    if (typeof window.gbLogError === "function") window.gbLogError(error, context);
    else if (window.console && typeof window.console.error === "function") window.console.error(error);
  }

  function label(key, fallback) {
    var text = fallback;
    try {
      var translate = typeof window._t === "function" ? window._t : window.gbT;
      if (typeof translate === "function") {
        var translated = translate(key, fallback);
        if (translated && translated !== key) text = String(translated);
      }
    } catch (error) {
      report(error, "sheet ai transport i18n");
    }
    return text;
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function formFrom(node) {
    if (!node) return null;
    if (node.tagName === "FORM") return node;
    return node.closest ? node.closest("form") : null;
  }

  function panelOf(node) {
    if (!node) return null;
    return node.closest ? node.closest("#" + PANEL_ID) : null;
  }

  function formOf(panel) {
    return panel && panel.querySelector ? panel.querySelector("form") : null;
  }

  function ensure(panel) {
    var existing = panel.querySelector("[data-sheet-ai-transport]");
    if (existing) return existing;
    var box = window.document.createElement("div");
    box.className = "sheet-ai-transport";
    box.setAttribute("data-sheet-ai-transport", "1");
    box.setAttribute("data-state", "idle");
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    var text = window.document.createElement("span");
    text.setAttribute("data-sheet-ai-transport-text", "1");
    box.appendChild(text);
    var response = panel.querySelector("#ai-response");
    if (response && response.parentNode === panel) panel.insertBefore(box, response);
    else panel.appendChild(box);
    return box;
  }

  function actionButton(marker, key, fallback) {
    var element = window.document.createElement("button");
    element.type = "button";
    element.className = "sheet-ai-transport-action";
    element.setAttribute("data-sheet-ai-" + marker, "1");
    element.textContent = label(key, fallback);
    element.setAttribute("data-i18n", key);
    return element;
  }

  function setState(panel, state, message, options) {
    if (!panel) return null;
    var box = ensure(panel);
    box.setAttribute("data-state", state);
    var text = box.querySelector("[data-sheet-ai-transport-text]");
    if (text) text.textContent = message || "";
    ["cancel-request", "retry"].forEach(function (marker) {
      var old = box.querySelector("[data-sheet-ai-" + marker + "]");
      if (old && old.parentNode) old.parentNode.removeChild(old);
    });
    if (options && options.cancel) {
      box.appendChild(actionButton("cancel-request", "sheet-ai-cancel-request", "Cancel request"));
    }
    if (options && options.retry) {
      box.appendChild(actionButton("retry", "action-retry", "Retry"));
    }
    return box;
  }

  function stateOf(panel) {
    var box = panel && panel.querySelector ? panel.querySelector("[data-sheet-ai-transport]") : null;
    return box ? String(box.getAttribute("data-state") || "") : "";
  }

  function waiting(panel) {
    return setState(panel, "inflight", label("sheet-ai-waiting", "Waiting for the assistant…"), { cancel: true });
  }

  function offline(panel) {
    return setState(panel, "offline",
      label("sheet-ai-offline", "The assistant is unreachable. Check the connection and retry."), { retry: true });
  }

  function cancel(form) {
    var panel = panelOf(form);
    if (!form || !form.__sheetAiInflight) return false;
    form.__sheetAiInflight = false;
    setState(panel, "cancelled", label("sheet-ai-request-cancelled", "Request cancelled."));
    if (window.htmx && typeof window.htmx.trigger === "function") {
      window.htmx.trigger(form, "htmx:abort");
    } else {
      form.dispatchEvent({ type: "htmx:abort", target: form, bubbles: true });
    }
    return true;
  }

  function retry(form) {
    var panel = panelOf(form);
    if (!form) return false;
    // Duplicate activation: a retry while a request is still open is ignored.
    if (form.__sheetAiInflight) return false;
    form.__sheetAiInflight = true;
    waiting(panel);
    if (typeof form.requestSubmit === "function") {
      form.requestSubmit();
    } else {
      form.dispatchEvent({ type: "submit", bubbles: true, cancelable: true });
    }
    return true;
  }

  function onBeforeRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt || detail.target);
    var panel = panelOf(form);
    if (!form || !panel) return;
    form.__sheetAiInflight = true;
    waiting(panel);
  }

  function onAfterRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt || detail.target);
    var panel = panelOf(form);
    if (!form || !panel) return;
    form.__sheetAiInflight = false;
    if (detail.successful) {
      setState(panel, "idle", "");
      return;
    }
    var state = stateOf(panel);
    if (state === "cancelled" || state === "offline" || state === "error") return;
    offline(panel);
  }

  function onSendError(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt || detail.target);
    var panel = panelOf(form);
    if (!panel) return;
    if (form) form.__sheetAiInflight = false;
    offline(panel);
  }

  function onResponseError(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== REQUEST_PATH) return;
    var form = formFrom(detail.elt || detail.target);
    var panel = panelOf(form);
    if (!panel) return;
    if (form) form.__sheetAiInflight = false;
    setState(panel, "error",
      label("sheet-ai-request-error", "The assistant could not answer. Retry the request."), { retry: true });
  }

  function onClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var panel = panelOf(target);
    if (!panel) return;
    var form = formOf(panel);
    if (target.closest("[data-sheet-ai-cancel-request]")) {
      if (event.preventDefault) event.preventDefault();
      cancel(form);
      return;
    }
    if (target.closest("[data-sheet-ai-retry]")) {
      if (event.preventDefault) event.preventDefault();
      retry(form);
    }
  }

  window.document.addEventListener("click", onClick, true);
  window.document.addEventListener("htmx:beforeRequest", onBeforeRequest);
  window.document.addEventListener("htmx:afterRequest", onAfterRequest);
  window.document.addEventListener("htmx:sendError", onSendError);
  window.document.addEventListener("htmx:responseError", onResponseError);

  window.SheetAITransport = {
    state: stateOf,
    waiting: waiting,
    offline: offline,
    cancel: cancel,
    retry: retry,
  };
})();
