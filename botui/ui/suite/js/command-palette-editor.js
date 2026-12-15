"use strict";

/*
 * #3787 — local editor commands for the command palette.
 *
 * Office toolbars are decorated with `data-gb-command="<app>.<verb>"` by
 * js/command-registry.js. Those controls are local editor actions, not server
 * catalog commands, so searching a toolbar label ("Bold", "Insert table",
 * "Attach file") used to fall through to an unrelated Sheet verb.
 *
 * Candidates retain the focused window and permission revision. Activation
 * checks both before forwarding the action to its decorated control.
 */
(function (window) {
  if (window.GBPaletteEditor) return;

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function appIdOf(commandId) {
    var id = String(commandId || "");
    var dot = id.indexOf(".");
    return dot === -1 ? id : id.slice(0, dot);
  }

  function appTitleOf(apps, appId) {
    var list = apps || [];
    for (var i = 0; i < list.length; i++) {
      if (list[i] && list[i].id === appId) return list[i].title || appId;
    }
    return appId;
  }

  function windowRoot(appId) {
    var doc = window.document;
    if (!doc || !appId) return null;
    var manager = window.WindowManager;
    if (!manager) return doc.getElementById("window-" + appId);
    var id = manager.activeWindowId;
    var record = (manager.openWindows || []).find(function (entry) { return entry.id === id; });
    if (!record || record.isMinimized || record.accessPlaceholder) return null;
    var root = doc.getElementById("window-" + id);
    if (!root || root.hidden || root.inert || root.getAttribute("aria-hidden") === "true") return null;
    var canonical = root.dataset && root.dataset.windowApp || record.appId;
    return canonical === appId ? root : null;
  }

  function registryEntry(commandId) {
    var registry = window.GBCommands;
    if (!registry || typeof registry.command !== "function") return null;
    return registry.command(commandId);
  }

  function labelOf(node, commandId) {
    var label = node.getAttribute("aria-label");
    if (label) return label;
    var entry = registryEntry(commandId);
    if (entry && entry.labelKey) {
      var fallback = entry.fallback || entry.labelKey;
      return typeof window.gbT === "function"
        ? window.gbT(entry.labelKey, fallback)
        : fallback;
    }
    var title = node.getAttribute("title");
    if (title) return String(title).replace(/\s*\([^)]*\)\s*$/, "");
    return commandId;
  }

  function shortcutOf(node, commandId) {
    var keys = node.getAttribute("aria-keyshortcuts");
    if (!keys) {
      var entry = registryEntry(commandId);
      keys = entry && entry.shortcut ? entry.shortcut : "";
    }
    var registry = window.GBCommands;
    if (keys && registry && typeof registry.shortcutText === "function") {
      return registry.shortcutText(keys);
    }
    return String(keys || "");
  }

  function isDisabled(node) {
    if (node.disabled === true) return true;
    if (node.getAttribute("aria-disabled") === "true") return true;
    return typeof node.hasAttribute === "function" && node.hasAttribute("disabled");
  }

  /*
   * Collect only the focused app's controls. An app filter that names another
   * app yields no local rows, so the palette never borrows Docs commands while
   * the user narrowed the list to Mail.
   */
  function collect(options) {
    var opts = options || {};
    var focused = String(opts.focused || "");
    var catalog = window.GBPaletteCatalog;
    if (!focused || (catalog && !catalog.canOffer(focused))) return [];
    if (opts.appFilter && opts.appFilter !== focused) return [];
    var root = windowRoot(focused);
    if (!root || typeof root.querySelectorAll !== "function") return [];

    var policyRevision = catalog && catalog.policyRevision();
    var nodes = root.querySelectorAll("[data-gb-command]");
    var seen = {};
    var rows = [];
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      var commandId = node.getAttribute("data-gb-command");
      if (!commandId || appIdOf(commandId) !== focused) continue;
      if (Object.prototype.hasOwnProperty.call(seen, commandId)) continue;
      seen[commandId] = true;
      rows.push({
        id: commandId,
        name: commandId,
        label: labelOf(node, commandId),
        shortcut: shortcutOf(node, commandId),
        disabled: isDisabled(node),
        appId: focused,
        appTitle: appTitleOf(opts.apps, focused),
        element: node,
        instance: root,
        policyRevision: policyRevision,
      });
    }
    return rows;
  }

  function rowHtml(row) {
    var shortcut = row.shortcut
      ? '<kbd class="gb-palette-keys">' + escapeHtml(row.shortcut) + "</kbd>"
      : "";
    return '<span class="gb-palette-label"><b>' + escapeHtml(row.title) + "</b>" +
      '<span class="gb-palette-app">' + escapeHtml(row.appTitle) + "</span></span>" +
      '<span class="gb-palette-kind" data-command="' + escapeHtml(row.id) + '">' +
      escapeHtml(row.id) + "</span>" + shortcut;
  }

  function stillCurrent(row) {
    var doc = window.document;
    if (!doc || !row || !row.element || !row.instance) return false;
    if (windowRoot(row.appId) !== row.instance) return false;
    if (doc.body && typeof doc.body.contains === "function" && !doc.body.contains(row.instance)) {
      return false;
    }
    if (typeof row.instance.contains !== "function" || !row.instance.contains(row.element)) {
      return false;
    }
    var catalog = window.GBPaletteCatalog;
    if (catalog && (catalog.focusedAppId() !== row.appId || !catalog.canOffer(row.appId) ||
        catalog.policyRevision() !== row.policyRevision)) return false;
    return true;
  }

  /*
   * True only when the captured control was clicked. A disabled control, a
   * closed window, a replaced instance or a switched app returns false and the
   * palette does not fall back to another command.
   */
  function run(row) {
    if (!row || row.disabled) return false;
    if (!stillCurrent(row)) {
      if (window.GBToasts) {
        var message = typeof window.gbT === "function"
          ? window.gbT("app-actions-unavailable", "Action unavailable") : "Action unavailable";
        window.GBToasts.show(message, row.title, "error");
      }
      return false;
    }
    var element = row.element;
    // The palette may stay open while the editor changes its own state; read
    // the control's current enabled state instead of trusting the snapshot.
    if (isDisabled(element)) return false;
    if (typeof element.click === "function") {
      element.click();
      return true;
    }
    var event = null;
    try {
      if (typeof window.Event === "function") {
        event = new window.Event("click", { bubbles: true });
      }
    } catch (error) {
      event = null;
    }
    if (!event) event = { type: "click", target: element, bubbles: true };
    if (typeof element.dispatchEvent === "function") {
      element.dispatchEvent(event);
      return true;
    }
    return false;
  }

  window.GBPaletteEditor = {
    collect: collect,
    rowHtml: rowHtml,
    run: run,
  };
})(window);
