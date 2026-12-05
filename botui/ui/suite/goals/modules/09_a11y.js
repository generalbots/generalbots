// #3254 — the Goals keyboard and screen-reader contract.
//
// * one focus trap for dialogs and the shortcut overlay (openLayer/closeLayer)
// * focus returns to the trigger when a dialog closes
// * roving tabindex for the view tablist and the objective lists
// * label repair for the server-rendered New Objective fragment
// * a polite status region for async results (`app.announce`, 01_state_utils)
//
// The window body re-executes this file on every open, so the previous
// instance is disposed first: no keydown listener survives a closed window.
(function (app) {
  "use strict";

  const { t } = app;
  const FOCUSABLE = [
    "a[href]",
    "button:not([disabled])",
    'input:not([disabled]):not([type="hidden"])',
    "select:not([disabled])",
    "textarea:not([disabled])",
    '[tabindex]:not([tabindex="-1"])',
  ].join(", ");
  const HELP_ID = "goals-shortcuts-help";

  const layers = [];
  const hostId = hostWindowId();
  let fieldSeq = 0;
  let modalObserver = null;
  let panelObserver = null;

  function rootEl() {
    return document.querySelector('[data-gb-app="goals"]');
  }

  function modalHost() {
    return document.getElementById("goals-modal");
  }

  function hostWindowId() {
    const root = rootEl();
    const win = root && root.closest(".window-element, .window-element-glass, .window");
    return win && win.id ? win.id.replace(/^window-/, "") : "";
  }

  function isVisible(element) {
    return !!(element && element.getClientRects().length);
  }

  function focusables(scope) {
    if (!scope) return [];
    return Array.prototype.filter.call(scope.querySelectorAll(FOCUSABLE), function (element) {
      return isVisible(element) && element.getAttribute("aria-hidden") !== "true";
    });
  }

  function returnTarget(candidate) {
    const element = candidate && candidate.nodeType === 1 ? candidate : null;
    if (element && element !== document.body && element !== document.documentElement) {
      return element;
    }
    return document.getElementById("new-objective-btn") || null;
  }

  // ---------------------------------------------------------------- layers

  function openLayer(element, options) {
    if (!element) return false;
    const already = layers.some(function (layer) { return layer.element === element; });
    if (already) return false;
    const opts = options || {};
    layers.push({
      element: element,
      returnFocus: returnTarget(opts.returnFocus || document.activeElement),
    });
    const target = opts.initial || focusables(element)[0] || element;
    if (target && typeof target.focus === "function") target.focus();
    return true;
  }

  function closeLayer(element) {
    for (let index = layers.length - 1; index >= 0; index -= 1) {
      if (layers[index].element !== element) continue;
      const layer = layers.splice(index, 1)[0];
      const back = layer.returnFocus;
      if (back && document.contains(back) && isVisible(back) && typeof back.focus === "function") {
        back.focus();
      }
      return true;
    }
    return false;
  }

  function isDialogOpen() {
    const host = modalHost();
    return !!(host && host.children.length);
  }

  function closeDialog() {
    const host = modalHost();
    if (!host || !host.children.length) return false;
    if (typeof app.closeCreateObjectiveModal === "function") app.closeCreateObjectiveModal();
    else {
      host.innerHTML = "";
      host.classList.remove("open");
    }
    return true;
  }

  // Esc: help overlay first, then the dialog, then the details panel.
  function closeTop() {
    const layer = layers[layers.length - 1];
    if (layer && layer.element.id === HELP_ID) {
      layer.element.remove();
      closeLayer(layer.element);
      return true;
    }
    if (isDialogOpen()) return closeDialog();
    const search = document.getElementById("goals-search");
    if (search && document.activeElement === search && search.value) {
      search.value = "";
      if (typeof app.applySearch === "function") app.applySearch("");
      return true;
    }
    const panel = document.getElementById("details-panel");
    if (panel && !panel.classList.contains("collapsed")) {
      if (typeof app.closeGoalsPanel === "function") app.closeGoalsPanel();
      return true;
    }
    return false;
  }

  function trapTab(event) {
    const layer = layers[layers.length - 1];
    if (!layer || event.key !== "Tab") return;
    const list = focusables(layer.element);
    if (!list.length) {
      event.preventDefault();
      return;
    }
    const first = list[0];
    const last = list[list.length - 1];
    const active = document.activeElement;
    if (!layer.element.contains(active)) {
      event.preventDefault();
      first.focus();
      return;
    }
    if (list.length === 1) {
      event.preventDefault();
      first.focus();
      return;
    }
    if (event.shiftKey && active === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && active === last) {
      event.preventDefault();
      first.focus();
    }
  }

  // ------------------------------------------------------------- the dialog

  function modalTitle(host) {
    const heading = host.querySelector("h3, h2, h1");
    if (!heading) return "";
    if (!heading.id) heading.id = "goals-dialog-title";
    return heading.id;
  }

  function labelFields(host) {
    host.querySelectorAll(".form-group").forEach(function (group) {
      const label = group.querySelector("label");
      const control = group.querySelector("input, select, textarea");
      if (!label || !control) return;
      if (!control.id) {
        fieldSeq += 1;
        control.id = "goals-field-" + fieldSeq;
      }
      label.setAttribute("for", control.id);
    });
  }

  function markCloseButtons(host) {
    host.querySelectorAll(".btn-close").forEach(function (button) {
      if (!button.getAttribute("aria-label")) {
        button.setAttribute("aria-label", t("action-close", "Close"));
      }
      button.setAttribute("data-i18n-aria-label", "action-close");
    });
  }

  function settleClosed(host) {
    host.removeAttribute("role");
    host.removeAttribute("aria-modal");
    host.removeAttribute("aria-labelledby");
    closeLayer(host);
  }

  function enhanceModal() {
    const host = modalHost();
    if (!host) return;
    if (!host.children.length) {
      settleClosed(host);
      return;
    }
    host.setAttribute("role", "dialog");
    host.setAttribute("aria-modal", "true");
    const title = modalTitle(host);
    if (title) host.setAttribute("aria-labelledby", title);
    labelFields(host);
    markCloseButtons(host);
    if (layers.some(function (layer) { return layer.element === host; })) return;
    openLayer(host, {
      initial: host.querySelector("input:not([type='hidden']), select, textarea"),
    });
  }

  // ---------------------------------------------------- roving tabindex

  function viewTabs() {
    return Array.prototype.slice.call(document.querySelectorAll(".goals-app .view-toggle .view-btn"));
  }

  function syncViewTabs() {
    const tabs = viewTabs();
    if (!tabs.length) return;
    const current = (app.state && app.state.currentView) || "dashboard";
    tabs.forEach(function (tab) {
      const view = tab.dataset.view || "";
      const active = view === current;
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-selected", active ? "true" : "false");
      tab.setAttribute("tabindex", active ? "0" : "-1");
      if (!tab.id) tab.id = "goals-tab-" + view;
      tab.setAttribute("aria-controls", view + "-view");
    });
  }

  function onTablistKeydown(event) {
    const tab = event.target.closest && event.target.closest(".view-btn");
    if (!tab || !tab.closest(".goals-app")) return;
    const tabs = viewTabs();
    const index = tabs.indexOf(tab);
    if (index < 0) return;
    let next = -1;
    if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
    else if (event.key === "ArrowLeft") next = (index - 1 + tabs.length) % tabs.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = tabs.length - 1;
    if (next < 0) return;
    event.preventDefault();
    const target = tabs[next];
    if (typeof app.switchGoalsView === "function") app.switchGoalsView(target.dataset.view);
    target.focus();
  }

  function listOf(card) {
    if (!card || !card.closest) return null;
    return card.closest("#objectives-list, .objectives-grid");
  }

  function ensureRoving(container) {
    if (!container) return [];
    const cards = Array.prototype.slice.call(container.querySelectorAll(".objective-card"));
    if (!cards.length) {
      container.removeAttribute("role");
      return cards;
    }
    container.setAttribute("role", "list");
    let hasStop = false;
    cards.forEach(function (card) {
      // #3254 — the dashboard fragment renders card titles as h4, which skips
      // a level under the h2 section headings. Promote them in place.
      card.querySelectorAll("h4").forEach(function (heading) {
        const replacement = document.createElement("h3");
        replacement.className = heading.className;
        replacement.innerHTML = heading.innerHTML;
        if (heading.parentNode) heading.parentNode.replaceChild(replacement, heading);
      });
      card.setAttribute("role", "listitem");
      if (!card.hasAttribute("tabindex")) card.setAttribute("tabindex", "-1");
      if (card.getAttribute("tabindex") === "0") hasStop = true;
      if (!card.getAttribute("aria-label")) {
        const title = card.querySelector("h3, h4, .objective-title");
        const status = card.querySelector(".status-badge, .objective-status");
        const label = [title && title.textContent, status && status.textContent]
          .filter(Boolean).join(", ").trim();
        if (label) card.setAttribute("aria-label", label);
      }
    });
    if (!hasStop) cards[0].setAttribute("tabindex", "0");
    return cards;
  }

  function moveTo(cards, index) {
    if (!cards.length) return;
    const target = cards[Math.max(0, Math.min(cards.length - 1, index))];
    cards.forEach(function (card) {
      card.setAttribute("tabindex", card === target ? "0" : "-1");
    });
    target.focus();
  }

  function onListKeydown(event) {
    const card = event.target.closest && event.target.closest(".objective-card");
    if (!card) return;
    const container = listOf(card);
    if (!container) return;
    const cards = ensureRoving(container);
    const index = cards.indexOf(card);
    if (event.key === "ArrowDown" || event.key === "ArrowRight") {
      event.preventDefault();
      moveTo(cards, index + 1);
    } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
      event.preventDefault();
      moveTo(cards, index - 1);
    } else if (event.key === "Home") {
      event.preventDefault();
      moveTo(cards, 0);
    } else if (event.key === "End") {
      event.preventDefault();
      moveTo(cards, cards.length - 1);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      card.click();
    }
  }

  function onCardClick(event) {
    const card = event.target.closest && event.target.closest(".objective-card");
    if (!card) return;
    const cards = ensureRoving(listOf(card));
    cards.forEach(function (element) {
      element.setAttribute("tabindex", element === card ? "0" : "-1");
    });
  }

  // ------------------------------------------------------- panel + window

  function syncPanel() {
    const panel = document.getElementById("details-panel");
    if (!panel) return;
    const toggle = panel.querySelector(".panel-toggle");
    if (!toggle) return;
    toggle.setAttribute("aria-expanded", panel.classList.contains("collapsed") ? "false" : "true");
    toggle.setAttribute("aria-controls", "objective-details");
  }

  function onWindowClose(event) {
    const id = event && event.detail ? event.detail.id : "";
    if (!hostId || String(id) !== hostId) return;
    dispose();
  }

  // ------------------------------------------------------------- lifecycle

  function dispose() {
    document.removeEventListener("keydown", trapTab, true);
    document.removeEventListener("keydown", onListKeydown);
    document.removeEventListener("keydown", onTablistKeydown);
    document.removeEventListener("click", onCardClick, true);
    document.removeEventListener("gb-window-close", onWindowClose);
    if (modalObserver) modalObserver.disconnect();
    if (panelObserver) panelObserver.disconnect();
    modalObserver = null;
    panelObserver = null;
    layers.length = 0;
  }

  if (window.__gbGoalsA11y && typeof window.__gbGoalsA11y.dispose === "function") {
    window.__gbGoalsA11y.dispose();
  }
  window.__gbGoalsA11y = { dispose: dispose };

  document.addEventListener("keydown", trapTab, true);
  document.addEventListener("keydown", onListKeydown);
  document.addEventListener("keydown", onTablistKeydown);
  document.addEventListener("click", onCardClick, true);
  document.addEventListener("gb-window-close", onWindowClose);

  const host = modalHost();
  if (host) {
    modalObserver = new MutationObserver(enhanceModal);
    modalObserver.observe(host, { childList: true });
    enhanceModal();
  }

  const panel = document.getElementById("details-panel");
  if (panel) {
    panelObserver = new MutationObserver(syncPanel);
    panelObserver.observe(panel, { attributes: true, attributeFilter: ["class"] });
  }

  syncPanel();
  syncViewTabs();
  ensureRoving(document.getElementById("objectives-list"));
  ensureRoving(document.querySelector(".goals-app .objectives-grid"));

  Object.assign(app, {
    openLayer: openLayer,
    closeLayer: closeLayer,
    closeTop: closeTop,
    isDialogOpen: isDialogOpen,
    closeDialog: closeDialog,
    syncViewTabs: syncViewTabs,
    ensureRoving: ensureRoving,
    disposeA11y: dispose,
  });
})(window.__gbGoals = window.__gbGoals || {});
