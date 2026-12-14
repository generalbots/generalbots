"use strict";
(function () {
  function isFullyVisible(container, el, reservedRight) {
    var c = container.getBoundingClientRect();
    var r = el.getBoundingClientRect();
    // #3613 — the pinned overflow chevron paints over the trailing edge, so a
    // command that reaches into its width is not visible to a tap.
    var limit = c.right + 1 - (reservedRight || 0);
    return r.left >= c.left - 1 && r.right <= limit;
  }

  function textOf(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  // #3825 — hidden inputs only hold the colour values; they are not actions.
  // Never turn storage fields into menu entries, and never invent a generic
  // "Command" label when an element has no accessible name.
  function isStorageField(el) {
    if (!el || String(el.tagName || "").toLowerCase() !== "input") return false;
    var type = String(el.getAttribute("type") || el.type || "text").toLowerCase();
    return type === "hidden";
  }

  function isEligible(el) {
    if (!el || el.hidden) return false;
    if (el.classList && el.classList.contains("toolbar-overflow-btn")) return false;
    return !isStorageField(el) && !(el.getAttribute && el.getAttribute("type") === "hidden");
  }

  function labelFor(el) {
    var label = textOf(el.getAttribute("aria-label")) ||
      textOf(el.getAttribute("title")) || textOf(el.getAttribute("data-gb-field"));
    if (label) return label;
    if (typeof window.gbT === "function") {
      var keys = [
        el.getAttribute("data-i18n-aria-label"),
        el.getAttribute("data-i18n-title")
      ];
      for (var i = 0; i < keys.length; i += 1) {
        if (!keys[i]) continue;
        var translated = textOf(window.gbT(keys[i], ""));
        if (translated && translated !== keys[i]) return translated;
      }
    }
    return textOf(el.textContent);
  }

  function actionableElements(container) {
    return Array.prototype.slice
      .call(
        container.querySelectorAll(
          "button, select, input, label.sheet-color, [role='button']"
        )
      )
      .filter(isEligible);
  }

  function disabledReason(el) {
    var disabled = el.disabled === true ||
      (el.getAttribute && el.getAttribute("aria-disabled") === "true");
    if (!disabled) return "";
    return textOf(el.getAttribute && el.getAttribute("data-disabled-reason")) ||
      (typeof window.gbT === "function"
        ? window.gbT("status-unavailable", "Unavailable")
        : "Unavailable");
  }

  function menuEntries(menu) {
    return Array.prototype.slice.call(menu.querySelectorAll('.tb-overflow-item[role="menuitem"]'));
  }

  function focusMenuEntry(menu, index) {
    var entries = menuEntries(menu);
    if (!entries.length) return;
    try { entries[(index + entries.length) % entries.length].focus(); } catch (e) { /* focus is best effort */ }
  }

  function isTypeControl(el) {
    return !!el && (el.id === "fontFamilySelect" || el.id === "fontSizeInput");
  }

  function emitChange(el) {
    var ev;
    if (typeof Event === "function") {
      ev = new Event("change", { bubbles: true });
    } else {
      ev = { type: "change", bubbles: true, target: el, preventDefault: function () {}, stopPropagation: function () {} };
    }
    el.dispatchEvent(ev);
  }

  function closeTypePanel(menu, focusButton) {
    if (!menu) return;
    var panel = menu.querySelector(".sheet-type-panel");
    if (panel && panel.parentNode) panel.parentNode.removeChild(panel);
    menu.__tbPanelOpen = false;
    if (focusButton && menu.__tbBtn) {
      try { menu.__tbBtn.focus(); } catch (e) { /* focus is best effort */ }
    }
  }

  // #3823 — the phone rows hide the real #fontFamilySelect/#fontSizeInput, so
  // scrolling/focusing them after closing the menu did nothing. Open a visible
  // editor inside the menu instead, reuse the real control's value and fire its
  // change handler once so the selected range receives the format.
  function openTypePanel(menu, source) {
    closeTypePanel(menu);
    var tag = (source.tagName || "").toLowerCase();
    var label = labelFor(source);
    var panel = document.createElement("div");
    panel.className = "sheet-type-panel";
    panel.setAttribute("role", "group");
    panel.setAttribute("aria-label", label);

    var heading = document.createElement("div");
    heading.className = "sheet-type-label";
    heading.textContent = label;
    panel.appendChild(heading);

    var editor;
    var status = document.createElement("div");
    status.className = "sheet-type-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    if (tag === "select") {
      editor = document.createElement("select");
      editor.className = "sheet-type-editor";
      editor.setAttribute("aria-label", label);
      var optionSource = source.options || source.querySelectorAll("option");
      Array.prototype.forEach.call(optionSource, function (opt) {
        var clone = document.createElement("option");
        clone.setAttribute("value", opt.value || "");
        clone.textContent = opt.textContent;
        if ((opt.value || "") === (source.value || "")) clone.setAttribute("selected", "selected");
        editor.appendChild(clone);
      });
      editor.value = source.value || "";
      editor.addEventListener("change", function () {
        source.value = editor.value;
        emitChange(source);
        status.textContent = (typeof window.gbT === "function" ? window.gbT("sheet-format-applied", "Applied") : "Applied");
        status.setAttribute("data-state", "ok");
      });
      panel.appendChild(editor);
    } else {
      editor = document.createElement("input");
      editor.className = "sheet-type-editor";
      editor.type = "text";
      editor.setAttribute("inputmode", "decimal");
      editor.setAttribute("aria-label", label);
      editor.value = source.value || "";
      panel.appendChild(editor);

      var apply = document.createElement("button");
      apply.type = "button";
      apply.className = "sheet-type-apply";
      apply.textContent = (typeof window.gbT === "function" ? window.gbT("action-apply", "Apply") : "Apply");
      apply.addEventListener("click", function () {
        var text = String(editor.value == null ? "" : editor.value).trim().toLowerCase();
        var match = text.match(/(\d+(?:\.\d+)?)/);
        var size = match ? Math.round(parseFloat(match[1]) * 100) / 100 : null;
        if (size == null || !isFinite(size) || size < 1 || size > 200) {
          editor.setAttribute("aria-invalid", "true");
          status.textContent = (typeof window.gbT === "function" ? window.gbT("sheet-font-size-error", "Enter a size from 1 to 200.") : "Enter a size from 1 to 200.");
          status.setAttribute("data-state", "error");
          return;
        }
        editor.removeAttribute("aria-invalid");
        editor.value = String(size);
        source.value = String(size);
        emitChange(source);
        status.textContent = (typeof window.gbT === "function" ? window.gbT("sheet-format-applied", "Applied") : "Applied");
        status.setAttribute("data-state", "ok");
      });
      panel.appendChild(apply);
    }

    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "sheet-type-cancel";
    cancel.textContent = (typeof window.gbT === "function" ? window.gbT("action-cancel", "Cancel") : "Cancel");
    cancel.addEventListener("click", function () {
      closeTypePanel(menu, true);
    });
    panel.appendChild(cancel);
    panel.appendChild(status);

    panel.addEventListener("click", function (ev) { ev.stopPropagation(); });
    panel.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        closeTypePanel(menu, true);
      }
    });

    menu.insertBefore(panel, menu.firstChild);
    menu.__tbPanelOpen = true;
    try {
      editor.focus();
      if (tag === "select" && typeof editor.showPicker === "function") editor.showPicker();
      else if (tag !== "select" && typeof editor.select === "function") editor.select();
    } catch (e) { /* picker/focus availability differs by browser */ }
  }

  function positionMenu(menu, btn) {
    var r = btn.getBoundingClientRect();
    var width = menu.offsetWidth || Math.min(320, Math.max(180, window.innerWidth - 16));
    var left = Math.min(Math.max(8, r.right - width), Math.max(8, window.innerWidth - width - 8));
    var top = Math.max(8, Math.min(r.bottom + 4, window.innerHeight - 48));
    menu.style.top = top + "px";
    menu.style.left = left + "px";
  }

  function menuSources(container) {
    var sources = [container];
    if (container.classList.contains("sheet-toolbar-row-main") &&
        window.matchMedia && window.matchMedia("(max-width: 760px)").matches) {
      var formatRow = document.querySelector("#sheet-app .sheet-toolbar-row-format");
      if (formatRow) sources.push(formatRow);
    }
    return sources;
  }

  function buildMenu(container, menu) {
    menu.innerHTML = "";
    menu.__tbPanelOpen = false;
    var btn = menu.__tbBtn;
    var reservedRight = btn && btn.classList.contains("visible")
      ? btn.getBoundingClientRect().width + 8
      : 0;
    var items = menuSources(container).reduce(function (all, source) {
      var candidates = actionableElements(source);
      if (source !== container) {
        // The phone format row is display:none, so its rects are all zero.
        // Those commands are intentionally reachable through this menu.
        return all.concat(candidates);
      }
      return all.concat(candidates.filter(function (el) {
        return !isFullyVisible(container, el, reservedRight);
      }));
    }, []);
    var rendered = 0;
    items.forEach(function (orig) {
      // #3825 — a storage field or an unnamed decoration is not a discoverable
      // command. Skip it instead of showing an inert "Command" row.
      var label = labelFor(orig);
      if (!label) return;
      var tag = (orig.tagName || "").toLowerCase();
      var reason = disabledReason(orig);
      var entry = document.createElement("button");
      entry.type = "button";
      entry.className = "tb-overflow-item";
      entry.setAttribute("role", "menuitem");
      entry.tabIndex = -1;
      entry.setAttribute("data-source-tag", tag);
      entry.setAttribute("data-source-id", orig.id || orig.getAttribute("data-gb-color-for") || "");
      entry.setAttribute("data-command-label", label);
      entry.textContent = label;
      if (reason) {
        entry.setAttribute("aria-disabled", "true");
        entry.classList.add("tb-overflow-disabled");
        entry.title = label + " — " + reason;
        var reasonEl = document.createElement("span");
        reasonEl.className = "tb-overflow-reason";
        reasonEl.textContent = reason;
        entry.appendChild(reasonEl);
      }
      entry.addEventListener("click", function (ev) {
        ev.preventDefault();
        ev.stopPropagation();
        if (reason) return;
        if (isTypeControl(orig)) {
          // #3823 — never close the menu or focus the hidden original. Keep the
          // menu open so the next typography command is still reachable.
          openTypePanel(menu, orig);
          return;
        }
        closeAllMenus();
        try {
          orig.scrollIntoView({ block: "nearest", inline: "center" });
        } catch (e) { window.gbLogError ? gbLogError(e, "buildMenu") : console.error("buildMenu", e); }
        if (tag === "button" || orig.getAttribute("role") === "button") {
          orig.click();
        } else if (tag === "select" || tag === "input" || tag === "label") {
          try {
            orig.focus();
          } catch (e) { window.gbLogError ? gbLogError(e, "buildMenu") : console.error("buildMenu", e); }
          if (tag !== "select") {
            try {
              orig.click();
            } catch (e) { window.gbLogError ? gbLogError(e, "buildMenu") : console.error("buildMenu", e); }
          }
        } else {
          orig.click();
        }
      });
      menu.appendChild(entry);
      rendered += 1;
    });
    if (!rendered) {
      var empty = document.createElement("div");
      empty.className = "tb-overflow-item";
      empty.textContent = (typeof window.gbT === "function" ? window.gbT("sheet-overflow-empty", "No hidden commands") : "No hidden commands");
      empty.setAttribute("aria-disabled", "true");
      menu.appendChild(empty);
    }
  }

  function closeAllMenus(except) {
    document.querySelectorAll(".toolbar-overflow-menu").forEach(function (m) {
      if (m !== except) {
        m.hidden = true;
        var btn = m.__tbBtn;
        if (btn) btn.setAttribute("aria-expanded", "false");
      }
    });
  }

  function ensureOverflow(container) {
    if (!container || container.__tbOverflowInit) return;
    container.__tbOverflowInit = true;
    if (getComputedStyle(container).position === "static") {
      container.style.position = "relative";
    }
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "toolbar-overflow-btn";
    btn.setAttribute("aria-label", (typeof window.gbT === "function" ? window.gbT("sheet-overflow-more", "More commands") : "More commands"));
    btn.setAttribute("title", (typeof window.gbT === "function" ? window.gbT("sheet-overflow-more", "More commands") : "More commands"));
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-expanded", "false");
    btn.innerHTML =
      '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><polyline points="9 6 15 12 9 18"></polyline><polyline points="4 6 10 12 4 18"></polyline></svg>';
    var menu = document.createElement("div");
    menu.className = "toolbar-overflow-menu";
    menu.hidden = true;
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", btn.getAttribute("aria-label"));
    menu.__tbBtn = btn;
    document.body.appendChild(menu);
    container.appendChild(btn);

    function update() {
      var eligible = menuSources(container).some(function (source) {
        return actionableElements(source).length > 0;
      });
      var overflow = eligible && (container.scrollWidth > container.clientWidth + 1 ||
        menuSources(container).length > 1);
      btn.classList.toggle("visible", overflow);
      if (!overflow) {
        menu.hidden = true;
        btn.setAttribute("aria-expanded", "false");
      }
    }

    btn.addEventListener("click", function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      var open = !menu.hidden;
      closeAllMenus(menu);
      if (open) {
        closeTypePanel(menu);
        menu.hidden = true;
        btn.setAttribute("aria-expanded", "false");
        return;
      }
      buildMenu(container, menu);
      menu.hidden = false;
      positionMenu(menu, btn);
      btn.setAttribute("aria-expanded", "true");
      focusMenuEntry(menu, 0);
    });

    menu.addEventListener("keydown", function (ev) {
      var entries = menuEntries(menu);
      var current = entries.indexOf(document.activeElement);
      var next;
      switch (ev.key) {
        case "ArrowDown": next = current < 0 ? 0 : current + 1; break;
        case "ArrowUp": next = current < 0 ? entries.length - 1 : current - 1; break;
        case "Home": next = 0; break;
        case "End": next = entries.length - 1; break;
        case "Escape":
          ev.preventDefault();
          ev.stopPropagation();
          closeTypePanel(menu);
          menu.hidden = true;
          btn.setAttribute("aria-expanded", "false");
          try { btn.focus(); } catch (e) { /* focus is best effort */ }
          return;
        case "Tab":
          menu.hidden = true;
          btn.setAttribute("aria-expanded", "false");
          try { btn.focus(); } catch (e) { /* focus is best effort */ }
          return;
        default:
          return;
      }
      if (!entries.length) return;
      ev.preventDefault();
      ev.stopPropagation();
      focusMenuEntry(menu, next);
    });

    container.addEventListener("scroll", function () {
      if (!menu.hidden && !menu.__tbPanelOpen) buildMenu(container, menu);
    });
    window.addEventListener("resize", update);
    if (typeof ResizeObserver !== "undefined") {
      new ResizeObserver(update).observe(container);
    }
    document.addEventListener("click", function () {
      closeAllMenus();
    });
    menu.addEventListener("click", function (ev) {
      ev.stopPropagation();
    });
    update();
    setTimeout(update, 50);
    setTimeout(update, 300);
  }

  function init() {
    var roots = document.querySelectorAll(".sheet-toolbar-row, .sheet-toolbar-row .toolbar-center");
    Array.prototype.forEach.call(roots, ensureOverflow);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
  window.__sheetToolbarOverflowInit = init;
})();
