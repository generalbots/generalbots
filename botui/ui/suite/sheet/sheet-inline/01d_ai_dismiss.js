"use strict";

/*
 * #3863 — the Sheets AI panel was a plain block inside the fixed,
 * full-viewport `.modal-host`: it painted over the toolbar row that launched
 * it, and it had no dismissal control. Escape inside the prompt was swallowed
 * by the typing guard of the window shortcut, so the user could not return to
 * the covered controls without closing the workbook window.
 *
 * This module keeps the assistant a docked card: it positions the panel below
 * its launcher (above it only when the viewport is too short), owns the Close
 * button and Escape, and returns focus to the launcher. Open listeners are
 * added on open and removed again on close.
 */
(function () {
  var PANEL_ID = "ai-panel";
  var MODAL_PATH = "/suite/sheet/modals/ai";
  var GAP = 8;
  var MARGIN = 12;
  var MIN_BELOW = 180;
  var MAX_WIDTH = 380;
  var lastTrigger = null;
  var observer = null;
  var observeTimer = null;
  var keydownBound = false;
  var resizeBound = false;
  var drafts = new WeakMap();

  function report(error, context) {
    if (typeof window.gbLogError === "function") window.gbLogError(error, context);
    else if (window.console && typeof window.console.error === "function") window.console.error(error);
  }

  function clamp(value, low, high) {
    return Math.max(low, Math.min(high, value));
  }

  function panels() {
    return Array.prototype.slice.call(document.querySelectorAll("#" + PANEL_ID));
  }

  function panelOf(node) {
    var current = node;
    while (current && current.nodeType === 1) {
      if (current.id === PANEL_ID || current.getAttribute("data-sheet-ai-panel") === "1") return current;
      current = current.parentNode;
    }
    return null;
  }

  function ownerBody(node) {
    var current = node;
    while (current && current.nodeType === 1) {
      if (current.matches && current.matches("[data-window-id]")) return current;
      if (current.id && String(current.id).indexOf("window-body-") === 0) return current;
      current = current.parentNode;
    }
    return document.body;
  }

  function windowIdFor(node) {
    var body = ownerBody(node);
    if (!body) return "active";
    if (body.dataset && body.dataset.windowId) return String(body.dataset.windowId);
    return String(body.id || "").replace("window-body-", "") || "active";
  }

  function fallbackTrigger(panel) {
    var body = ownerBody(panel);
    if (body && body.querySelector) {
      var local = body.querySelector("#sheetAiBtn");
      if (local) return local;
    }
    return document.getElementById("sheetAiBtn");
  }

  function sameBody(a, b) {
    return a && b && ownerBody(a) === ownerBody(b);
  }

  function rectOf(node) {
    var rect = node && node.getBoundingClientRect ? node.getBoundingClientRect() : null;
    if (!rect) return { top: 0, right: 0, bottom: 0, left: 0, width: 0, height: 0 };
    return rect;
  }

  /*
   * Pure placement contract shared with the offline regression: the card starts
   * below the launcher and never intersects its rectangle. When the space below
   * is unusable the card is pinned to the top margin with a height cap that ends
   * above the launcher.
   */
  function layout(triggerRect, viewport) {
    var rect = triggerRect || {};
    var view = viewport || {};
    var width = Math.max(240, Number(view.width) || 1024);
    var height = Math.max(240, Number(view.height) || 768);
    var cardWidth = Math.max(220, Math.min(MAX_WIDTH, width - MARGIN * 2));
    var left = clamp(
      (Number(rect.right) || 0) - cardWidth,
      MARGIN,
      Math.max(MARGIN, width - cardWidth - MARGIN)
    );
    var belowTop = (Number(rect.bottom) || 0) + GAP;
    var belowSpace = height - belowTop - MARGIN;
    if (belowSpace >= MIN_BELOW) {
      return { left: left, top: belowTop, width: cardWidth, maxHeight: belowSpace, placement: "below" };
    }
    var aboveSpace = Math.max(120, (Number(rect.top) || 0) - GAP - MARGIN);
    return { left: left, top: MARGIN, width: cardWidth, maxHeight: aboveSpace, placement: "above" };
  }

  function place(panel) {
    var opener = panel.__sheetAiOpener || fallbackTrigger(panel);
    var host = panel.parentNode && panel.parentNode.nodeType === 1 ? panel.parentNode : null;
    var hostRect = rectOf(host);
    var trigger = rectOf(opener);
    /* The host may be a fixed, full-inset box inside a transformed window.
       Work in host-relative coordinates so the offsets stay correct there. */
    var local = {
      top: (Number(trigger.top) || 0) - (Number(hostRect.top) || 0),
      bottom: (Number(trigger.bottom) || 0) - (Number(hostRect.top) || 0),
      left: (Number(trigger.left) || 0) - (Number(hostRect.left) || 0),
      right: (Number(trigger.right) || 0) - (Number(hostRect.left) || 0),
    };
    var box = layout(local, {
      width: hostRect.width || window.innerWidth || 1024,
      height: hostRect.height || window.innerHeight || 768,
    });
    panel.__sheetAiBox = box;
    panel.style.position = "absolute";
    panel.style.left = box.left + "px";
    panel.style.right = "auto";
    panel.style.top = box.top + "px";
    panel.style.bottom = "auto";
    panel.style.width = box.width + "px";
    panel.style.maxHeight = box.maxHeight + "px";
    return box;
  }

  function ensureCloseButton(panel) {
    var existing = panel.querySelector("[data-sheet-ai-close]");
    if (existing) return existing;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "sheet-ai-close";
    button.setAttribute("data-sheet-ai-close", "1");
    var closeLabel = window.gbT ? window.gbT("sheet-ai-close", "Close assistant") : "Close assistant";
    button.setAttribute("aria-label", closeLabel);
    button.setAttribute("title", closeLabel);
    button.textContent = "\u00d7";
    var header = panel.querySelector(".sheet-ai-header");
    if (header) header.appendChild(button);
    else panel.insertBefore(button, panel.firstChild);
    return button;
  }

  function ensureKeydown() {
    if (keydownBound) return;
    document.addEventListener("keydown", onKeydown, true);
    keydownBound = true;
  }

  function ensureResize() {
    if (resizeBound || typeof window.addEventListener !== "function") return;
    window.addEventListener("resize", onResize);
    resizeBound = true;
  }

  function releaseKeydown() {
    if (!keydownBound) return;
    document.removeEventListener("keydown", onKeydown, true);
    keydownBound = false;
  }

  function releaseResize() {
    if (!resizeBound || typeof window.removeEventListener !== "function") return;
    window.removeEventListener("resize", onResize);
    resizeBound = false;
  }

  function releaseObserver() {
    if (observeTimer !== null && typeof window.clearTimeout === "function") {
      window.clearTimeout(observeTimer);
    }
    observeTimer = null;
    if (!observer || typeof observer.disconnect !== "function") return;
    observer.disconnect();
    observer = null;
  }

  function releaseWhenEmpty() {
    if (panels().length) return;
    releaseKeydown();
    releaseResize();
    releaseObserver();
  }

  function draftScope(snapshot) {
    if (!snapshot || !snapshot.sheetId || snapshot.sheetId === "current") return "";
    return JSON.stringify([snapshot.sheetId, snapshot.worksheetIndex, snapshot.worksheetId]);
  }

  function restoreDraft(panel) {
    var form = panel.querySelector("form");
    var request = window.SheetAI;
    if (!form || !request || !request.pending) return;
    var snapshot = form.__sheetAiSnapshot || request.pending[windowIdFor(panel)];
    if (snapshot && request.staleReason && request.staleReason(snapshot, form)) return;
    if (!form.__sheetAiSnapshot && snapshot && request.bind) request.bind(form, snapshot);
    var saved = drafts.get(ownerBody(panel));
    var prompt = form.querySelector("textarea[name='command']");
    if (prompt && saved && saved.scope === draftScope(snapshot)) prompt.value = saved.text;
  }

  function enhance(panel) {
    if (!panel || panel.__sheetAiBound) return panel;
    panel.__sheetAiBound = true;
    panel.setAttribute("data-sheet-ai-panel", "1");
    var opener = lastTrigger && lastTrigger.isConnected && sameBody(lastTrigger, panel)
      ? lastTrigger
      : fallbackTrigger(panel);
    panel.__sheetAiOpener = opener;
    ensureCloseButton(panel);
    panel.addEventListener("click", onPanelClick);
    ensureKeydown();
    ensureResize();
    if (opener && opener.setAttribute) {
      opener.setAttribute("aria-expanded", "true");
      opener.setAttribute("aria-controls", PANEL_ID);
    }
    place(panel);
    restoreDraft(panel);
    var prompt = panel.querySelector("textarea");
    if (prompt && document.activeElement !== prompt) prompt.focus();
    releaseObserver();
    return panel;
  }

  function enhanceAll() {
    var found = false;
    panels().forEach(function (panel) {
      if (!panel.__sheetAiBound) {
        enhance(panel);
        found = true;
      }
    });
    if (found) releaseObserver();
  }

  function close(panel, keepPending) {
    if (!panel) return false;
    var opener = panel.__sheetAiOpener;
    var winId = windowIdFor(panel);
    var form = panel.querySelector("form");
    var prompt = form && form.querySelector("textarea[name='command']");
    var scope = draftScope(form && form.__sheetAiSnapshot);
    if (prompt && scope) drafts.set(ownerBody(panel), { scope: scope, text: prompt.value });
    try {
      if (!keepPending && window.SheetAI && window.SheetAI.pending) delete window.SheetAI.pending[winId];
    } catch (error) {
      report(error, "sheet ai dismiss pending");
    }
    if (typeof panel.remove === "function") panel.remove();
    else if (panel.parentNode) panel.parentNode.removeChild(panel);
    if (opener && opener.setAttribute) {
      opener.setAttribute("aria-expanded", "false");
      opener.removeAttribute("aria-controls");
    }
    releaseWhenEmpty();
    if (opener && opener.isConnected && typeof opener.focus === "function") opener.focus();
    return true;
  }

  function onPanelClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var button = target.closest("[data-sheet-ai-close]");
    if (!button) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    close(panelOf(button));
  }

  function onKeydown(event) {
    if (!event || event.key !== "Escape") return;
    var panel = panelOf(event.target);
    if (!panel) return;
    /* Escape must dismiss only the assistant: the window manager's own Escape
       closes the workbook window, so this handler stops the event first. */
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    if (event.stopImmediatePropagation) event.stopImmediatePropagation();
    close(panel);
  }

  function onResize() {
    panels().forEach(function (panel) {
      if (panel.__sheetAiBound) place(panel);
    });
  }

  function onTriggerClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var trigger = target.closest("#sheetAiBtn, [data-sheet-action='ai']");
    if (!trigger) return;
    lastTrigger = trigger;
    armObserver();
  }

  function onFocusIn(event) {
    var panel = panelOf(event && event.target);
    if (panel && !panel.__sheetAiBound) enhance(panel);
  }

  function pathOf(detail) {
    if (!detail) return "";
    if (typeof detail.path === "string" && detail.path) return detail.path;
    if (detail.pathInfo && detail.pathInfo.requestPath) return detail.pathInfo.requestPath;
    return "";
  }

  function onBeforeRequest(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) return;
    var elt = detail.elt || detail.target;
    if (!elt || !elt.closest) return;
    var trigger = elt.closest("#sheetAiBtn, [data-sheet-action='ai']");
    if (trigger) lastTrigger = trigger;
    /* Repeated opens replace the panel instead of stacking a second copy. */
    if (detail.target && detail.target.querySelector) {
      var old = detail.target.querySelector("#" + PANEL_ID);
      if (old) close(old, true);
    }
    armObserver();
  }

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    if (pathOf(detail) !== MODAL_PATH) {
      /* Another dialog replaced the host: no assistant is left to dismiss. */
      releaseWhenEmpty();
      return;
    }
    var target = detail.target || detail.elt;
    var panel = target && target.querySelector ? target.querySelector("#" + PANEL_ID) : null;
    if (!panel) panel = document.getElementById(PANEL_ID);
    if (panel) enhance(panel);
  }

  function armObserver() {
    if (observer || typeof window.MutationObserver !== "function" || !document.body) return;
    observer = new window.MutationObserver(function () {
      enhanceAll();
    });
    observer.observe(document.body, { childList: true, subtree: true });
    /* A failed request never inserts a panel; stop watching instead of
       leaving a document-wide observer running for the rest of the session. */
    if (typeof window.setTimeout === "function") {
      observeTimer = window.setTimeout(releaseObserver, 5000);
    }
  }

  function onRequestFailed() {
    releaseWhenEmpty();
  }

  document.addEventListener("click", onTriggerClick, true);
  document.addEventListener("focusin", onFocusIn, true);
  document.addEventListener("htmx:beforeRequest", onBeforeRequest);
  document.addEventListener("htmx:afterSwap", onAfterSwap);
  document.addEventListener("htmx:responseError", onRequestFailed);
  document.addEventListener("htmx:sendError", onRequestFailed);

  window.SheetAIDismiss = {
    enhance: enhance,
    enhanceAll: enhanceAll,
    close: close,
    layout: layout,
    panels: panels,
    isOpen: function () {
      return panels().length > 0;
    },
  };
})();
