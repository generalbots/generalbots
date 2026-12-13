(function () {
  "use strict";
  function T(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
  }


  var menu = null;
  var lastTrigger = null;
  var suppressContextUntil = 0;

  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
    if (lastTrigger && lastTrigger.focus && document.contains(lastTrigger)) {
      try { lastTrigger.focus({ preventScroll: true }); } catch (err) { /* detached */ }
    }
    lastTrigger = null;
  }

  function candidate(target) {
    if (!window.GBSelection) return null;
    return window.GBSelection.fromElement(target) ||
      window.GBSelection.fromTextSelection(target);
  }

  function getSelectionText() {
    var text = "";
    var sel = window.getSelection();
    if (sel) text = String(sel).trim();
    if (!text) {
      var active = document.activeElement;
      if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA")) {
        var s = active.selectionStart;
        var e = active.selectionEnd;
        if (typeof s === "number" && typeof e === "number" && e > s) {
          text = active.value.substring(s, e).trim();
        }
      }
    }
    return text;
  }

  function runCommand(cmd) {
    try {
      gbFormat(cmd);
    } catch (err) {
    }
  }

  function doCopy() {
    var text = getSelectionText();
    if (text && navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(text).catch(function () {
        runCommand("copy");
      });
    } else {
      runCommand("copy");
    }
  }

  function doCut() {
    runCommand("cut");
  }

  function doPaste() {
    if (navigator.clipboard && typeof navigator.clipboard.readText === "function") {
      navigator.clipboard.readText().then(function (text) {
        var active = document.activeElement;
        if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA")) {
          var s = active.selectionStart;
          var e = active.selectionEnd;
          var v = active.value;
          active.value = v.substring(0, s) + text + v.substring(e);
          active.selectionStart = active.selectionEnd = s + text.length;
        } else {
          runCommand("paste");
        }
      }).catch(function () {
        runCommand("paste");
      });
    } else {
      runCommand("paste");
    }
  }

  function doSelectAll() {
    var active = document.activeElement;
    if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA")) {
      active.select();
      return;
    }
    var sel = window.getSelection();
    if (sel && typeof sel.removeAllRanges === "function") {
      var range = document.createRange();
      try {
        range.selectNodeContents(document.body);
        sel.removeAllRanges();
        sel.addRange(range);
      } catch (err) {
        runCommand("selectAll");
      }
    } else {
      runCommand("selectAll");
    }
  }

  function openUrl(url) {
    try {
      window.open(url, "_blank", "noopener,noreferrer");
    } catch (err) {
      window.location.href = url;
    }
  }

  function searchDuckDuckGo() {
    var q = getSelectionText();
    if (!q) {
      try {
        q = (window.GBModal || { prompt: prompt }).prompt(
          T("ctxmenu-search-prompt", "Search DuckDuckGo:"));
      } catch (err) {
        q = "";
      }
    }
    if (!q) return;
    openUrl("https://duckduckgo.com/?q=" + encodeURIComponent(q));
  }

  function wikipediaDefinition() {
    var q = getSelectionText();
    if (!q) {
      try {
        q = (window.GBModal || { prompt: prompt }).prompt(
          T("ctxmenu-wikipedia-prompt", "Wikipedia definition:"));
      } catch (err) {
        q = "";
      }
    }
    if (!q) return;
    openUrl("https://en.wikipedia.org/w/index.php?search=" + encodeURIComponent(q));
  }

  function askChat(selection) {
    if (!selection) return;
    if (window.GBSelection) window.GBSelection.handoff(selection);
  }

  function rowFor(item, first) {
    var row = document.createElement("div");
    row.className = "desktop-context-item";
    row.setAttribute("role", "menuitem");
    row.setAttribute("tabindex", "-1");
    row.textContent = item.label;
    row.addEventListener("click", function (ev) {
      ev.stopPropagation();
      closeMenu();
      try {
        item.action();
      } catch (err) {
        if (window.gbLogError) window.gbLogError(err, "context-menu");
      }
    });
    if (first) row.setAttribute("data-autofocus", "true");
    return row;
  }

  function menuRows() {
    if (!menu) return [];
    return Array.prototype.slice.call(menu.querySelectorAll(".desktop-context-item"));
  }

  function focusRow(index) {
    var rows = menuRows();
    if (!rows.length) return;
    var next = (index + rows.length) % rows.length;
    rows.forEach(function (row, i) { row.tabIndex = i === next ? 0 : -1; });
    rows[next].focus({ preventScroll: true });
  }

  function onMenuKeydown(event) {
    var rows = menuRows();
    if (!rows.length) return;
    var index = rows.indexOf(document.activeElement);
    if (event.key === "ArrowDown") { event.preventDefault(); focusRow(index + 1); }
    else if (event.key === "ArrowUp") {
      event.preventDefault();
      focusRow(index <= 0 ? rows.length - 1 : index - 1);
    }
    else if (event.key === "Home") { event.preventDefault(); focusRow(0); }
    else if (event.key === "End") { event.preventDefault(); focusRow(rows.length - 1); }
    else if (event.key === "Escape") { event.preventDefault(); closeMenu(); }
    else if (event.key === "Enter" || event.key === " ") {
      if (index !== -1) {
        event.preventDefault();
        rows[index].click();
      }
    }
  }

  function buildMenu(x, y, context) {
    closeMenu();
    var selection = context && context.selection ? context.selection : null;
    lastTrigger = context && context.trigger ? context.trigger : document.activeElement;
    menu = document.createElement("div");
    menu.className = "desktop-context-menu simple-context-menu";
    menu.setAttribute("role", "menu");
    menu.style.left = Math.min(x, window.innerWidth - 200) + "px";
    menu.style.top = Math.min(y, window.innerHeight - 280) + "px";

    var items = [];
    if (selection) {
      items.push({ label: T("ctxmenu-ask-chat", "Ask Chat about this"), action: function () { askChat(selection); } });
      items.push({ separator: true });
    }
    items = items.concat([
      { label: T("action-cut", "Cut"), action: doCut },
      { label: T("action-copy", "Copy"), action: doCopy },
      { label: T("action-paste", "Paste"), action: doPaste },
      { label: T("action-select-all", "Select all"), action: doSelectAll },
      { separator: true },
      { label: T("ctxmenu-search", "Search DuckDuckGo"), action: searchDuckDuckGo },
      { label: T("ctxmenu-wikipedia", "Wikipedia definition"), action: wikipediaDefinition },
    ]);

    var first = true;
    items.forEach(function (item) {
      if (item.separator) {
        var sep = document.createElement("div");
        sep.className = "desktop-context-separator";
        sep.setAttribute("role", "separator");
        menu.appendChild(sep);
        return;
      }
      menu.appendChild(rowFor(item, first));
      first = false;
    });
    menu.addEventListener("keydown", onMenuKeydown);
    document.body.appendChild(menu);
    if (document.activeElement !== document.body) {
      /* keyboard invocation: put focus on the first item immediately */
      var firstRow = menu.querySelector("[data-autofocus]") || menuRows()[0];
      if (firstRow) firstRow.focus({ preventScroll: true });
    }
    setTimeout(function () {
      document.addEventListener("click", closeMenu, { once: true });
    }, 0);
  }

  function onContextMenu(e) {
    if (e.defaultPrevented) return;
    if (Date.now() < suppressContextUntil) {
      e.preventDefault();
      return;
    }
    if (typeof e.target.closest === "function" &&
        e.target.closest(".file-card, .drive-file-item")) {
      return;
    }
    e.preventDefault();
    buildMenu(e.clientX, e.clientY, {
      trigger: e.target,
      selection: candidate(e.target)
    });
  }

  /* Keyboard, the standard context-menu key and Shift+F10. */
  function onContextKey(e) {
    var isContextKey = e.key === "ContextMenu" || (e.shiftKey && e.key === "F10");
    if (!isContextKey) return;
    var target = document.activeElement || document.body;
    if (!target) return;
    var rect = typeof target.getBoundingClientRect === "function"
      ? target.getBoundingClientRect()
      : { left: 0, bottom: 0 };
    e.preventDefault();
    buildMenu(rect.left + 8, rect.bottom + 4, {
      trigger: target,
      selection: candidate(target)
    });
  }

  /* Alt+Shift+C hands the active selection straight to Chat, from the keyboard. */
  function onAskChatKey(e) {
    if (!e.altKey || !e.shiftKey || String(e.key).toLowerCase() !== "c") return;
    var selection = candidate(document.activeElement);
    if (!selection) return;
    e.preventDefault();
    askChat(selection);
  }

  /* Touch: a long press on a selectable element opens the same menu. */
  function onPointerDown(e) {
    if (e.pointerType === "mouse" || !e.isPrimary) return;
    var target = e.target;
    if (!candidate(target)) return;
    var startX = e.clientX;
    var startY = e.clientY;
    var timer = setTimeout(function () {
      cleanup();
      suppressContextUntil = Date.now() + 900;
      buildMenu(startX, startY, { trigger: target, selection: candidate(target) });
    }, 550);
    function cleanup() {
      clearTimeout(timer);
      document.removeEventListener("pointermove", onMove, true);
      document.removeEventListener("pointerup", cleanup, true);
      document.removeEventListener("pointercancel", cleanup, true);
    }
    function onMove(move) {
      if (Math.abs(move.clientX - startX) > 10 || Math.abs(move.clientY - startY) > 10) cleanup();
    }
    document.addEventListener("pointermove", onMove, true);
    document.addEventListener("pointerup", cleanup, true);
    document.addEventListener("pointercancel", cleanup, true);
  }

  function init() {
    document.addEventListener("contextmenu", onContextMenu, false);
    document.addEventListener("keydown", onContextKey);
    document.addEventListener("keydown", onAskChatKey);
    document.addEventListener("pointerdown", onPointerDown, { passive: true });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape") closeMenu();
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init);
  } else {
    init();
  }
})();