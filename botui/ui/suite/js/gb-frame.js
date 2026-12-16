"use strict";
/*
 * General Bots — shared application frame (#3658). See css/gb-frame.css.
 *
 * The frame is the Assistant rail/panel contract extracted for apps that own a
 * destination rail (XRM, People, HR and Settings). It keeps ONE navigation
 * model: the rail when the frame is wide, a select when it is compact, and the
 * app's own activate() for both. The frame never replaces an app's views, its
 * unsaved state or its scroll position — adopt() labels the existing slots.
 *
 * Usage:
 *   const frame = GBFrame.adopt(root, {
 *     rail: ".xrm-tabs", header: ".xrm-header", views: ".xrm-view",
 *     select: ".xrm-mobile-nav", persist: "xrm", activate: openXrmView
 *   });
 *
 * app specs and the auto-init live in js/gb-frame-apps.js.
 */
(function (global) {
  if (global.GBFrame) return;

  // Mirrors css/gb-frame.css; the regression test compares both.
  var CONTRACT = {
    inset: 6,
    gap: 6,
    railWidth: 264,
    railCollapsed: 48,
    compactAt: 900,
    storagePrefix: "gb-frame:",
    storageKey: "rail-collapsed",
  };

  function t(key, fallback) {
    if (typeof global.gbT === "function") return global.gbT(key, fallback);
    return fallback;
  }

  function text(el) {
    return String((el && el.textContent) || "").replace(/\s+/g, " ").trim();
  }

  function listOf(value) {
    return Array.prototype.slice.call(value || []);
  }
  function qs(scope, selector) {
    if (!scope || !selector || typeof scope.querySelector !== "function") return null;
    try {
      return scope.querySelector(selector);
    } catch (e) {
      return null;
    }
  }

  function qsa(scope, selector) {
    if (!scope || !selector || typeof scope.querySelectorAll !== "function") return [];
    try {
      return listOf(scope.querySelectorAll(selector));
    } catch (e) {
      return [];
    }
  }

  function make(doc, tag, className) {
    var el = doc.createElement(tag);
    if (className) el.className = className;
    return el;
  }

  function addClass(el, name) {
    if (el && el.classList) el.classList.add(name);
  }

  function hasAttr(el, name) {
    if (!el) return false;
    if (typeof el.hasAttribute === "function") return el.hasAttribute(name);
    return typeof el.getAttribute === "function" && el.getAttribute(name) !== null;
  }

  function directChildByClass(root, className) {
    var children = (root && root.children) || [];
    for (var i = 0; i < children.length; i += 1) {
      if ((" " + children[i].className + " ").indexOf(" " + className + " ") >= 0) return children[i];
    }
    return null;
  }

  function insertBefore(parent, child, before) {
    if (!parent) return child;
    if (typeof parent.insertBefore === "function") parent.insertBefore(child, before || null);
    else {
      var index = parent.children.indexOf(before);
      parent.children.splice(index < 0 ? 0 : index, 0, child);
      child.parentNode = parent;
    }
    return child;
  }

  function storage() {
    try {
      return global.localStorage || null;
    } catch (e) {
      return null;
    }
  }

  function readPersisted(id) {
    var store = storage();
    if (!store || !id) return false;
    try {
      return store.getItem(CONTRACT.storagePrefix + id + ":" + CONTRACT.storageKey) === "1";
    } catch (e) {
      return false;
    }
  }

  function writePersisted(id, collapsed) {
    var store = storage();
    if (!store || !id) return;
    try {
      store.setItem(CONTRACT.storagePrefix + id + ":" + CONTRACT.storageKey, collapsed ? "1" : "0");
    } catch (e) {
      /* A full or blocked store must not break navigation. */
    }
  }

  function measuredWidth(root) {
    var rect = typeof root.getBoundingClientRect === "function" ? root.getBoundingClientRect() : null;
    var width = rect && rect.width ? rect.width : 0;
    if (!width && root.clientWidth) width = root.clientWidth;
    return width;
  }
  function isCompactWidth(width) {
    return width > 0 && width <= CONTRACT.compactAt;
  }

  function viewOf(el) {
    if (!el || !el.getAttribute) return "";
    return el.getAttribute("data-gb-view") ||
      el.getAttribute("data-view") ||
      el.getAttribute("data-tab") ||
      String(el.getAttribute("href") || "").replace(/^#/, "");
  }

  function labelOf(el) {
    var label = qs(el, ".gb-frame-label");
    return text(label || el);
  }

  function markItems(doc, items) {
    listOf(items).forEach(function (item) {
      if (!item || !item.classList) return;
      addClass(item, "gb-frame-nav-item");
      var label = labelOf(item);
      if (label && !item.getAttribute("title")) item.setAttribute("title", label);
      if (!item.getAttribute("data-gb-glyph") && label) {
        item.setAttribute("data-gb-glyph", label.charAt(0).toUpperCase());
      }
      var hasIcon = !!item.getAttribute("data-gb-icon") || !!qs(item, "svg") || !!qs(item, "i");
      addClass(item, hasIcon ? "gb-frame-has-icon" : "gb-frame-no-icon");
      if (hasIcon) item.classList.remove("gb-frame-no-icon");
    });
  }

  function buildSelect(doc, items, label, options) {
    var select = make(doc, "select", "gb-frame-nav-select");
    select.setAttribute("aria-label", label);
    var opts = options || {};
    if (opts.id) select.id = opts.id;
    listOf(items).forEach(function (item) {
      var value = viewOf(item);
      if (!value || item.getAttribute("data-gb-frame-skip") !== null) return;
      var option = doc.createElement("option");
      option.value = value;
      option.textContent = labelOf(item);
      var i18nNode = typeof item.matches === "function" && item.matches("[data-i18n]")
        ? item : qs(item, "[data-i18n]");
      var i18n = i18nNode && i18nNode.getAttribute("data-i18n");
      if (i18n) option.setAttribute("data-i18n", i18n);
      select.appendChild(option);
    });
    return select;
  }

  function createToggle(doc) {
    var toggle = make(doc, "button", "gb-frame-toggle");
    toggle.setAttribute("type", "button");
    toggle.innerHTML =
      '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
      'stroke-width="1.7" aria-hidden="true"><path d="M3 3h18v18H3zM9 3v18"/></svg>';
    return toggle;
  }

  function mount(root, options) {
    if (!root) return null;
    var opts = options || {};
    var rail = qs(root, opts.rail || ".gb-frame-rail");
    var toggle = qs(root, opts.toggle || ".gb-frame-toggle");
    var select = qs(root, opts.select || ".gb-frame-nav-select");
    var items = opts.items ? listOf(opts.items) : qsa(rail, ".gb-frame-nav-item");
    var id = opts.persist || root.getAttribute("data-gb-frame") || root.getAttribute("data-gb-app") || "";
    var observer = null;

    root.classList.add("gb-frame");
    if (!hasAttr(root, "data-gb-frame")) root.setAttribute("data-gb-frame", "");

    var frame = {
      root: root,
      rail: rail,
      toggle: toggle,
      select: select,
      items: items,
      compact: false,
      collapsed: false,
      width: 0,
    };

    function render() {
      root.classList.toggle("is-compact", frame.compact);
      root.setAttribute("data-gb-frame-mode", frame.compact ? "compact" : "expanded");
      if (rail) {
        rail.hidden = frame.compact;
        rail.setAttribute("aria-hidden", frame.compact ? "true" : "false");
        if ("inert" in rail) rail.inert = frame.compact;
        rail.classList.toggle("is-collapsed", frame.collapsed);
        rail.setAttribute("data-gb-frame-collapsed", frame.collapsed ? "true" : "false");
      }
      if (select) {
        select.hidden = !frame.compact;
        select.tabIndex = frame.compact ? 0 : -1;
        select.setAttribute("aria-hidden", frame.compact ? "false" : "true");
      }
      if (toggle) {
        toggle.setAttribute("aria-expanded", frame.collapsed ? "false" : "true");
        toggle.setAttribute("aria-controls", rail && rail.id ? rail.id : "");
        var label = t("sidebar-toggle", "Toggle sidebar");
        toggle.setAttribute("aria-label", label);
        toggle.setAttribute("title", label);
        toggle.hidden = frame.compact;
      }
    }

    function ensureItemTitles() {
      if (!rail) return;
      listOf(frame.items).forEach(function (item) {
        if (item && !item.getAttribute("title")) item.setAttribute("title", labelOf(item));
      });
    }

    function setCollapsed(collapsed, options2) {
      frame.collapsed = !!collapsed;
      if (frame.collapsed) ensureItemTitles();
      render();
      var opts2 = options2 || {};
      if (id && !opts2.silent) writePersisted(id, frame.collapsed);
      if (opts2.restoreFocus && toggle) toggle.focus();
    }

    function setCompact(compact) {
      frame.compact = !!compact;
      render();
    }

    // One model: the rail's active item is what the compact select shows.
    function syncSelect() {
      if (!select) return;
      var current = null;
      listOf(frame.items).forEach(function (item) {
        if (current || !item.classList) return;
        if (item.classList.contains("is-active") || item.classList.contains("active")) current = item;
      });
      var value = current ? viewOf(current) : "";
      if (value && select.value !== value) select.value = value;
    }

    function onRailClick(event) {
      var target = event && event.target;
      while (target && target !== rail && target.classList) {
        if (target.classList.contains("gb-frame-nav-item")) {
          var value = viewOf(target);
          if (value && select) select.value = value;
          return;
        }
        target = target.parentNode;
      }
    }

    function measure() {
      frame.width = measuredWidth(root);
      setCompact(isCompactWidth(frame.width));
      syncSelect();
    }

    function onToggle() {
      setCollapsed(!frame.collapsed);
    }

    function onKeydown(event) {
      if (!event || event.key !== "Escape") return;
      if (!frame.collapsed && rail && rail.contains(event.target) && toggle) {
        event.preventDefault();
        setCollapsed(true, { restoreFocus: true });
      }
    }

    if (toggle) toggle.addEventListener("click", onToggle);
    if (rail) rail.addEventListener("click", onRailClick);
    root.addEventListener("keydown", onKeydown);
    if (typeof global.ResizeObserver === "function") {
      observer = new global.ResizeObserver(function () { measure(); });
      observer.observe(root);
    }
    if (typeof global.addEventListener === "function") {
      global.addEventListener("resize", measure);
    }

    frame.setCollapsed = setCollapsed;
    frame.setCompact = setCompact;
    frame.measure = measure;
    frame.ensureItemTitles = ensureItemTitles;
    frame.destroy = function () {
      if (toggle && typeof toggle.removeEventListener === "function") {
        toggle.removeEventListener("click", onToggle);
      }
      if (rail && typeof rail.removeEventListener === "function") {
        rail.removeEventListener("click", onRailClick);
      }
      if (typeof root.removeEventListener === "function") root.removeEventListener("keydown", onKeydown);
      if (typeof global.removeEventListener === "function") global.removeEventListener("resize", measure);
      if (observer) observer.disconnect();
    };

    setCollapsed(readPersisted(id), { silent: true });
    measure();
    return frame;
  }

  function adopt(root, options) {
    if (!root || !root.classList) return null;
    var opts = options || {};
    var doc = root.ownerDocument || global.document;
    var rail = qs(root, opts.rail || ".gb-frame-rail");
    // A swapped-in fragment may not carry its rail yet; the next swap retries.
    if (!rail) return null;

    var existing = root.__gbFrame;
    if (existing && existing.rail === rail) {
      markItems(doc, existing.items);
      existing.frame.measure();
      return existing;
    }
    if (existing && existing.destroy) existing.destroy();

    root.classList.add("gb-frame");
    addClass(rail, "gb-frame-rail");

    var content = qs(root, opts.content || ".gb-frame-content");
    var header = qs(root, opts.header || ".gb-frame-header");
    // A generated header survives a swapped rail so a moved command block is
    // never detached with it.
    if (!header && opts.headerFallback) header = directChildByClass(root, "gb-frame-header");
    var ownedHeader = false;
    if (!header && opts.headerFallback) {
      header = make(doc, "header", "gb-frame-header");
      ownedHeader = true;
      header.setAttribute("data-gb-frame-owned", "true");
      if (content && content.parentNode) insertBefore(content.parentNode, header, content);
      else root.appendChild(header);
    }
    addClass(header, "gb-frame-header");
    addClass(content, "gb-frame-content");

    listOf(qsa(root, opts.views || "")).forEach(function (view) {
      addClass(view, "gb-frame-view");
    });

    // Commands live in the header; destinations stay in the rail.
    var commands = qs(root, opts.commands || "");
    if (commands && header && !header.contains(commands)) header.appendChild(commands);

    var items = opts.items ? listOf(opts.items) : qsa(rail, opts.itemSelector || ".gb-frame-nav-item");
    markItems(doc, items);

    var select = qs(root, opts.select || ".gb-frame-nav-select");
    var ownedSelect = !select;
    if (!select) {
      var label = opts.navLabel || t("gb-frame-nav-label", "Navigation");
      select = buildSelect(doc, items, label, { id: opts.selectId });
      if (header) header.appendChild(select);
      else root.appendChild(select);
    }
    addClass(select, "gb-frame-nav-select");

    var toggle = qs(root, opts.toggle || ".gb-frame-toggle");
    var ownedToggle = !toggle;
    if (!toggle) {
      toggle = createToggle(doc);
      if (header) header.appendChild(toggle);
      else insertBefore(rail, toggle, rail.children[0] || null);
      var railId = rail.id;
      if (!railId) {
        railId = (opts.persist || "gb-frame") + "-rail";
        rail.id = railId;
      }
      toggle.setAttribute("aria-controls", railId);
    }

    var frame = mount(root, {
      rail: opts.rail,
      toggle: opts.toggle,
      select: opts.select,
      persist: opts.persist,
      items: items,
    });

    if (ownedSelect && typeof opts.activate === "function") {
      select.addEventListener("change", function () { opts.activate(select.value, root); });
    }

    var state = {
      frame: frame,
      rail: rail,
      header: header,
      select: select,
      toggle: toggle,
      items: items,
      ownedSelect: ownedSelect,
      destroy: function () {
        if (frame && frame.destroy) frame.destroy();
        if (ownedToggle && toggle && toggle.parentNode) toggle.parentNode.removeChild(toggle);
        if (ownedSelect && select && select.parentNode) select.parentNode.removeChild(select);
        // Keep an owned header that still carries the app's command block.
        if (ownedHeader && header && !header.children.length && header.parentNode) {
          header.parentNode.removeChild(header);
        }
        root.__gbFrame = null;
      },
    };
    root.__gbFrame = state;
    return state;
  }

  global.GBFrame = {
    contract: CONTRACT,
    mount: mount,
    adopt: adopt,
    isCompactWidth: isCompactWidth,
  };
})(window);
