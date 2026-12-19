"use strict";
/*
 * 3659 — shared command metadata for the toolbar overflow module.
 *
 * One place reads a toolbar command's stable id, localized label, group,
 * priority, shortcut, checked state, permission, icon key and disabled reason.
 * Docs, Slides, Sheet and the business apps cannot drift apart on what a
 * command means or how it is announced.
 */
(function (window) {
  if (!window || window.GBToolbarCommands) return;

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback || "");
    return fallback || "";
  }

  function textOf(value) {
    return String(value == null ? "" : value).replace(/\s+/g, " ").trim();
  }

  function attr(el, name) {
    if (!el || typeof el.getAttribute !== "function") return "";
    return textOf(el.getAttribute(name));
  }

  function tagName(el) {
    return String((el && el.tagName) || "").toLowerCase();
  }

  function hasClass(el, name) {
    return !!(el && el.classList && el.classList.contains && el.classList.contains(name));
  }

  function logError(error, where) {
    if (typeof window.gbLogError === "function") window.gbLogError(error, where);
    else if (window.console && window.console.error) window.console.error(where, error);
  }

  function registryFor(id) {
    if (!id || !window.GBCommands || typeof window.GBCommands.command !== "function") return null;
    return window.GBCommands.command(id) || null;
  }

  function stableIdOf(el) {
    var direct = attr(el, "data-gb-command") || attr(el, "data-command-id");
    if (direct) return direct;
    if (el && el.id) return textOf(el.id);
    var attrs = [
      ["data-action", "action"],
      ["data-group-action", "group-action"],
      ["data-gb-color-for", "color-for"],
      ["data-view", "view"],
      ["data-verb", "verb"],
      ["name", "name"]
    ];
    for (var i = 0; i < attrs.length; i += 1) {
      var value = attr(el, attrs[i][0]);
      if (value) return attrs[i][1] + ":" + value;
    }
    var keys = ["data-i18n-aria-label", "data-i18n-title", "data-i18n"];
    for (var j = 0; j < keys.length; j += 1) {
      var key = attr(el, keys[j]);
      if (key) return "i18n:" + key;
    }
    var inherited = attr(el, "onclick");
    return inherited ? "onclick:" + inherited : "";
  }

  function labelFor(el) {
    var label = attr(el, "aria-label") || attr(el, "title") || attr(el, "data-gb-field");
    if (label) return label;
    var keys = [attr(el, "data-i18n-aria-label"), attr(el, "data-i18n-title"), attr(el, "data-i18n")];
    if (typeof window.gbT === "function") {
      for (var i = 0; i < keys.length; i += 1) {
        if (!keys[i]) continue;
        var translated = textOf(window.gbT(keys[i], ""));
        if (translated && translated !== keys[i]) return translated;
      }
    }
    var registration = registryFor(stableIdOf(el));
    if (registration) {
      var fallback = registration.tooltip || registration.fallback || registration.labelKey || "";
      var registered = textOf(t(registration.labelKey, fallback));
      if (registered && registered !== registration.labelKey) return registered;
    }
    return textOf(el.textContent);
  }

  function sourceIdOf(el) {
    if (!el) return "";
    var direct = el.id || attr(el, "data-gb-color-for");
    if (direct) return direct;
    var attrs = ["data-action", "data-group-action", "data-view", "data-verb", "name"];
    for (var i = 0; i < attrs.length; i += 1) {
      var value = attr(el, attrs[i]);
      if (value) return value;
    }
    var keys = ["data-i18n-aria-label", "data-i18n-title", "data-i18n"];
    for (var j = 0; j < keys.length; j += 1) {
      var key = attr(el, keys[j]);
      if (key) return key;
    }
    return attr(el, "onclick");
  }

  function isStorageField(el) {
    if (!el || tagName(el) !== "input") return false;
    return String(attr(el, "type") || el.type || "text").toLowerCase() === "hidden";
  }

  /* Search and the declared primary action are landmarks, not overflow items. */
  function insideSearch(el) {
    var node = el;
    while (node && node.nodeType !== 9) {
      if (hasClass(node, "grid-search")) return true;
      if (attr(node, "role") === "search") return true;
      if (attr(node, "data-gb-primary") === "true") return true;
      if (tagName(node) === "input" && String(attr(node, "type")).toLowerCase() === "search") return true;
      node = node.parentNode;
    }
    return false;
  }

  function groupOf(el, options) {
    var node = el;
    while (node && node.nodeType !== 9) {
      if (attr(node, "data-command-group")) {
        var id = attr(node, "data-command-group");
        return {
          id: id,
          label: attr(node, "data-command-group-label") ||
            ((options.groupLabels && options.groupLabels[id]) || "")
        };
      }
      if (hasClass(node, "toolbar-group") && attr(node, "data-i18n-aria-label")) {
        var key = attr(node, "data-i18n-aria-label");
        return { id: key, label: t(key, attr(node, "aria-label")) };
      }
      node = node.parentNode;
    }
    return { id: "", label: "" };
  }

  function metaOf(el, index, options) {
    var id = stableIdOf(el);
    var registration = registryFor(id);
    var declared = attr(el, "data-command-priority");
    var priority = declared === "" ? 100 + index : Number(declared);
    if (!isFinite(priority)) priority = 100 + index;
    var checked = attr(el, "data-gb-checked") === "true" ||
      attr(el, "aria-pressed") === "true" || attr(el, "aria-checked") === "true" ||
      el.checked === true;
    var disabled = el.disabled === true || attr(el, "aria-disabled") === "true";
    var reason = "";
    if (disabled) {
      reason = attr(el, "data-command-disabled-reason") || attr(el, "data-disabled-reason") ||
        attr(el, "data-gb-mobile-disabled-reason") || t("status-unavailable", "Unavailable");
    }
    return {
      el: el,
      index: index,
      id: id,
      label: labelFor(el),
      group: groupOf(el, options),
      priority: priority,
      shortcut: attr(el, "data-gb-shortcut") || attr(el, "data-command-shortcut") ||
        attr(el, "aria-keyshortcuts") || (registration && registration.shortcut) || "",
      checked: checked,
      disabled: disabled,
      reason: reason,
      permission: attr(el, "data-gb-permission"),
      icon: attr(el, "data-gb-icon") || (registration && registration.icon) || ""
    };
  }

  function permitted(el, options) {
    var permission = attr(el, "data-gb-permission");
    if (!permission) return true;
    var can = options.can || (window.GBPermissions && window.GBPermissions.can);
    if (typeof can !== "function") return true;
    try {
      return can(permission) !== false;
    } catch (error) {
      logError(error, "toolbar-command.can");
      return false;
    }
  }

  function shortcutText(shortcut) {
    if (window.GBCommands && typeof window.GBCommands.shortcutText === "function") {
      return window.GBCommands.shortcutText(shortcut);
    }
    return String(shortcut || "");
  }

  function preset(name) {
    var base = {
      app: name || "toolbar",
      layout: name || "compactRecord",
      rows: 1,
      commandSelector: "button, select, input, label, [role='button']",
      reserveChevron: true,
      ensurePosition: true,
      groups: true
    };
    if (name === "twoRowEditor") {
      base.rows = 2;
      base.twoRow = true;
    }
    return base;
  }

  window.GBToolbarCommands = {
    t: t,
    textOf: textOf,
    attr: attr,
    tagName: tagName,
    hasClass: hasClass,
    labelFor: labelFor,
    stableIdOf: stableIdOf,
    sourceIdOf: sourceIdOf,
    isStorageField: isStorageField,
    insideSearch: insideSearch,
    groupOf: groupOf,
    metaOf: metaOf,
    permitted: permitted,
    shortcutText: shortcutText,
    preset: preset
  };
})(window);
