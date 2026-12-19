"use strict";

/* Word-like inline editing commands: a keyboard-accessible selection menu
 * and shortcuts that keep the selection alive across toolbar/menu focus. */
(function (window, document) {
  var MENU_ID = "docs-selection-menu";
  var STYLE_ID = "docs-selection-command-style";
  var state = { menu: null, selection: null };
  var ITEMS = [
    { id: "bold", command: "bold", key: "command-bold", fallback: "Bold", shortcut: "Control+B" },
    { id: "italic", command: "italic", key: "command-italic", fallback: "Italic", shortcut: "Control+I" },
    { id: "underline", command: "underline", key: "command-underline", fallback: "Underline", shortcut: "Control+U" },
    { id: "h1", action: "block", value: "h1", key: "docs-heading-1", fallback: "Heading 1", shortcut: "Control+Alt+1" },
    { id: "h2", action: "block", value: "h2", key: "docs-heading-2", fallback: "Heading 2", shortcut: "Control+Alt+2" },
    { id: "h3", action: "block", value: "h3", key: "docs-heading-3", fallback: "Heading 3", shortcut: "Control+Alt+3" },
    { id: "bullets", command: "insertUnorderedList", key: "docs-command-bulleted-list", fallback: "Bulleted list", shortcut: "Control+Shift+8" },
    { id: "numbers", command: "insertOrderedList", key: "docs-command-numbered-list", fallback: "Numbered list", shortcut: "Control+Shift+7" },
    { id: "quote", action: "block", value: "blockquote", key: "docs-style-quote", fallback: "Quote", shortcut: "Control+Alt+Q" },
    { id: "code", action: "block", value: "pre", key: "docs-style-code", fallback: "Code", shortcut: "" },
    { id: "link", action: "link", key: "docs-command-insert-link", fallback: "Insert link", shortcut: "Control+K" },
    { id: "improve", action: "improve", key: "docs-ai-action-improve", fallback: "Improve", shortcut: "" },
    { id: "summarize", action: "ai", value: "summarize", key: "docs-ai-action-summarize", fallback: "Summarize", shortcut: "" },
    { id: "expand", action: "ai", value: "expand", key: "docs-ai-action-expand", fallback: "Expand", shortcut: "" },
    { id: "simplify", action: "ai", value: "simplify", key: "docs-ai-action-simplify", fallback: "Simplify", shortcut: "" },
    { id: "assistant", action: "assistant", key: "docs-command-ai-assistant", fallback: "AI assistant", shortcut: "" }
  ];

  function translate(key, fallback) {
    var text = fallback;
    try {
      if (typeof window.docsT === "function") text = window.docsT(key, fallback);
      else if (typeof window.gbT === "function") text = window.gbT(key, fallback);
    } catch (error) { text = fallback; }
    return !text || text === key ? fallback : text;
  }

  function isMac() {
    try {
      return /Mac|iPhone|iPad/.test(String((window.navigator && window.navigator.platform) ||
        (window.navigator && window.navigator.userAgent) || ""));
    } catch (error) { return false; }
  }

  function shortcutText(shortcut) {
    if (!shortcut) return "";
    var parts = String(shortcut).split("+");
    return parts.map(function (part) {
      if (part === "Control") return isMac() ? "Cmd" : "Ctrl";
      if (part === "Alt") return isMac() ? "Option" : "Alt";
      return part;
    }).join("+");
  }

  function article() {
    if (typeof getActiveArticle === "function") {
      var active = getActiveArticle();
      if (active) return active;
    }
    return document.querySelector ? document.querySelector("article[contenteditable]") : null;
  }

  function snapshot(root) {
    if (!root) return null;
    try {
      if (typeof docsSnapshotSelection === "function") return docsSnapshotSelection(root);
      if (window.DocsSelection && typeof window.DocsSelection.snapshot === "function") {
        return window.DocsSelection.snapshot(root);
      }
    } catch (error) { /* fall through */ }
    return null;
  }

  function restore(root, saved, focus) {
    if (!root || !saved) return false;
    var ok = false;
    try {
      if (typeof docsRestoreSelection === "function") ok = !!docsRestoreSelection(root, saved, false);
      else if (window.DocsSelection && typeof window.DocsSelection.restore === "function") {
        ok = !!window.DocsSelection.restore(root, saved, false);
      }
    } catch (error) { ok = false; }
    if (focus && typeof root.focus === "function") {
      try { root.focus(); } catch (error) { /* ignore */ }
    }
    return ok;
  }

  function remember(root) {
    var saved = snapshot(root);
    if (saved) state.selection = saved;
    return saved;
  }

  function insideProtected(root, target) {
    var el = target && target.nodeType === 1 ? target : (target ? target.parentNode : null);
    while (el && el !== root) {
      var editable = el.getAttribute && el.getAttribute("contenteditable");
      if (editable === "true") return false;
      if (el.className && /(^|\s)docs-eq(\s|$)/.test(String(el.className))) return true;
      if (editable === "false") return true;
      el = el.parentNode;
    }
    return false;
  }

  function insideEditor(root, node) {
    if (!root || !node) return false;
    if (node === root) return true;
    if (root.contains) return root.contains(node);
    for (var n = node; n; n = n.parentNode) if (n === root) return true;
    return false;
  }

  function itemById(id) {
    for (var i = 0; i < ITEMS.length; i += 1) if (ITEMS[i].id === id) return ITEMS[i];
    return null;
  }

  function ensureStyle() {
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent = [
      ".docs-selection-menu{position:fixed;z-index:var(--z-system);min-width:220px;max-width:min(320px,90vw);max-height:70vh;overflow:auto;padding:6px;border:1px solid var(--id-line);border-radius:var(--id-radius-sm);background:var(--id-surface-solid);color:var(--id-ink);box-shadow:0 8px 24px color-mix(in srgb,var(--id-overlay) 35%,transparent);display:flex;flex-direction:column;gap:2px;}",
      ".docs-selection-menu .docs-selection-item{display:flex;align-items:center;justify-content:space-between;gap:12px;width:100%;padding:6px 8px;border:0;border-radius:var(--id-radius-sm);background:transparent;color:inherit;text-align:left;cursor:pointer;font:inherit;}",
      ".docs-selection-menu .docs-selection-item:hover,.docs-selection-menu .docs-selection-item:focus{background:var(--id-fill);outline:none;}",
      ".docs-selection-item[aria-pressed=\"true\"]{background:var(--id-accent-soft);}",
      ".docs-selection-shortcut{color:var(--id-muted);font-size:var(--id-text-xs);white-space:nowrap;}"
    ].join("");
    (document.head || document.body || document.documentElement).appendChild(style);
  }

  function closeMenu(restoreFocus) {
    var menu = state.menu;
    state.menu = null;
    if (menu && menu.parentNode) menu.parentNode.removeChild(menu);
    if (restoreFocus) {
      var root = article();
      if (root) {
        if (state.selection) restore(root, state.selection, true);
        else if (typeof root.focus === "function") root.focus();
      }
    }
  }

  function invoke(id) {
    var item = itemById(id);
    if (!item) return false;
    var root = article();
    if (!root) return false;
    if (typeof docsIsReadOnly === "function" && docsIsReadOnly()) return false;
    var saved = state.selection || snapshot(root);
    if (saved) restore(root, saved, false);
    var focusBack = true;
    if (item.command) {
      if (typeof docsFormat === "function") docsFormat(item.command);
      else if (window.DocsEditor && typeof window.DocsEditor.format === "function") window.DocsEditor.format(item.command);
    } else if (item.action === "block") {
      if (typeof docsApplyBlockStyle === "function") docsApplyBlockStyle(item.value);
      else if (window.DocsEditor && typeof window.DocsEditor.applyBlockStyle === "function") {
        window.DocsEditor.applyBlockStyle(item.value);
      }
    } else if (item.action === "link") {
      focusBack = false;
      if (window.DocsAuthoring && typeof window.DocsAuthoring.insertLink === "function") {
        var pending = window.DocsAuthoring.insertLink();
        if (pending && typeof pending.then === "function") {
          pending.then(function () { restore(root, saved, true); });
        }
      }
    } else if (item.action === "improve") {
      focusBack = false;
      var improve = document.getElementById("docsImproveBtn");
      if (improve && typeof improve.click === "function") improve.click();
    } else if (item.action === "ai") {
      focusBack = false;
      var aiAction = document.getElementById("aiBtn");
      if (aiAction && typeof aiAction.click === "function") {
        window.__docsPendingAiAction = item.value;
        aiAction.click();
      }
    } else if (item.action === "assistant") {
      focusBack = false;
      var ai = document.getElementById("aiBtn");
      if (ai && typeof ai.click === "function") ai.click();
    }
    if (saved) restore(root, saved, focusBack);
    else if (focusBack && typeof root.focus === "function") root.focus();
    if (typeof docsSyncFormatState === "function") docsSyncFormatState();
    closeMenu(false);
    if (focusBack) {
      if (saved) restore(root, saved, true);
      else if (typeof root.focus === "function") root.focus();
    }
    if (typeof docsRememberSelection === "function") docsRememberSelection(root);
    return true;
  }

  function focusItem(menu, index) {
    var buttons = menu && menu.querySelectorAll ? menu.querySelectorAll(".docs-selection-item") : [];
    if (!buttons.length) return;
    var next = index;
    if (next < 0) next = buttons.length - 1;
    if (next >= buttons.length) next = 0;
    if (buttons[next].focus) buttons[next].focus();
  }

  function openMenu(x, y) {
    closeMenu(false);
    var root = article();
    if (!root) return null;
    ensureStyle();
    remember(root);
    var menu = document.createElement("div");
    menu.id = MENU_ID;
    menu.className = "docs-selection-menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", translate("docs-style-label", "Paragraph style"));
    menu.setAttribute("aria-orientation", "vertical");
    menu.tabIndex = -1;
    ITEMS.forEach(function (item) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "docs-selection-item";
      button.setAttribute("role", "menuitem");
      button.setAttribute("data-docs-command", item.id);
      button.setAttribute("data-command-id", item.id);
      button.setAttribute("aria-label", translate(item.key, item.fallback));
      if (item.shortcut) button.setAttribute("aria-keyshortcuts", item.shortcut);
      button.title = item.shortcut
        ? translate(item.key, item.fallback) + " (" + shortcutText(item.shortcut) + ")"
        : translate(item.key, item.fallback);
      var text = document.createElement("span");
      text.textContent = translate(item.key, item.fallback);
      button.appendChild(text);
      if (item.shortcut) {
        var key = document.createElement("span");
        key.className = "docs-selection-shortcut";
        key.setAttribute("aria-hidden", "true");
        key.textContent = shortcutText(item.shortcut);
        button.appendChild(key);
      }
      button.addEventListener("mousedown", function (event) {
        if (event && event.preventDefault) event.preventDefault();
      });
      button.addEventListener("click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        if (event && event.stopPropagation) event.stopPropagation();
        invoke(item.id);
      });
      menu.appendChild(button);
    });
    menu.addEventListener("keydown", function (event) {
      var key = event && event.key;
      if (key === "ArrowDown") { event.preventDefault(); focusItem(menu, currentIndex(menu) + 1); }
      else if (key === "ArrowUp") { event.preventDefault(); focusItem(menu, currentIndex(menu) - 1); }
      else if (key === "Home") { event.preventDefault(); focusItem(menu, 0); }
      else if (key === "End") { event.preventDefault(); focusItem(menu, ITEMS.length - 1); }
      else if (key === "Escape" || key === "Tab") {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        closeMenu(true);
      } else if (key === "ContextMenu" || (event.shiftKey && key === "F10")) {
        if (event.preventDefault) event.preventDefault();
        if (event.stopPropagation) event.stopPropagation();
        closeMenu(true);
      }
    });
    (document.body || document.documentElement).appendChild(menu);
    var left = Math.max(4, Number(x) || 0);
    var top = Math.max(4, Number(y) || 0);
    if (menu.getBoundingClientRect && menu.style) {
      var rect = menu.getBoundingClientRect() || {};
      if (window.innerWidth && left + (rect.width || 0) > window.innerWidth - 8) {
        left = Math.max(4, window.innerWidth - (rect.width || 0) - 8);
      }
      if (window.innerHeight && top + (rect.height || 0) > window.innerHeight - 8) {
        top = Math.max(4, window.innerHeight - (rect.height || 0) - 8);
      }
      menu.style.left = left + "px";
      menu.style.top = top + "px";
    }
    state.menu = menu;
    focusItem(menu, 0);
    if (state.selection) restore(root, state.selection, false);
    return menu;
  }

  function currentIndex(menu) {
    var buttons = menu && menu.querySelectorAll ? menu.querySelectorAll(".docs-selection-item") : [];
    return Array.prototype.indexOf.call(buttons, document.activeElement);
  }

  function selectionRect(root) {
    try {
      var selection = window.getSelection ? window.getSelection() : null;
      if (selection && selection.rangeCount) {
        var range = selection.getRangeAt(0);
        var rect = range.getBoundingClientRect ? range.getBoundingClientRect() : null;
        if (rect && (rect.left || rect.top)) return rect;
        var rects = range.getClientRects ? range.getClientRects() : null;
        if (rects && rects.length) return rects[0];
      }
      if (root && root.getBoundingClientRect) {
        var box = root.getBoundingClientRect();
        if (box) return box;
      }
    } catch (error) { /* fallback */ }
    return { left: 16, top: 16, bottom: 16 };
  }

  function selectionInside(root) {
    try {
      var sel = window.getSelection ? window.getSelection() : null;
      if (!sel || !sel.rangeCount) return false;
      var range = sel.getRangeAt(0);
      return insideEditor(root, range.startContainer) || insideEditor(root, range.endContainer);
    } catch (error) { return false; }
  }

  function shortcutCommand(event) {
    if (!event || !(event.ctrlKey || event.metaKey) || event.shiftKey && event.altKey) return null;
    var key = String(event.key || "").toLowerCase();
    var code = String(event.code || "");
    if (event.altKey && !event.shiftKey) {
      if (key === "1" || code === "Digit1" || code === "Numpad1") return "h1";
      if (key === "2" || code === "Digit2" || code === "Numpad2") return "h2";
      if (key === "3" || code === "Digit3" || code === "Numpad3") return "h3";
      if (key === "q") return "quote";
    }
    if (event.shiftKey && !event.altKey) {
      if (key === "7" || code === "Digit7" || code === "Numpad7") return "numbers";
      if (key === "8" || code === "Digit8" || code === "Numpad8" || key === "l") return "bullets";
      return null;
    }
    if (!event.altKey && key === "k") return "link";
    return null;
  }

  function install() {
    if (window.__docsInlineCommandsInstalled) return;
    window.__docsInlineCommandsInstalled = true;
    document.addEventListener("mousedown", function (event) {
      var root = article();
      if (state.menu && !insideEditor(state.menu, event.target) && !(root && insideEditor(root, event.target))) {
        closeMenu(false);
      }
      if (!root || !event.target || !event.target.closest) return;
      var control = event.target.closest("button,select,input,[data-cmd],[data-gb-color-for]");
      if (!control) return;
      var toolbar = control.closest(".docs-toolbar");
      if (!toolbar) return;
      remember(root);
      if (control.tagName !== "SELECT" && control.tagName !== "INPUT") {
        if (event.preventDefault) event.preventDefault();
      }
    }, true);
    document.addEventListener("contextmenu", function (event) {
      var root = article();
      if (!root) return;
      if (!insideEditor(root, event.target) || insideProtected(root, event.target)) return;
      if (event.defaultPrevented) return;
      if (event.preventDefault) event.preventDefault();
      openMenu(event.clientX || 0, event.clientY || 0);
    });
    document.addEventListener("keydown", function (event) {
      if (!event) return;
      if (state.menu && event.key === "Escape" && !insideEditor(state.menu, event.target)) {
        if (event.preventDefault) event.preventDefault();
        closeMenu(true);
        return;
      }
      var root = article();
      if (!root) return;
      if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
        if (!insideEditor(root, event.target) && !selectionInside(root)) return;
        if (event.preventDefault) event.preventDefault();
        var rect = selectionRect(root);
        openMenu(rect.left || 16, (rect.bottom || rect.top || 16));
        return;
      }
      var id = shortcutCommand(event);
      if (!id) return;
      if (!insideEditor(root, event.target) && document.activeElement !== root && !selectionInside(root)) return;
      if (event.target && event.target.closest && event.target.closest("input,textarea,select")) return;
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      if (!state.selection || !state.selection.virtual) {
        var saved = snapshot(root);
        if (saved) state.selection = saved;
      }
      invoke(id);
    });
    document.addEventListener("scroll", function () { if (state.menu) closeMenu(false); }, true);
    document.addEventListener("htmx:afterSwap", function (event) {
      var pending = window.__docsPendingAiAction;
      if (!pending || !window.DocsAiActions) return;
      var detail = event && event.detail || {};
      var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
      if (path !== "/suite/docs/modals/ai" && path !== "/suite/docs/forms/ai") return;
      var form = detail.target && detail.target.querySelector
        ? detail.target.querySelector("form[data-docs-ai-form]")
        : document.querySelector("form[data-docs-ai-form]");
      if (!form) return;
      window.DocsAiActions.configure(form, pending);
      window.__docsPendingAiAction = null;
    });
    if (window.addEventListener) window.addEventListener("resize", function () { if (state.menu) closeMenu(false); });
    var link = document.getElementById("insertLinkBtn");
    if (link && link.setAttribute) link.setAttribute("aria-keyshortcuts", "Control+K");
  }

  window.DocsInlineCommands = {
    items: ITEMS,
    open: openMenu,
    close: closeMenu,
    invoke: invoke,
    remember: remember,
    restore: restore,
    snapshot: snapshot,
    shortcut: shortcutCommand,
    menu: function () { return state.menu; },
    selection: function () { return state.selection; }
  };
  window.DocsCommandMenu = window.DocsInlineCommands;
  if (document && document.addEventListener) install();
})(window, document);
