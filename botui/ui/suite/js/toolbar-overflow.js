"use strict";
/*
 * 3659 — one toolbar overflow implementation for Docs and Slides.
 *
 * Each app adapter declares its own toolbar roots, command selector and
 * localized keys. This module owns the pinned chevron, the hidden-command
 * menu, geometry checks and forwarding a single click to the original
 * command. Sheet keeps its richer type-panel variant.
 */
(function (window, document) {
  if (!window || !document || window.GBToolbarOverflow) return;

  var BTN_CLASS = "toolbar-overflow-btn";
  var MENU_CLASS = "toolbar-overflow-menu";
  var ITEM_CLASS = "tb-overflow-item";
  var CHEVRON =
    '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
    '<polyline points="9 6 15 12 9 18"></polyline><polyline points="4 6 10 12 4 18"></polyline></svg>';

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback || "");
    return fallback || "";
  }

  function textOf(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function labelFor(el) {
    return (
      textOf(el.getAttribute("aria-label")) ||
      textOf(el.getAttribute("title")) ||
      textOf(el.textContent) ||
      t("toolbar-overflow-command", "Command")
    );
  }

  function isStorageField(el) {
    if (!el || String(el.tagName || "").toLowerCase() !== "input") return false;
    var type = String(el.getAttribute("type") || el.type || "text").toLowerCase();
    return type === "hidden";
  }

  function actionableElements(container, options) {
    return Array.prototype.slice
      .call(container.querySelectorAll(options.commandSelector))
      .filter(function (el) {
        if (!el || el.hidden || isStorageField(el)) return false;
        return !(el.classList && el.classList.contains(BTN_CLASS));
      });
  }

  function isFullyVisible(container, el, reservedRight) {
    var c = container.getBoundingClientRect();
    var r = el.getBoundingClientRect();
    var limit = c.right + 1 - (reservedRight || 0);
    return r.left >= c.left - 1 && r.right <= limit;
  }

  function closeAllMenus(except) {
    document.querySelectorAll("." + MENU_CLASS).forEach(function (menu) {
      if (menu === except) return;
      menu.hidden = true;
      var btn = menu.__tbBtn;
      if (btn) btn.setAttribute("aria-expanded", "false");
    });
  }

  function buildMenu(container, menu, options) {
    menu.innerHTML = "";
    var btn = menu.__tbBtn;
    var reservedRight =
      options.reserveChevron && btn && btn.classList.contains("visible")
        ? btn.getBoundingClientRect().width + 8
        : 0;
    var items = actionableElements(container, options).filter(function (el) {
      return !isFullyVisible(container, el, reservedRight);
    });
    if (!items.length) {
      var empty = document.createElement("div");
      empty.className = ITEM_CLASS;
      empty.textContent = t(options.emptyKey, options.emptyFallback);
      empty.setAttribute("aria-disabled", "true");
      menu.appendChild(empty);
      return;
    }
    items.forEach(function (orig) {
      var tag = String(orig.tagName || "").toLowerCase();
      var entry = document.createElement("button");
      entry.type = "button";
      entry.className = ITEM_CLASS;
      entry.textContent = labelFor(orig);
      entry.addEventListener("click", function (ev) {
        ev.preventDefault();
        ev.stopPropagation();
        closeAllMenus();
        try {
          orig.scrollIntoView({ block: "nearest", inline: "center" });
        } catch (e) {
          window.gbLogError ? window.gbLogError(e, "buildMenu") : console.error("buildMenu", e);
        }
        if (tag === "button" || orig.getAttribute("role") === "button") {
          orig.click();
        } else if (tag === "select" || tag === "input" || tag === "label") {
          try {
            orig.focus();
          } catch (e) {
            window.gbLogError ? window.gbLogError(e, "buildMenu") : console.error("buildMenu", e);
          }
          if (tag !== "select") {
            try {
              orig.click();
            } catch (e) {
              window.gbLogError ? window.gbLogError(e, "buildMenu") : console.error("buildMenu", e);
            }
          }
        } else {
          orig.click();
        }
      });
      menu.appendChild(entry);
    });
  }

  function ensureOverflow(container, options) {
    if (!container || container.__tbOverflowInit) return;
    container.__tbOverflowInit = true;
    if (
      options.ensurePosition &&
      typeof window.getComputedStyle === "function" &&
      window.getComputedStyle(container).position === "static"
    ) {
      container.style.position = "relative";
    }

    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = BTN_CLASS;
    btn.setAttribute("aria-label", t(options.moreKey, options.moreFallback));
    btn.setAttribute("title", t(options.moreKey, options.moreFallback));
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-expanded", "false");
    btn.innerHTML = CHEVRON;

    var menu = document.createElement("div");
    menu.className = MENU_CLASS;
    menu.hidden = true;
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", btn.getAttribute("aria-label"));
    menu.__tbBtn = btn;

    document.body.appendChild(menu);
    container.appendChild(btn);

    function update() {
      var overflow = container.scrollWidth > container.clientWidth + 1;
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
        menu.hidden = true;
        btn.setAttribute("aria-expanded", "false");
        return;
      }
      buildMenu(container, menu, options);
      var r = btn.getBoundingClientRect();
      menu.style.top = Math.min(r.bottom + 4, window.innerHeight - 40) + "px";
      menu.style.left = Math.min(Math.max(8, r.right - 260), window.innerWidth - 268) + "px";
      menu.hidden = false;
      btn.setAttribute("aria-expanded", "true");
    });

    container.addEventListener("scroll", function () {
      if (!menu.hidden) buildMenu(container, menu, options);
    });
    window.addEventListener("resize", update);
    if (typeof window.ResizeObserver !== "undefined") {
      new window.ResizeObserver(update).observe(container);
    }
    if (!window.__gbToolbarOverflowDocBound) {
      window.__gbToolbarOverflowDocBound = true;
      document.addEventListener("click", function () {
        closeAllMenus();
      });
    }
    menu.addEventListener("click", function (ev) {
      ev.stopPropagation();
    });

    update();
    window.setTimeout(update, 50);
    window.setTimeout(update, 300);
  }

  function init(options) {
    if (!options || !options.roots || !options.commandSelector) return;
    Array.prototype.forEach.call(document.querySelectorAll(options.roots), function (container) {
      ensureOverflow(container, options);
    });
  }

  window.GBToolbarOverflow = {
    init: init,
    closeAll: closeAllMenus
  };
})(window, document);
