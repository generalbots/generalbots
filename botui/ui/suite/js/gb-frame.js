"use strict";
/*
 * General Bots — shared application frame (#3658). See css/gb-frame.css.
 *
 * The frame is the Assistant rail/panel contract extracted for apps that own a
 * destination rail (XRM today, People/HR/Settings next). It keeps ONE
 * navigation model: the rail when the frame is wide, a select when it is
 * compact, and the app's own activate() for both.
 *
 * Usage:
 *   const frame = GBFrame.mount(root, {
 *     rail: ".gb-frame-rail", toggle: ".gb-frame-toggle",
 *     select: ".gb-frame-nav-select", persist: "xrm"
 *   });
 *   const nav = GBFrame.bindNavigation(frame, {
 *     items: root.querySelectorAll("[data-view]"), select, viewAttribute: "data-view",
 *     onSelect: activate
 *   });
 *   nav.activate("deals");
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
    storageKey: "rail-collapsed"
  };

  function t(key, fallback) {
    if (typeof global.gbT === "function") return global.gbT(key, fallback);
    return fallback;
  }

  function text(el) {
    return String((el && el.textContent) || "").replace(/\s+/g, " ").trim();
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

  function mount(root, options) {
    if (!root) return null;
    var opts = options || {};
    var rail = root.querySelector(opts.rail || ".gb-frame-rail");
    var toggle = root.querySelector(opts.toggle || ".gb-frame-toggle");
    var select = root.querySelector(opts.select || ".gb-frame-nav-select");
    var id = opts.persist || root.getAttribute("data-gb-frame") || root.getAttribute("data-gb-app") || "";
    var observer = null;

    root.classList.add("gb-frame");
    if (!root.hasAttribute("data-gb-frame")) root.setAttribute("data-gb-frame", "");

    var frame = {
      root: root,
      rail: rail,
      toggle: toggle,
      select: select,
      compact: false,
      collapsed: false,
      width: 0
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

    function measure() {
      frame.width = measuredWidth(root);
      setCompact(isCompactWidth(frame.width));
    }

    function ensureItemTitles() {
      if (!rail) return;
      var items = rail.querySelectorAll(".gb-frame-nav-item");
      for (var i = 0; i < items.length; i += 1) {
        if (!items[i].getAttribute("title")) items[i].setAttribute("title", text(items[i]));
      }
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
      if (toggle) toggle.removeEventListener("click", onToggle);
      root.removeEventListener("keydown", onKeydown);
      global.removeEventListener("resize", measure);
      if (observer) observer.disconnect();
    };

    if (rail) {
      var items = rail.querySelectorAll(".gb-frame-nav-item");
      for (var i = 0; i < items.length; i += 1) items[i].classList.add("gb-frame-nav-item");
    }
    setCollapsed(readPersisted(id), { silent: true });
    measure();
    return frame;
  }

  function bindNavigation(frame, options) {
    if (!frame) return null;
    var opts = options || {};
    var attr = opts.viewAttribute || "data-gb-view";
    var select = frame.select || opts.select || null;
    var rail = frame.rail;
    var items = opts.items || (rail ? rail.querySelectorAll("." + (opts.itemClass || "gb-frame-nav-item")) : []);
    items = Array.prototype.slice.call(items);

    function viewOf(el) {
      return el.getAttribute(attr) || "";
    }

    function activate(view) {
      var selected = null;
      items.forEach(function (item) {
        var on = viewOf(item) === view;
        item.classList.toggle("is-active", on);
        item.classList.toggle("active", on);
        if (on) {
          item.setAttribute("aria-current", "page");
          selected = item;
        } else {
          item.removeAttribute("aria-current");
        }
      });
      if (select && view) select.value = view;
      if (selected && typeof opts.onSelect === "function") opts.onSelect(view, selected);
      return selected;
    }

    function selectedView() {
      if (select && select.value) return select.value;
      var current = items.filter(function (item) { return item.classList.contains("is-active"); })[0];
      return current ? viewOf(current) : "";
    }

    if (select) {
      select.addEventListener("change", function () { activate(select.value); });
    }
    items.forEach(function (item) {
      item.addEventListener("click", function () { activate(viewOf(item)); });
    });

    return {
      items: items,
      activate: activate,
      selectedView: selectedView,
      select: select
    };
  }

  global.GBFrame = {
    contract: CONTRACT,
    mount: mount,
    bindNavigation: bindNavigation,
    isCompactWidth: isCompactWidth
  };
})(window);
