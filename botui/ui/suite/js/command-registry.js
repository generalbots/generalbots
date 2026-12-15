"use strict";
/*
 * #3675 — one shared toolbar command catalogue.
 *
 * A command id keeps the `<app>.<verb>` prefix the command palette expects
 * (#3787), while the visible name, tooltip, English fallback and keyboard
 * shortcut live in one shared definition. Docs, Slides and Sheet therefore
 * cannot drift apart: "Undo" is `command-undo` with Control+Z everywhere.
 *
 *  - labelKey   translation key for the visible label / aria-label
 *  - fallback   English text used when no catalogue is loaded
 *  - tooltipKey translation key for the title; normally the label key
 *  - tooltip    English title text, kept separate for a longer description
 *  - shortcut   ARIA keyshortcut syntax ("Control+B", alternatives separated
 *               by a space); empty when the command has no keyboard shortcut
 *
 * Markup adds `data-gb-command="docs.bold"` plus the catalogue attributes
 * (`data-i18n-title`, `data-i18n-aria-label`) and the registry keeps title,
 * aria-label and aria-keyshortcuts in sync after every swap and locale change.
 */
(function (window, document) {
  "use strict";

  if (!window || window.GBCommands) return;

  /*
   * One definition per shared action. `apps` lists the toolbars that consume
   * it; a command id is generated for each app so the palette can filter by
   * the focused window without losing the shared catalogue.
   */
  var SHARED = {
    undo: { fallback: "Undo", tooltip: "Undo", shortcut: "Control+Z", apps: ["docs", "slides", "sheet"] },
    redo: { fallback: "Redo", tooltip: "Redo", shortcut: "Control+Y Control+Shift+Z", apps: ["docs", "slides", "sheet"] },
    bold: { fallback: "Bold", tooltip: "Bold", shortcut: "Control+B", apps: ["docs", "slides", "sheet"] },
    italic: { fallback: "Italic", tooltip: "Italic", shortcut: "Control+I", apps: ["docs", "slides", "sheet"] },
    underline: { fallback: "Underline", tooltip: "Underline", shortcut: "Control+U", apps: ["docs", "sheet"] },
    strikethrough: { fallback: "Strikethrough", tooltip: "Strikethrough", shortcut: "", apps: ["docs", "sheet"] },
    "align-left": { fallback: "Align left", tooltip: "Align left", shortcut: "", apps: ["docs", "slides", "sheet"] },
    "align-center": { fallback: "Align centre", tooltip: "Align centre", shortcut: "", apps: ["docs", "slides", "sheet"] },
    "align-right": { fallback: "Align right", tooltip: "Align right", shortcut: "", apps: ["docs", "slides", "sheet"] },
    comments: { fallback: "Comments", tooltip: "Comments", shortcut: "", apps: ["docs", "slides"] },
    activity: { fallback: "Activity log", tooltip: "Activity log", shortcut: "", apps: ["docs", "slides"] },
    versions: { fallback: "Version history", tooltip: "Version history", shortcut: "", apps: ["docs", "slides"] },
    share: { fallback: "Share", tooltip: "Share", shortcut: "", apps: ["docs", "slides", "sheet"] },
    find: { fallback: "Find and replace", tooltip: "Find and replace", shortcut: "", apps: ["docs", "sheet"] },
    print: { fallback: "Print", tooltip: "Print", shortcut: "", apps: ["docs", "sheet"] },
    "toggle-sidebar": { fallback: "Toggle sidebar", tooltip: "Toggle sidebar", shortcut: "", apps: ["docs", "slides", "sheet"] }
  };

  /* Commands whose meaning is specific to Docs keep the Docs namespace. */
  var DOCS_ONLY = {
    "page-break": { labelKey: "docs-command-page-break", fallback: "Insert page break", tooltip: "Insert page break", tooltipKey: "docs-command-page-break", shortcut: "Control+Enter" },
    "font-colour": { labelKey: "docs-command-font-colour", fallback: "Font colour", tooltip: "Font colour", tooltipKey: "docs-command-font-colour", shortcut: "" },
    highlight: { labelKey: "docs-command-highlight", fallback: "Highlight", tooltip: "Highlight", tooltipKey: "docs-command-highlight", shortcut: "" },
    "align-justify": { labelKey: "docs-command-align-justify", fallback: "Justify", tooltip: "Justify", tooltipKey: "docs-command-align-justify", shortcut: "" },
    "bulleted-list": { labelKey: "docs-command-bulleted-list", fallback: "Bulleted list", tooltip: "Bulleted list", tooltipKey: "docs-command-bulleted-list", shortcut: "" },
    "numbered-list": { labelKey: "docs-command-numbered-list", fallback: "Numbered list", tooltip: "Numbered list", tooltipKey: "docs-command-numbered-list", shortcut: "" },
    "insert-table": { labelKey: "docs-command-insert-table", fallback: "Insert table", tooltip: "Insert table", tooltipKey: "docs-command-insert-table", shortcut: "" },
    "insert-image": { labelKey: "docs-command-insert-image", fallback: "Insert image", tooltip: "Insert image", tooltipKey: "docs-command-insert-image", shortcut: "" },
    "insert-link": { labelKey: "docs-command-insert-link", fallback: "Insert link", tooltip: "Insert link", tooltipKey: "docs-command-insert-link", shortcut: "" },
    "ai-assistant": { labelKey: "docs-command-ai-assistant", fallback: "AI assistant", tooltip: "AI assistant", tooltipKey: "docs-command-ai-assistant", shortcut: "" }
  };

  /* Mail keeps its own catalogue until the compose toolbar is migrated. */
  var MAIL_ONLY = {
    "mail.bold": { labelKey: "mail-command-bold", shortcut: "Control+B", tooltipKey: "mail-command-bold", fallback: "Bold", tooltip: "Bold" },
    "mail.italic": { labelKey: "mail-command-italic", shortcut: "Control+I", tooltipKey: "mail-command-italic", fallback: "Italic", tooltip: "Italic" },
    "mail.underline": { labelKey: "mail-command-underline", shortcut: "Control+U", tooltipKey: "mail-command-underline", fallback: "Underline", tooltip: "Underline" },
    "mail.bulleted-list": { labelKey: "mail-command-bulleted-list", shortcut: "", tooltipKey: "mail-command-bulleted-list", fallback: "Bulleted list", tooltip: "Bulleted list" },
    "mail.numbered-list": { labelKey: "mail-command-numbered-list", shortcut: "", tooltipKey: "mail-command-numbered-list", fallback: "Numbered list", tooltip: "Numbered list" },
    "mail.attach": { labelKey: "mail-command-attach", shortcut: "", tooltipKey: "mail-command-attach", fallback: "Attach file", tooltip: "Attach file" },
    "mail.insert-link": { labelKey: "mail-command-insert-link", shortcut: "", tooltipKey: "mail-command-insert-link", fallback: "Insert link", tooltip: "Insert link" },
    "mail.insert-image": { labelKey: "mail-command-insert-image", shortcut: "", tooltipKey: "mail-command-insert-image", fallback: "Insert image", tooltip: "Insert image" },
    "mail.insert-template": { labelKey: "mail-command-insert-template", shortcut: "", tooltipKey: "mail-command-insert-template", fallback: "Insert template", tooltip: "Insert template" },
    "mail.insert-signature": { labelKey: "mail-command-insert-signature", shortcut: "", tooltipKey: "mail-command-insert-signature", fallback: "Insert signature", tooltip: "Insert signature" }
  };

  var COMMANDS = {};
  Object.keys(SHARED).forEach(function (name) {
    var definition = SHARED[name];
    definition.apps.forEach(function (app) {
      var key = "command-" + name;
      COMMANDS[app + "." + name] = {
        labelKey: key,
        fallback: definition.fallback,
        tooltipKey: key,
        tooltip: definition.tooltip,
        shortcut: definition.shortcut
      };
    });
  });
  Object.keys(DOCS_ONLY).forEach(function (name) { COMMANDS["docs." + name] = DOCS_ONLY[name]; });
  Object.keys(MAIL_ONLY).forEach(function (id) { COMMANDS[id] = MAIL_ONLY[id]; });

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
    var title = t(entry.tooltipKey || entry.labelKey, entry.tooltip || entry.fallback || entry.labelKey);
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
    var label = t(entry.labelKey, entry.fallback || entry.labelKey);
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

  // #3753 — mounted markup declares how a desktop-only interaction behaves
  // in a compact window. An alternative keeps the command reachable by touch;
  // otherwise a reason is shown and the control is disabled. This is a
  // fail-closed policy for fragments, not a claim that browser UAT is done.
  function compactLayout() {
    return !!(document.documentElement && document.documentElement.dataset &&
      document.documentElement.dataset.gbLayout === "single") || window.innerWidth <= 550;
  }

  function applyMobile(root) {
    var scope = root && root.querySelectorAll ? root : document;
    if (!scope || !scope.querySelectorAll) return { checked: 0, violations: [] };
    var compact = compactLayout();
    var violations = [];
    var nodes = scope.querySelectorAll("[data-gb-desktop-only]");
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i];
      var alternative = (node.getAttribute("data-gb-mobile-alternative") || "").trim();
      var reason = (node.getAttribute("data-gb-mobile-disabled-reason") || "").trim();
      if ((alternative && reason) || (!alternative && !reason)) {
        violations.push(node.getAttribute("data-gb-command") || node.id || "unnamed");
        node.setAttribute("data-gb-mobile-audit", "invalid");
        if (compact) node.disabled = true;
        continue;
      }
      node.removeAttribute("data-gb-mobile-audit");
      if (compact && reason) {
        node.disabled = true;
        node.setAttribute("title", reason);
        node.setAttribute("aria-disabled", "true");
      } else {
        node.disabled = false;
        node.removeAttribute("aria-disabled");
        if (alternative) node.setAttribute("data-gb-touch-hint", alternative);
      }
    }
    return { checked: nodes.length, violations: violations };
  }

  function auditMobile(root) {
    var result = applyMobile(root);
    if (result.violations.length && document) {
      document.dispatchEvent(new CustomEvent("gb:mobile-command-audit", { detail: result }));
    }
    return result;
  }

  function boot() {
    apply(document);
    auditMobile(document);
  }

  if (document) {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", boot);
    } else {
      boot();
    }
    document.addEventListener("htmx:afterSwap", function (event) {
      var target = (event.detail && event.detail.target) || document;
      apply(target); auditMobile(target);
    });
    document.addEventListener("htmx:afterSettle", function (event) {
      var target = (event.detail && event.detail.target) || document;
      apply(target); auditMobile(target);
    });
  }
  if (window.addEventListener) {
    window.addEventListener("localeChanged", boot);
    window.addEventListener("i18n:localeChanged", boot);
    window.addEventListener("resize", function () { auditMobile(document); });
  }

  window.GBCommands = {
    command: get,
    commands: COMMANDS,
    shared: SHARED,
    decorate: decorate,
    apply: apply,
    title: commandTitle,
    shortcutText: shortcutText,
    applyMobile: applyMobile,
    auditMobile: auditMobile
  };
})(window, document);
