"use strict";

/*
 * #3841 — the Sheets AI dialog was pinned to the range captured when it opened:
 * there was no "Alterar intervalo" action, no guidance while a new range was
 * being picked, and a second activation stacked a second control.
 *
 * This module keeps the panel bound to 01c_ai_request.js (same snapshot, same
 * stale rules) and adds a "Change range" control that opens an inline range
 * picker — grid drag or a typed A1 range — and rewrites the AI target live.
 * The request transport states (waiting, cancel, offline, retry) live in
 * 01g_ai_transport.js.
 */
(function () {
  var PANEL_ID = "ai-panel";
  var MODAL_PATH = "/suite/sheet/modals/ai";

  function report(error, context) {
    if (typeof window.gbLogError === "function") window.gbLogError(error, context);
    else if (window.console && typeof window.console.error === "function") window.console.error(error);
  }

  function label(key, fallback, params) {
    var text = fallback;
    try {
      var translate = typeof window._t === "function" ? window._t : window.gbT;
      if (typeof translate === "function") {
        var translated = translate(key, fallback, params || {});
        if (translated && translated !== key) text = String(translated);
      }
    } catch (error) {
      report(error, "sheet ai range i18n");
    }
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function sheetAi() {
    return window.SheetAI || null;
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

  function windowIdFor(node) {
    var api = sheetAi();
    if (api && typeof api.windowIdFor === "function") return api.windowIdFor(node);
    return "active";
  }

  function activeInstance() {
    var defaults = window.SheetDefaults || {};
    try {
      if (typeof defaults.getActiveSheetInstance === "function") return defaults.getActiveSheetInstance();
    } catch (error) {
      report(error, "sheet ai range instance");
    }
    return null;
  }

  /* The grid dispatches gb-sheet-selection document-wide; a picker in another
     workbook window must not steal that selection. */
  function ownsSelection(panel) {
    var inst = activeInstance();
    if (!inst || !inst.windowId) return true;
    return String(inst.windowId) === String(windowIdFor(panel) || "active");
  }

  function sensible(bounds) {
    var api = sheetAi();
    if (api && typeof api.sensible === "function") return api.sensible(bounds);
    return null;
  }

  function parseRef(ref) {
    var match = /^\$?([A-Za-z]+)\$?(\d+)$/.exec(String(ref || "").trim());
    if (!match) return null;
    var letters = match[1].toUpperCase();
    var column = 0;
    for (var i = 0; i < letters.length; i += 1) column = column * 26 + (letters.charCodeAt(i) - 64);
    var row = parseInt(match[2], 10);
    if (!row || column < 1) return null;
    return { row: row - 1, col: column - 1 };
  }

  function parseRange(text) {
    var parts = String(text || "").trim().split(":");
    if (!parts.length || parts.length > 2 || !parts[0]) return null;
    var start = parseRef(parts[0]);
    var end = parseRef(parts[1] || parts[0]);
    if (!start || !end) return null;
    return sensible({
      startRow: start.row,
      startCol: start.col,
      endRow: end.row,
      endCol: end.col,
    });
  }

  function pickerButton(marker, key, fallback) {
    var element = window.document.createElement("button");
    element.type = "button";
    element.className = "sheet-ai-picker-action";
    element.setAttribute("data-sheet-ai-" + marker, "1");
    element.textContent = label(key, fallback);
    element.setAttribute("data-i18n", key);
    return element;
  }

  /* ------------------------------------------------------------- panel tools */

  function ensureChangeButton(panel) {
    if (!panel) return null;
    var existing = panel.querySelector("[data-sheet-ai-change-range]");
    if (existing) return existing;
    var change = pickerButton("change-range", "sheet-ai-change-range", "Change range");
    change.className = "sheet-ai-change-range";
    change.setAttribute("aria-expanded", "false");
    var anchor = panel.querySelector("[data-sheet-ai-range]");
    var form = formOf(panel);
    if (anchor && anchor.parentNode === panel) panel.insertBefore(change, anchor.nextSibling);
    else if (form && form.parentNode === panel) panel.insertBefore(change, form);
    else panel.appendChild(change);
    return change;
  }

  function ensurePicker(panel) {
    var existing = panel.querySelector("[data-sheet-ai-picker]");
    if (existing) return existing;
    var box = window.document.createElement("div");
    box.className = "sheet-ai-picker";
    box.id = "sheet-ai-range-picker";
    box.setAttribute("data-sheet-ai-picker", "1");
    box.setAttribute("data-state", "picking");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", label("sheet-ai-change-range", "Change range"));

    var field = window.document.createElement("label");
    field.className = "sheet-ai-picker-field";
    var caption = window.document.createElement("span");
    caption.textContent = label("sheet-ai-change-range", "Change range");
    caption.setAttribute("data-i18n", "sheet-ai-change-range");
    var input = window.document.createElement("input");
    input.type = "text";
    input.className = "sheet-ai-picker-input";
    input.setAttribute("data-sheet-ai-range-input", "1");
    input.setAttribute("aria-label", label("sheet-ai-change-range", "Change range"));
    input.setAttribute("placeholder", "B2:D8");
    input.setAttribute("inputmode", "text");
    field.appendChild(caption);
    field.appendChild(input);
    box.appendChild(field);

    var hint = window.document.createElement("p");
    hint.className = "sheet-ai-picker-hint";
    hint.setAttribute("data-sheet-ai-range-hint", "1");
    hint.setAttribute("role", "status");
    hint.setAttribute("aria-live", "polite");
    box.appendChild(hint);

    var actions = window.document.createElement("div");
    actions.className = "sheet-ai-picker-actions";
    actions.appendChild(pickerButton("range-apply", "sheet-ai-range-use", "Use range"));
    actions.appendChild(pickerButton("range-cancel", "sheet-ai-range-cancel", "Cancel selection"));
    box.appendChild(actions);

    var change = panel.querySelector("[data-sheet-ai-change-range]");
    var form = formOf(panel);
    if (change && change.parentNode === panel) panel.insertBefore(box, change.nextSibling);
    else if (form && form.parentNode === panel) panel.insertBefore(box, form);
    else panel.appendChild(box);
    return box;
  }

  function setHint(box, key, fallback, params) {
    var hint = box && box.querySelector ? box.querySelector("[data-sheet-ai-range-hint]") : null;
    if (!hint) return;
    hint.textContent = label(key, fallback, params);
    hint.setAttribute("data-i18n", key);
  }

  /* ------------------------------------------------------------------ picker */

  function open(panelOrForm) {
    var form = panelOrForm && panelOrForm.tagName === "FORM" ? panelOrForm : formFrom(panelOrForm);
    var panel = panelOf(form);
    if (!form || !panel) return false;
    // Duplicate activation: the picker is per form and never stacks.
    if (form.__sheetAiPicking || panel.querySelector("[data-sheet-ai-picker]")) return false;
    var api = sheetAi();
    var snapshot = form.__sheetAiSnapshot;
    if (!snapshot && api && typeof api.capture === "function") {
      snapshot = api.capture(form);
      if (snapshot && typeof api.bind === "function") api.bind(form, snapshot);
    }
    if (!snapshot) return false;
    form.__sheetAiPicking = snapshot.selection || null;
    panel.setAttribute("data-sheet-ai-picking", "1");
    var box = ensurePicker(panel);
    var input = box.querySelector("[data-sheet-ai-range-input]");
    if (input) input.value = (snapshot.selection && snapshot.selection.range) || "";
    setHint(box, "sheet-ai-select-cells", "Select the cells on the sheet…");
    var change = panel.querySelector("[data-sheet-ai-change-range]");
    if (change) {
      change.disabled = true;
      change.setAttribute("disabled", "");
      change.setAttribute("aria-expanded", "true");
      change.setAttribute("aria-controls", "sheet-ai-range-picker");
    }
    return true;
  }

  function update(form, bounds) {
    var session = form && form.__sheetAiPicking;
    var snapshot = form && form.__sheetAiSnapshot;
    var api = sheetAi();
    if (!session || !snapshot || !api || typeof api.refresh !== "function") return false;
    var picked = sensible(bounds);
    if (!picked) return false;
    snapshot.selection = picked;
    var next = api.refresh(snapshot, form);
    if (!next) return false;
    snapshot.selection = next;
    if (typeof api.bind === "function") api.bind(form, snapshot);
    var winId = windowIdFor(form) || "active";
    if (api.pending) api.pending[winId] = snapshot;
    var panel = panelOf(form);
    var box = panel && panel.querySelector("[data-sheet-ai-picker]");
    var input = box && box.querySelector("[data-sheet-ai-range-input]");
    if (input) input.value = next.range;
    setHint(box, "sheet-ai-range-updated", "AI target updated to {range}", { range: next.range });
    if (box) box.setAttribute("data-state", "picked");
    return true;
  }

  function close(panelOrForm, restore) {
    var form = panelOrForm && panelOrForm.tagName === "FORM" ? panelOrForm : formFrom(panelOrForm);
    var panel = panelOf(form);
    if (!form || !panel || !form.__sheetAiPicking) return false;
    var previous = form.__sheetAiPicking;
    delete form.__sheetAiPicking;
    panel.removeAttribute("data-sheet-ai-picking");
    var box = panel.querySelector("[data-sheet-ai-picker]");
    if (box && box.parentNode) box.parentNode.removeChild(box);
    var change = panel.querySelector("[data-sheet-ai-change-range]");
    if (change) {
      change.disabled = false;
      change.removeAttribute("disabled");
      change.setAttribute("aria-expanded", "false");
      change.removeAttribute("aria-controls");
    }
    var api = sheetAi();
    var snapshot = form.__sheetAiSnapshot;
    if (restore && snapshot && previous && api && typeof api.bind === "function") {
      snapshot.selection = previous;
      api.bind(form, snapshot);
      if (api.pending) api.pending[windowIdFor(form) || "active"] = snapshot;
    }
    return true;
  }

  function applyTyped(form) {
    var panel = panelOf(form);
    var box = panel && panel.querySelector("[data-sheet-ai-picker]");
    var input = box && box.querySelector("[data-sheet-ai-range-input]");
    var bounds = parseRange(input && input.value);
    if (!bounds) {
      setHint(box, "sheet-ai-range-invalid", "Enter a valid range, such as B2:D8.");
      if (box) box.setAttribute("data-state", "invalid");
      return false;
    }
    if (!update(form, bounds)) return false;
    close(form, false);
    return true;
  }

  function onSelection(event) {
    var picked = sensible(event && event.detail);
    if (!picked) return;
    var panels = window.document.querySelectorAll("#" + PANEL_ID + "[data-sheet-ai-picking]");
    for (var i = 0; i < panels.length; i += 1) {
      var form = formOf(panels[i]);
      if (!form || !form.__sheetAiPicking) continue;
      if (!ownsSelection(panels[i])) continue;
      update(form, picked);
    }
  }

  /* ------------------------------------------------------------------ wiring */

  function onAfterSwap(event) {
    var detail = event && event.detail || {};
    var path = (detail.pathInfo && detail.pathInfo.requestPath) || detail.path || "";
    if (path !== MODAL_PATH) return;
    var target = detail.target || detail.elt;
    var panel = target && target.querySelector ? target.querySelector("#" + PANEL_ID) : null;
    if (!panel) panel = window.document.getElementById(PANEL_ID);
    if (!panel) return;
    ensureChangeButton(panel);
  }

  function onFocusIn(event) {
    var panel = panelOf(event && event.target);
    if (panel) ensureChangeButton(panel);
  }

  function onClick(event) {
    var target = event && event.target;
    if (!target || !target.closest) return;
    var panel = panelOf(target);
    if (!panel) return;
    var form = formOf(panel);
    var action = target.closest("[data-sheet-ai-change-range]") ? "open"
      : target.closest("[data-sheet-ai-range-apply]") ? "apply"
        : target.closest("[data-sheet-ai-range-cancel]") ? "cancel" : "";
    if (!action) return;
    if (event.preventDefault) event.preventDefault();
    if (action === "open") open(form);
    else if (action === "apply") applyTyped(form);
    else close(form, true);
  }

  function onKeydown(event) {
    if (!event || !event.target || !event.target.closest) return;
    if (!event.target.closest("[data-sheet-ai-range-input]")) return;
    if (event.key !== "Enter" && event.key !== "Escape") return;
    if (event.preventDefault) event.preventDefault();
    var form = formOf(panelOf(event.target));
    if (event.key === "Enter") {
      applyTyped(form);
      return;
    }
    // Escape in the picker closes the picker, not the whole assistant.
    if (event.stopPropagation) event.stopPropagation();
    if (event.stopImmediatePropagation) event.stopImmediatePropagation();
    close(form, true);
  }

  window.document.addEventListener("click", onClick, true);
  window.document.addEventListener("focusin", onFocusIn, true);
  window.document.addEventListener("keydown", onKeydown, true);
  window.document.addEventListener("gb-sheet-selection", onSelection);
  window.document.addEventListener("htmx:afterSwap", onAfterSwap);

  window.SheetAIRange = {
    open: open,
    close: close,
    update: update,
    apply: applyTyped,
    parse: parseRange,
    label: label,
  };
})();
