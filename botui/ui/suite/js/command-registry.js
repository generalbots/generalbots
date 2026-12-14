"use strict";
/*
 * #3675 — shared toolbar command registry.
 *
 * One command id -> canonical label key + shortcut + tooltip. Apps keep their
 * own catalogue namespace (`docs-*`, `mail-*`), so a toolbar never borrows the
 * Paper (`paper-*`), Goals (`goals-*`) or Campaign (`campaign-*`) strings of
 * another app.
 *
 *  - labelKey   translation key for the visible label / aria-label
 *  - shortcut   ARIA keyshortcut syntax ("Control+B", alternatives separated
 *               by a space); empty when the command has no keyboard shortcut
 *  - tooltipKey translation key for the title; normally the label key, kept
 *               separate for commands whose tooltip is more descriptive
 *
 * Markup adds `data-gb-command="docs.bold"` and the registry keeps the title,
 * aria-label and aria-keyshortcuts in sync. Slides, Sheet and Paper still read
 * the shared `paper-*` keys — migrating them to their own command ids is the
 * documented follow-up for this issue.
 */
(function (window, document) {
  "use strict";

  if (!window || window.GBCommands) return;

  var COMMANDS = {
    "docs.toggle-sidebar": { labelKey: "docs-command-toggle-sidebar", shortcut: "", tooltipKey: "docs-command-toggle-sidebar" },
    "docs.undo": { labelKey: "docs-command-undo", shortcut: "Control+Z", tooltipKey: "docs-command-undo" },
    "docs.redo": { labelKey: "docs-command-redo", shortcut: "Control+Y Control+Shift+Z", tooltipKey: "docs-command-redo" },
    "docs.page-break": { labelKey: "docs-command-page-break", shortcut: "Control+Enter", tooltipKey: "docs-command-page-break" },
    "docs.bold": { labelKey: "docs-command-bold", shortcut: "Control+B", tooltipKey: "docs-command-bold" },
    "docs.italic": { labelKey: "docs-command-italic", shortcut: "Control+I", tooltipKey: "docs-command-italic" },
    "docs.underline": { labelKey: "docs-command-underline", shortcut: "Control+U", tooltipKey: "docs-command-underline" },
    "docs.strikethrough": { labelKey: "docs-command-strikethrough", shortcut: "", tooltipKey: "docs-command-strikethrough" },
    "docs.font-colour": { labelKey: "docs-command-font-colour", shortcut: "", tooltipKey: "docs-command-font-colour" },
    "docs.highlight": { labelKey: "docs-command-highlight", shortcut: "", tooltipKey: "docs-command-highlight" },
    "docs.align-left": { labelKey: "docs-command-align-left", shortcut: "", tooltipKey: "docs-command-align-left" },
    "docs.align-center": { labelKey: "docs-command-align-center", shortcut: "", tooltipKey: "docs-command-align-center" },
    "docs.align-right": { labelKey: "docs-command-align-right", shortcut: "", tooltipKey: "docs-command-align-right" },
    "docs.align-justify": { labelKey: "docs-command-align-justify", shortcut: "", tooltipKey: "docs-command-align-justify" },
    "docs.bulleted-list": { labelKey: "docs-command-bulleted-list", shortcut: "", tooltipKey: "docs-command-bulleted-list" },
    "docs.numbered-list": { labelKey: "docs-command-numbered-list", shortcut: "", tooltipKey: "docs-command-numbered-list" },
    "docs.insert-table": { labelKey: "docs-command-insert-table", shortcut: "", tooltipKey: "docs-command-insert-table" },
    "docs.insert-image": { labelKey: "docs-command-insert-image", shortcut: "", tooltipKey: "docs-command-insert-image" },
    "docs.insert-link": { labelKey: "docs-command-insert-link", shortcut: "", tooltipKey: "docs-command-insert-link" },
    "docs.ai-assistant": { labelKey: "docs-command-ai-assistant", shortcut: "", tooltipKey: "docs-command-ai-assistant" },
    "docs.activity": { labelKey: "docs-command-activity", shortcut: "", tooltipKey: "docs-command-activity" },
    "docs.versions": { labelKey: "docs-command-versions", shortcut: "", tooltipKey: "docs-command-versions" },
    "docs.comments": { labelKey: "docs-command-comments", shortcut: "", tooltipKey: "docs-command-comments" },
    "mail.bold": { labelKey: "mail-command-bold", shortcut: "Control+B", tooltipKey: "mail-command-bold" },
    "mail.italic": { labelKey: "mail-command-italic", shortcut: "Control+I", tooltipKey: "mail-command-italic" },
    "mail.underline": { labelKey: "mail-command-underline", shortcut: "Control+U", tooltipKey: "mail-command-underline" },
    "mail.bulleted-list": { labelKey: "mail-command-bulleted-list", shortcut: "", tooltipKey: "mail-command-bulleted-list" },
    "mail.numbered-list": { labelKey: "mail-command-numbered-list", shortcut: "", tooltipKey: "mail-command-numbered-list" },
    "mail.attach": { labelKey: "mail-command-attach", shortcut: "", tooltipKey: "mail-command-attach" },
    "mail.insert-link": { labelKey: "mail-command-insert-link", shortcut: "", tooltipKey: "mail-command-insert-link" },
    "mail.insert-image": { labelKey: "mail-command-insert-image", shortcut: "", tooltipKey: "mail-command-insert-image" },
    "mail.insert-template": { labelKey: "mail-command-insert-template", shortcut: "", tooltipKey: "mail-command-insert-template" },
    "mail.insert-signature": { labelKey: "mail-command-insert-signature", shortcut: "", tooltipKey: "mail-command-insert-signature" }
  };

  function get(id) {
    return Object.prototype.hasOwnProperty.call(COMMANDS, id) ? COMMANDS[id] : null;
  }

  function t(key, fallback) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback || key);
    return fallback || key;
  }

  function shortcutText(shortcut) {
    return String(shortcut || "").split(/\s+/).filter(Boolean).map(function (combo) {
      return combo.replace(/Control/g, "Ctrl").replace(/Meta/g, "Cmd");
    }).join(" / ");
  }

  function commandTitle(id) {
    var entry = get(id);
    if (!entry) return "";
    var title = t(entry.tooltipKey || entry.labelKey, entry.labelKey);
    var keys = shortcutText(entry.shortcut);
    return keys ? title + " (" + keys + ")" : title;
  }

  function decorate(element) {
    if (!element || !element.getAttribute) return;
    var id = element.getAttribute("data-gb-command");
    var entry = get(id);
    if (!entry) return false;
    element.setAttribute("data-i18n-title", entry.tooltipKey || entry.labelKey);
    element.setAttribute("data-i18n-aria-label", entry.labelKey);
    if (entry.shortcut) element.setAttribute("aria-keyshortcuts", entry.shortcut);
    var label = t(entry.labelKey, entry.labelKey);
    var title = commandTitle(id);
    element.setAttribute("aria-label", label);
    element.setAttribute("title", title);
    return true;
  }

  function apply(root) {
    var scope = root && root.querySelectorAll ? root : document;
    if (!scope || !scope.querySelectorAll) return 0;
    var nodes = scope.querySelectorAll("[data-gb-command]");
    var count = 0;
    for (var i = 0; i < nodes.length; i++) {
      if (decorate(nodes[i])) count++;
    }
    return count;
  }

  function boot() {
    apply(document);
  }

  if (document) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", boot);
    } else {
      boot();
    }
    document.addEventListener("htmx:afterSwap", function (event) {
      apply((event.detail && event.detail.target) || document);
    });
    document.addEventListener("htmx:afterSettle", function (event) {
      apply((event.detail && event.detail.target) || document);
    });
  }
  if (window.addEventListener) {
    window.addEventListener("localeChanged", boot);
    window.addEventListener("i18n:localeChanged", boot);
  }

  window.GBCommands = {
    command: get,
    commands: COMMANDS,
    decorate: decorate,
    apply: apply,
    title: commandTitle,
    shortcutText: shortcutText
  };
})(window, document);
