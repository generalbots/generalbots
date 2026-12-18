"use strict";
/*
 * 3659 — one instance-scoped toolbar overflow renderer.
 * Docs, Slides, Sheet and the business apps share this module. Each adapter
 * declares its roots, command selector and localized keys; js/toolbar-command.js
 * owns the command metadata (stable id, localized label, group, priority,
 * shortcut, checked state, permission, icon and disabled reason).
 *
 * The module owns the pinned chevron, the hidden-command menu, grouping,
 * priority order, arrow/Home/End/Escape/Tab navigation, focus return, the
 * reserved chevron width and one dispatch to the owning window. Observers are
 * released by destroy()/destroyAll().
 */
(function (window, document) {
  if (!window || !document || window.GBToolbarOverflow) return;

  var BTN_CLASS = "toolbar-overflow-btn";
  var MENU_CLASS = "toolbar-overflow-menu";
  var ITEM_CLASS = "tb-overflow-item";
  var GROUP_CLASS = "tb-overflow-group-label";
  var TC = window.GBToolbarCommands || {};
  var instanceCount = 0;
  var CHEVRON =
    '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
    '<polyline points="9 6 15 12 9 18"></polyline><polyline points="4 6 10 12 4 18"></polyline></svg>';

  function t(key, fallback) {
    if (TC.t) return TC.t(key, fallback);
    if (typeof window.gbT === "function") return window.gbT(key, fallback || "");
    return fallback || "";
  }

  function textOf(value) {
    return TC.textOf ? TC.textOf(value) : String(value == null ? "" : value);
  }

  function attr(el, name) {
    return TC.attr ? TC.attr(el, name) : "";
  }

  function tagName(el) {
    return TC.tagName ? TC.tagName(el) : "";
  }

  function hasClass(el, name) {
    return TC.hasClass ? TC.hasClass(el, name) : false;
  }

  function logError(error, where) {
    if (typeof window.gbLogError === "function") window.gbLogError(error, where);
    else if (window.console && window.console.error) window.console.error(where, error);
  }

  function slice(list) { return Array.prototype.slice.call(list || []); }

  function actionableElements(container, options) {
    return slice(container.querySelectorAll(options.commandSelector)).filter(function (el) {
      if (!el || el.hidden || (TC.isStorageField && TC.isStorageField(el))) return false;
      if (hasClass(el, BTN_CLASS)) return false;
      return !(TC.insideSearch && TC.insideSearch(el));
    });
  }

  function isFullyVisible(container, el, reservedRight) {
    var c = container.getBoundingClientRect();
    var r = el.getBoundingClientRect();
    return r.left >= c.left - 1 && r.right <= c.right + 1 - (reservedRight || 0);
  }

  function menuEntries(menu) {
    return slice(menu.querySelectorAll(
      '.tb-overflow-item[role="menuitem"], .tb-overflow-item[role="menuitemcheckbox"]'
    ));
  }

  function focusEntry(menu, index) {
    var entries = menuEntries(menu);
    if (!entries.length) return;
    try {
      entries[(index + entries.length) % entries.length].focus();
    } catch (error) {
      logError(error, "toolbar-overflow.focus");
    }
  }

  function closeTypePanel(menu, focusButton) {
    var options = menu.__tbOptions;
    if (options && typeof options.closeTypePanel === "function") {
      try {
        options.closeTypePanel(menu, focusButton);
      } catch (error) {
        logError(error, "toolbar-overflow.closeTypePanel");
      }
    }
    menu.__tbPanelOpen = false;
  }

  function closeMenu(menu, focusButton) {
    if (!menu) return;
    closeTypePanel(menu, false);
    menu.hidden = true;
    var btn = menu.__tbBtn;
    if (!btn) return;
    btn.setAttribute("aria-expanded", "false");
    if (focusButton) {
      try {
        btn.focus();
      } catch (error) {
        logError(error, "toolbar-overflow.focusButton");
      }
    }
  }

  function closeAllMenus(except) {
    slice(document.querySelectorAll("." + MENU_CLASS)).forEach(function (menu) {
      if (menu !== except) closeMenu(menu, false);
    });
  }

  function sourcesFor(container, options) {
    var sources = [container];
    if (typeof options.extraRoots === "function") {
      var extra = null;
      try {
        extra = options.extraRoots(container, options);
      } catch (error) {
        logError(error, "toolbar-overflow.extraRoots");
      }
      if (extra && extra.length) {
        slice(extra).forEach(function (source) {
          if (source && sources.indexOf(source) === -1) sources.push(source);
        });
      }
    }
    return sources;
  }

  /* .click() dispatches in the element's own document, so a command inside an
     iframe or secondary window runs exactly once in that window. */
  function dispatchCommand(orig) {
    var tag = tagName(orig);
    try {
      orig.scrollIntoView({ block: "nearest", inline: "center" });
    } catch (error) {
      logError(error, "toolbar-overflow.scrollIntoView");
    }
    try {
      if (tag === "select") orig.focus();
      else if (tag === "input" || tag === "label") { orig.focus(); orig.click(); }
      else orig.click();
    } catch (error) {
      logError(error, "toolbar-overflow.dispatch");
    }
  }

  function addGroupLabel(menu, meta) {
    var heading = document.createElement("div");
    heading.className = GROUP_CLASS;
    heading.setAttribute("role", "presentation");
    heading.textContent = meta.group.label;
    menu.appendChild(heading);
  }

  function buildEntry(menu, meta, index, options, rendered) {
    var entry = document.createElement("button");
    entry.type = "button";
    entry.className = ITEM_CLASS;
    entry.id = (menu.id || "tb-overflow-menu") + "-item-" + rendered;
    entry.setAttribute("role", meta.checked ? "menuitemcheckbox" : "menuitem");
    entry.tabIndex = -1;
    entry.setAttribute("data-command-id", meta.id);
    entry.setAttribute("data-command-label", meta.label);
    entry.setAttribute("data-command-priority", String(meta.priority));
    if (meta.group.id) entry.setAttribute("data-command-group", meta.group.id);
    if (meta.shortcut) entry.setAttribute("aria-keyshortcuts", meta.shortcut);
    entry.setAttribute("data-source-tag", tagName(meta.el));
    entry.setAttribute("data-source-id", TC.sourceIdOf ? TC.sourceIdOf(meta.el) : (meta.el.id || attr(meta.el, "data-gb-color-for") || ""));
    if (meta.checked) entry.setAttribute("aria-checked", "true");
    if (meta.icon) {
      var icon = document.createElement("span");
      icon.className = "tb-overflow-icon";
      icon.setAttribute("data-icon", meta.icon);
      icon.setAttribute("aria-hidden", "true");
      if (window.GBIcons && typeof window.GBIcons.html === "function") {
        icon.innerHTML = window.GBIcons.html(meta.icon, 16);
      }
      entry.appendChild(icon);
    }
    var label = document.createElement("span");
    label.className = "tb-overflow-label";
    label.textContent = meta.label;
    entry.appendChild(label);
    if (meta.checked) {
      var check = document.createElement("span");
      check.className = "tb-overflow-check";
      check.setAttribute("aria-hidden", "true");
      check.textContent = "\u2713";
      entry.appendChild(check);
    }
    if (meta.shortcut) {
      var keys = document.createElement("kbd");
      keys.className = "tb-overflow-shortcut";
      keys.textContent = TC.shortcutText ? TC.shortcutText(meta.shortcut) : meta.shortcut;
      keys.setAttribute("aria-hidden", "true");
      entry.appendChild(keys);
    }
    if (meta.disabled) {
      entry.setAttribute("aria-disabled", "true");
      entry.classList.add("tb-overflow-disabled");
      entry.title = meta.label + " \u2014 " + meta.reason;
      var reason = document.createElement("span");
      reason.className = "tb-overflow-reason";
      reason.textContent = meta.reason;
      entry.appendChild(reason);
    }
    entry.addEventListener("click", function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      if (meta.disabled) return;
      if (options.typePanel && typeof options.typeControl === "function" && options.typeControl(meta.el)) {
        if (typeof options.openTypePanel === "function") options.openTypePanel(menu, meta.el, options);
        return;
      }
      closeAllMenus();
      dispatchCommand(meta.el);
    });
    menu.appendChild(entry);
    return index + 1;
  }

  function buildMenu(container, menu, options) {
    menu.innerHTML = "";
    menu.__tbOptions = options;
    menu.__tbPanelOpen = false;
    var btn = menu.__tbBtn;
    var reservedRight = options.reserveChevron !== false && btn && btn.classList.contains("visible")
      ? btn.getBoundingClientRect().width + 8
      : 0;
    var candidates = [];
    var order = 0;
    sourcesFor(container, options).forEach(function (source) {
      actionableElements(source, options).forEach(function (el) {
        if (source !== container || !isFullyVisible(container, el, reservedRight)) {
          var meta = TC.metaOf ? TC.metaOf(el, order, options) : null;
          order += 1;
          if (meta && meta.label && (!TC.permitted || TC.permitted(el, options))) candidates.push(meta);
        }
      });
    });
    candidates.sort(function (a, b) {
      return a.priority - b.priority || a.index - b.index;
    });
    var rendered = 0;
    var lastGroup = null;
    candidates.forEach(function (meta) {
      if (options.groups !== false && meta.group && meta.group.id && meta.group.label && meta.group.id !== lastGroup) {
        addGroupLabel(menu, meta);
        lastGroup = meta.group.id;
      }
      rendered = buildEntry(menu, meta, meta.index, options, rendered);
    });
    if (!rendered) {
      var empty = document.createElement("div");
      empty.className = ITEM_CLASS;
      empty.textContent = t(options.emptyKey, options.emptyFallback);
      empty.setAttribute("aria-disabled", "true");
      menu.appendChild(empty);
    }
  }

  function positionMenu(menu, btn) {
    var r = btn.getBoundingClientRect();
    var width = menu.offsetWidth || Math.min(320, Math.max(180, window.innerWidth - 16));
    var left = Math.min(Math.max(8, r.right - width), Math.max(8, window.innerWidth - width - 8));
    var top = Math.max(8, Math.min(r.bottom + 4, window.innerHeight - 48));
    menu.style.top = top + "px";
    menu.style.left = left + "px";
  }

  function ensureOverflow(container, options) {
    if (!container || container.__tbOverflowInit) return;
    container.__tbOverflowInit = true;
    instanceCount += 1;
    container.__tbOverflowId = (container.id || options.app || "toolbar") + "-" + instanceCount;
    if (options.ensurePosition && typeof window.getComputedStyle === "function" &&
        window.getComputedStyle(container).position === "static") {
      container.style.position = "relative";
    }

    var btn = document.createElement("button");
    btn.type = "button";
    btn.id = "toolbar-overflow-btn-" + container.__tbOverflowId;
    btn.className = BTN_CLASS;
    btn.setAttribute("aria-label", t(options.moreKey, options.moreFallback));
    btn.setAttribute("title", t(options.moreKey, options.moreFallback));
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-expanded", "false");
    btn.innerHTML = CHEVRON;

    var menu = document.createElement("div");
    menu.id = "toolbar-overflow-menu-" + container.__tbOverflowId;
    menu.className = MENU_CLASS;
    menu.hidden = true;
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", btn.getAttribute("aria-label"));
    menu.__tbBtn = btn;
    menu.__tbContainer = container;
    menu.__tbOptions = options;
    btn.setAttribute("aria-controls", menu.id);
    btn.setAttribute("aria-owns", menu.id);

    document.body.appendChild(menu);
    container.appendChild(btn);

    function update() {
      var sources = sourcesFor(container, options);
      var eligible = sources.some(function (source) {
        return actionableElements(source, options).length > 0;
      });
      var collapsed = container.querySelector('.tb-overflow-collapsed');
      var overflow = eligible && (container.scrollWidth > container.clientWidth + 1 || !!collapsed || sources.length > 1);
      btn.classList.toggle("visible", overflow);
      if (!overflow) closeMenu(menu, false);
    }

    btn.addEventListener("click", function (ev) {
      ev.preventDefault();
      ev.stopPropagation();
      var open = !menu.hidden;
      closeAllMenus(menu);
      if (open) {
        closeMenu(menu, false);
        return;
      }
      buildMenu(container, menu, options);
      menu.hidden = false;
      positionMenu(menu, btn);
      btn.setAttribute("aria-expanded", "true");
      focusEntry(menu, 0);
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
          if (menu.__tbPanelOpen) closeTypePanel(menu, true);
          else closeMenu(menu, true);
          return;
        case "Tab":
          closeMenu(menu, true);
          return;
        default:
          return;
      }
      if (!entries.length) return;
      ev.preventDefault();
      ev.stopPropagation();
      focusEntry(menu, next);
    });

    container.addEventListener("scroll", function () {
      if (!menu.hidden && !menu.__tbPanelOpen) buildMenu(container, menu, options);
    });
    function onResize() { update(); }
    window.addEventListener("resize", onResize);
    var observer = null;
    if (typeof window.ResizeObserver !== "undefined") {
      observer = new window.ResizeObserver(update);
      observer.observe(container);
    }
    if (!window.__gbToolbarOverflowDocBound) {
      window.__gbToolbarOverflowDocBound = true;
      document.addEventListener("click", function () { closeAllMenus(); });
    }
    menu.addEventListener("click", function (ev) { ev.stopPropagation(); });

    container.__tbOverflowDestroy = function () {
      closeMenu(menu, false);
      if (observer && typeof observer.disconnect === "function") observer.disconnect();
      if (typeof window.removeEventListener === "function") window.removeEventListener("resize", onResize);
      if (menu.parentNode) menu.parentNode.removeChild(menu);
      if (btn.parentNode) btn.parentNode.removeChild(btn);
      container.__tbOverflowInit = false;
      container.__tbOverflowDestroy = null;
    };

    update();
    window.setTimeout(update, 50);
    window.setTimeout(update, 300);
  }

  function init(options) {
    if (!options || !options.roots || !options.commandSelector) return 0;
    var roots = typeof options.roots === "string" ? document.querySelectorAll(options.roots) : options.roots;
    var count = 0;
    slice(roots).forEach(function (container) {
      if (!container || container.__tbOverflowInit) return;
      ensureOverflow(container, options);
      count += 1;
    });
    return count;
  }

  function destroy(container) {
    if (!container || typeof container.__tbOverflowDestroy !== "function") return false;
    container.__tbOverflowDestroy();
    return true;
  }

  function destroyAll() {
    slice(document.querySelectorAll("." + MENU_CLASS)).forEach(function (menu) {
      if (menu.__tbContainer) destroy(menu.__tbContainer);
    });
  }

  function metrics(container) {
    if (!container) return null;
    var btn = container.querySelector("." + BTN_CLASS);
    var menu = null;
    slice(document.querySelectorAll("." + MENU_CLASS)).forEach(function (candidate) {
      if (candidate.__tbContainer === container) menu = candidate;
    });
    return {
      id: container.__tbOverflowId || "",
      visible: !!(btn && btn.classList.contains("visible")),
      expanded: !!(btn && btn.getAttribute("aria-expanded") === "true"),
      items: menu ? menuEntries(menu).length : 0,
      focusReturned: !!(btn && document.activeElement === btn)
    };
  }

  window.GBToolbarOverflow = {
    init: init,
    destroy: destroy,
    destroyAll: destroyAll,
    closeAll: closeAllMenus,
    preset: function (name) { return TC.preset ? TC.preset(name) : {}; },
    metrics: metrics,
    labelFor: function (el) { return TC.labelFor ? TC.labelFor(el) : textOf(el && el.textContent); }
  };
})(window, document);
