"use strict";

/* #3538 — Fill menu equivalent of the fill handle.
 *
 * The menu works on the active range, previews copy versus series together
 * with the destination range, skips protected cells and applies each fill as
 * one undo action (the clipboard module records the bulk). */
(function (window) {
  var MENU_ID = "sheet-fill-menu";
  var btn = null;
  var menu = null;

  function t(key, fallback, params) {
    if (typeof window.gbT !== "function") return fallback;
    var value = window.gbT(key, fallback, params || {});
    return value == null ? fallback : String(value);
  }

  function selection() {
    return window.SheetAdvanced && typeof window.SheetAdvanced.getSelection === "function"
      ? window.SheetAdvanced.getSelection()
      : null;
  }

  function close() {
    if (menu && menu.parentNode) menu.parentNode.removeChild(menu);
    menu = null;
  }

  function planFor(direction, mode) {
    var sel = selection();
    if (!sel || !window.SheetClipboard || !window.SheetClipboard.fillPlan) return null;
    var targetRow = direction === "down" ? sel.endRow + 1 : sel.endRow;
    var targetCol = direction === "right" ? sel.endCol + 1 : sel.endCol;
    return window.SheetClipboard.fillPlan(targetRow, targetCol, mode);
  }

  function preview(direction, mode) {
    var sel = selection();
    if (!sel || !window.SheetClipboard || !window.SheetClipboard.previewFill) return null;
    var targetRow = direction === "down" ? sel.endRow + 1 : sel.endRow;
    var targetCol = direction === "right" ? sel.endCol + 1 : sel.endCol;
    return window.SheetClipboard.previewFill(targetRow, targetCol, mode);
  }

  function describe(direction, mode) {
    var view = preview(direction, mode);
    if (!view) return t("sheet-fill-empty", "Select a range first.");
    var base = window.SheetClipboard && window.SheetClipboard.describeFillPreview
      ? window.SheetClipboard.describeFillPreview(mode, view)
      : t("sheet-fill-preview", "{mode} to {range}", { mode: mode, range: view.range });
    var parts = [
      base,
      t("sheet-fill-cells", "{count} cells", { count: view.count })
    ];
    if (view.skipped.length) {
      parts.push(t("sheet-fill-protected", "{count} protected", { count: view.skipped.length }));
    }
    return parts.join(" · ");
  }

  function run(direction, mode) {
    var plan = planFor(direction, mode);
    if (!plan || !window.SheetClipboard.applyPlan) return;
    window.SheetClipboard.applyPlan(plan);
    close();
    var announce = document.querySelector(".sheet-a11y-live");
    if (announce) {
      announce.textContent = t("sheet-fill-applied", "Filled {range}.", { range: plan.range });
    }
  }

  function item(direction, mode, label) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "ss-fill-menu-item";
    button.textContent = label;
    // #3613 — pointerenter reaches pen/touch as well as the mouse; the focus
    // listener already covers keyboard, so the hint has no hover-only gap.
    button.addEventListener("pointerenter", function () { showPreview(direction, mode); });
    button.addEventListener("focus", function () { showPreview(direction, mode); });
    button.addEventListener("click", function () { run(direction, mode); });
    return button;
  }

  function showPreview(direction, mode) {
    var hint = menu ? menu.querySelector(".ss-fill-menu-hint") : null;
    if (hint) hint.textContent = describe(direction, mode);
  }

  function open() {
    close();
    var sel = selection();
    if (!sel) return;
    menu = document.createElement("div");
    menu.id = MENU_ID;
    menu.className = "ss-fill-menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", t("sheet-fill-menu", "Fill"));
    menu.appendChild(item("down", "copy", t("sheet-fill-down-copy", "Fill down · copy")));
    menu.appendChild(item("down", "series", t("sheet-fill-down-series", "Fill down · series")));
    menu.appendChild(item("right", "copy", t("sheet-fill-right-copy", "Fill right · copy")));
    menu.appendChild(item("right", "series", t("sheet-fill-right-series", "Fill right · series")));
    var hint = document.createElement("p");
    hint.className = "ss-fill-menu-hint";
    hint.setAttribute("role", "status");
    hint.setAttribute("aria-live", "polite");
    hint.textContent = t("sheet-fill-hint", "Choose an option to preview the destination range.");
    menu.appendChild(hint);
    document.body.appendChild(menu);
    var rect = btn.getBoundingClientRect();
    menu.style.top = (rect.bottom + 4) + "px";
    menu.style.left = Math.max(8, rect.left - 40) + "px";
    var first = menu.querySelector("button");
    if (first) first.focus();
    showPreview("down", "copy");
  }

  function ensureButton() {
    if (btn && btn.isConnected) return true;
    var group = document.querySelector(".sheet-toolbar-row-main .toolbar-center .toolbar-group");
    if (!group) return false;
    btn = document.createElement("button");
    btn.type = "button";
    btn.className = "btn-icon";
    btn.id = "fillMenuBtn";
    btn.textContent = t("sheet-fill-menu", "Fill");
    btn.title = t("sheet-fill-menu", "Fill");
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-expanded", "false");
    btn.addEventListener("click", function (event) {
      event.stopPropagation();
      if (menu) close();
      else open();
      btn.setAttribute("aria-expanded", menu ? "true" : "false");
    });
    group.appendChild(btn);
    document.addEventListener("pointerdown", function (event) {
      if (!menu) return;
      if (menu.contains(event.target) || event.target === btn) return;
      close();
      btn.setAttribute("aria-expanded", "false");
    });
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && menu) {
        event.preventDefault();
        close();
        btn.setAttribute("aria-expanded", "false");
        btn.focus();
      }
    });
    return true;
  }

  function wire() {
    if (!ensureButton()) setTimeout(wire, 250);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wire, { once: true });
  } else {
    wire();
  }

  window.SheetFillMenu = { open: open, close: close, ensure: ensureButton };
})(window);
