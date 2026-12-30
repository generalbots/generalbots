"use strict";
/*
 * #3659 — Slides adapter for the shared toolbar overflow module.
 * #4195 — document-bar state, file entry, sheet accessibility and overflow search.
 */
(function (window, document) {
  if (!window || !document) return;
  var shellBound = false;
  var pendingSaves = 0;
  var lastSaveResult = "";

  function byId(id) {
    if (typeof document.getElementById === "function") return document.getElementById(id);
    if (typeof document.querySelector === "function") return document.querySelector("#" + id);
    return null;
  }

  function t(key, fallback) {
    if (typeof window.gbT === "function") {
      var value = window.gbT(key, fallback);
      if (value != null) return value;
    }
    return fallback || "";
  }

  function later(fn, ms) {
    if (typeof window.setTimeout === "function") return window.setTimeout(fn, ms || 0);
    return 0;
  }

  function on(node, type, fn, opts) {
    if (node && typeof node.addEventListener === "function") node.addEventListener(type, fn, opts);
  }

  function docOn(type, fn, opts) {
    if (typeof document.addEventListener === "function") document.addEventListener(type, fn, opts);
  }

  function winOn(type, fn, opts) {
    if (typeof window.addEventListener === "function") window.addEventListener(type, fn, opts);
  }

  function queryAll(selector) {
    if (typeof document.querySelectorAll !== "function") return [];
    try { return document.querySelectorAll(selector); } catch (error) { return []; }
  }

  function appRoot() { return byId("slides-app"); }

  function deckMeta() {
    if (typeof window.gbSlidesDeckMeta === "function") {
      try { return window.gbSlidesDeckMeta() || {}; } catch (error) { return {}; }
    }
    return {};
  }

  function isOffline() {
    var nav = window.navigator;
    return !!(nav && nav.onLine === false);
  }

  function isLocalDeck() {
    var meta = deckMeta();
    if (meta.persisted === false) return true;
    var close = window.GBSlidesClose;
    if (close && typeof close.notPersisted === "function") {
      try { if (close.notPersisted()) return true; } catch (error) { /* optional */ }
    }
    if (typeof window.gbSlidesDeckIsLocal === "function") {
      try { return !!window.gbSlidesDeckIsLocal(); } catch (error) { /* optional */ }
    }
    return false;
  }

  function pendingWrites() {
    var count = pendingSaves;
    var close = window.GBSlidesClose;
    if (close && typeof close.pending === "function") {
      try { count = Math.max(count, Number(close.pending()) || 0); } catch (error) { /* optional */ }
    }
    return count;
  }

  function conflictPending() {
    var close = window.GBSlidesClose;
    if (close && typeof close.conflict === "function") {
      try { return !!close.conflict(); } catch (error) { /* optional */ }
    }
    return false;
  }

  function deriveSaveState() {
    if (isOffline()) return "offline";
    if (pendingWrites() > 0) return "saving";
    if (lastSaveResult === "failed") return "failed";
    if (conflictPending()) return "failed";
    if (isLocalDeck()) return "local";
    var meta = deckMeta();
    if (meta.id && meta.persisted !== false) return "saved";
    return "local";
  }

  function setSaveState(state) {
    var node = byId("slidesSaveState");
    if (!node) return;
    if (node.getAttribute("data-state") !== state) node.setAttribute("data-state", state);
  }

  function updateDestination() {
    var node = byId("slidesDestination");
    if (!node) return;
    var meta = deckMeta();
    var target = meta.saveTarget || {};
    var saved = meta.persisted !== false && !!meta.id;
    var key;
    var label;
    var state;
    if (conflictPending()) {
      key = "slides-outline-local-only";
      label = t(key, "Local only");
      state = "local";
    } else if (!saved) {
      key = "slides-outline-local-only";
      label = t(key, "Local only");
      state = "local";
    } else {
      key = "docs-saved-to-drive";
      label = t(key, "Saved to Drive");
      state = "drive";
    }
    var path = target.path || target.bucket || "";
    node.setAttribute("data-destination", state);
    node.setAttribute("data-i18n-title", key);
    node.setAttribute("title", path ? label + " · " + path : label);
    var text = node.querySelector ? node.querySelector("[data-destination-label]") : null;
    if (text) {
      text.textContent = label;
      text.setAttribute("data-i18n", key);
    }
  }

  function updateCollab() {
    var node = byId("slidesCollabState");
    if (!node) return;
    var online = true;
    if (isOffline() || isLocalDeck()) {
      online = false;
    } else {
      var collab = window.GBCollab;
      if (collab && typeof collab.isConnected === "function") {
        try { online = !!collab.isConnected(); } catch (error) { online = true; }
      }
    }
    var key = online ? "status-online" : "status-offline";
    var label = t(key, online ? "Online" : "Offline");
    node.setAttribute("data-collab", online ? "online" : "offline");
    node.setAttribute("data-i18n-title", key);
    node.setAttribute("title", label);
    var text = node.querySelector ? node.querySelector(".slides-collab-label") : null;
    if (text) {
      text.textContent = label;
      text.setAttribute("data-i18n", key);
    }
  }

  function refresh() {
    setSaveState(deriveSaveState());
    updateDestination();
    updateCollab();
  }

  function isDrawerWidth(root, main) {
    try {
      if (typeof window.matchMedia === "function" &&
          window.matchMedia("(max-width: 760px)").matches) return true;
    } catch (error) { /* fall through to container width */ }
    // #4186 — a desktop window can be narrow while the browser viewport is
    // wide; the drawer breakpoint follows the app container, not the viewport.
    var node = main || root;
    if (node && typeof node.getBoundingClientRect === "function") {
      var rect = node.getBoundingClientRect();
      if (rect && rect.width > 0 && rect.width <= 760) return true;
    }
    if (node && node.clientWidth > 0 && node.clientWidth <= 760) return true;
    if (root && root.clientWidth > 0 && root.clientWidth <= 760) return true;
    return false;
  }

  function openFiles() {
    var root = appRoot() || document;
    var main = root.querySelector ? root.querySelector(".slides-main") : null;
    var narrow = isDrawerWidth(root, main);
    if (main && narrow) {
      main.classList.add("sidebar-open");
      var toggle = byId("slidesSidebarToggle");
      if (toggle) toggle.setAttribute("aria-expanded", "true");
    }
    var tab = root.querySelector ? root.querySelector('#slides-sidebar [data-sidebar-tab="files"]') : null;
    if (tab && typeof tab.click === "function") tab.click();
  }

  function isSheetOpen(sheet) {
    if (!sheet) return false;
    if (typeof sheet.matches === "function") {
      try { if (sheet.matches(":popover-open")) return true; } catch (error) { /* fallback */ }
    }
    return !!(sheet.hasAttribute && sheet.hasAttribute("open"));
  }

  function bindSheetPair(toggleId, sheetId) {
    var toggle = byId(toggleId);
    var sheet = byId(sheetId);
    if (!toggle || !sheet) return;
    toggle.setAttribute("aria-controls", sheetId);
    var sync = function () {
      toggle.setAttribute("aria-expanded", isSheetOpen(sheet) ? "true" : "false");
    };
    on(toggle, "click", function () { later(sync, 0); });
    on(sheet, "toggle", function () {
      var open = isSheetOpen(sheet);
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
      if (!open && !document.querySelector(".sl-insert-dialog") && typeof toggle.focus === "function") {
        try { toggle.focus(); } catch (error) { /* optional */ }
      }
    });
    sync();
  }

  function bindSheets() {
    bindSheetPair("slidesCreateToggle", "slidesCreateSheet");
    bindSheetPair("slidesFormatToggle", "slidesFormatSheet");
  }

  function isSaveUrl(url) {
    return /\/api\/slides\/save(?:[/?]|$)/.test(String(url || ""));
  }

  function saveUrlFromDetail(detail) {
    var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
    if (!path && detail.elt && detail.elt.id === "presTitle") path = "/api/slides/save";
    return path;
  }

  function bodyFromXhr(xhr) {
    try {
      return xhr && xhr.responseText ? JSON.parse(xhr.responseText) : null;
    } catch (error) {
      return null;
    }
  }

  function isDurableSave(body) {
    if (!body || body.success === false || body.ok === false) return false;
    if (body.fidelity === "not_written") return false;
    if (body.reason === "text_patch_failed") return false;
    if (body.durable === true || body.server_id || body.serverId) return true;
    var target = body.target || body.save_target;
    if (target && (target.path || target.bucket)) return true;
    var writeBack = body.write_back;
    return !!(writeBack && writeBack.state === "ok" && (writeBack.path || writeBack.bucket));
  }

  function installFetchWatch() {
    if (typeof window.fetch !== "function" || window.__gbSlidesShellFetchWatch) return;
    window.__gbSlidesShellFetchWatch = true;
    var nativeFetch = window.fetch;
    window.fetch = function (input, init) {
      var url = typeof input === "string" ? input : (input && input.url) || "";
      var save = isSaveUrl(url);
      if (save) {
        pendingSaves += 1;
        lastSaveResult = "";
        refresh();
      }
      var result;
      try {
        result = nativeFetch.apply(window, arguments);
      } catch (error) {
        if (save) {
          pendingSaves = Math.max(0, pendingSaves - 1);
          lastSaveResult = "failed";
          refresh();
        }
        throw error;
      }
      if (save && result && typeof result.then === "function") {
        result.then(function (response) {
          pendingSaves = Math.max(0, pendingSaves - 1);
          lastSaveResult = response && response.ok === false ? "failed" : "saved";
          later(refresh, 0);
        }, function () {
          pendingSaves = Math.max(0, pendingSaves - 1);
          lastSaveResult = "failed";
          refresh();
        });
      }
      return result;
    };
  }

  function bindDocumentEvents() {
    docOn("htmx:beforeRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isSaveUrl(saveUrlFromDetail(detail))) return;
      pendingSaves += 1;
      lastSaveResult = "";
      refresh();
    });
    docOn("htmx:afterRequest", function (event) {
      var detail = (event && event.detail) || {};
      if (!isSaveUrl(saveUrlFromDetail(detail))) return;
      pendingSaves = Math.max(0, pendingSaves - 1);
      var body = bodyFromXhr(detail.xhr);
      if (detail.successful === false) lastSaveResult = "failed";
      else if (body && (body.success === false || body.ok === false)) lastSaveResult = "failed";
      else if (body && !isDurableSave(body)) lastSaveResult = "";
      else lastSaveResult = "saved";
      later(refresh, 0);
    });
    docOn("htmx:afterSwap", function () { later(refresh, 0); });
    docOn("gb:slides-deck-open", function () { lastSaveResult = ""; refresh(); });
    docOn("localeChanged", refresh);
    docOn("i18n:localeChanged", refresh);
    docOn("visibilitychange", refresh);
    winOn("online", refresh);
    winOn("offline", refresh);
    winOn("gb:slides-save-state", refresh);
  }

  function bindShell() {
    if (shellBound) return;
    if (!appRoot() && !byId("slidesSaveState")) return;
    shellBound = true;
    var fileButton = byId("slidesFileBtn");
    if (fileButton) {
      on(fileButton, "click", function (event) {
        if (event && event.preventDefault) event.preventDefault();
        openFiles();
      });
    }
    docOn("click", function (event) {
      var target = event && event.target;
      var tab = target && typeof target.closest === "function"
        ? target.closest("[data-sidebar-tab]") : null;
      if (!tab) return;
      later(function () {
        var tabs = queryAll(".sidebar-tab");
        for (var i = 0; i < tabs.length; i += 1) {
          tabs[i].setAttribute("aria-selected", tabs[i] === tab ? "true" : "false");
        }
      }, 0);
    });
    bindSheets();
    installFetchWatch();
    bindDocumentEvents();
    refresh();
    if (typeof window.setInterval === "function") {
      window.setInterval(refresh, 5000);
    }
  }

  function menuForButton(btn) {
    var menus = queryAll(".toolbar-overflow-menu");
    for (var i = 0; i < menus.length; i += 1) {
      if (menus[i] && menus[i].__tbBtn === btn) return menus[i];
    }
    return null;
  }

  function filterMenu(menu, query) {
    if (!menu || typeof menu.querySelectorAll !== "function") return;
    var needle = String(query || "").trim().toLowerCase();
    var entries = menu.querySelectorAll(
      '.tb-overflow-item[role="menuitem"], .tb-overflow-item[role="menuitemcheckbox"]'
    );
    for (var i = 0; i < entries.length; i += 1) {
      var label = entries[i].getAttribute("data-command-label") || entries[i].textContent || "";
      entries[i].hidden = !!needle && String(label).toLowerCase().indexOf(needle) === -1;
    }
  }

  function decorateMenu(menu) {
    if (!menu || typeof document.createElement !== "function") return;
    if (typeof menu.querySelector === "function" && menu.querySelector(".tb-overflow-search")) return;
    var entries = typeof menu.querySelectorAll === "function" ? menu.querySelectorAll(
      '.tb-overflow-item[role="menuitem"], .tb-overflow-item[role="menuitemcheckbox"]'
    ) : [];
    if (!entries || !entries.length) return;
    var input = document.createElement("input");
    input.type = "search";
    input.className = "tb-overflow-search";
    input.setAttribute("role", "searchbox");
    input.setAttribute("autocomplete", "off");
    input.setAttribute("aria-label", t("action-search", "Search"));
    input.setAttribute("placeholder", t("action-search", "Search"));
    on(input, "input", function () { filterMenu(menu, input.value); });
    if (typeof menu.insertBefore === "function" && menu.firstChild) {
      menu.insertBefore(input, menu.firstChild);
    } else if (typeof menu.appendChild === "function") {
      menu.appendChild(input);
    }
    if (typeof input.focus === "function") {
      try { input.focus(); } catch (error) { /* optional */ }
    }
  }

  function bindOverflowButton(btn) {
    if (!btn || btn.__gbSlidesSearchBound) return;
    btn.__gbSlidesSearchBound = true;
    on(btn, "click", function () {
      later(function () {
        var menu = menuForButton(btn);
        if (menu && !menu.hidden) decorateMenu(menu);
      }, 0);
    });
  }

  var collapseTimer = 0;
  var collapseSignature = "";
  function overflowPriority(el, index) {
    var declared = el && typeof el.getAttribute === "function" ? el.getAttribute("data-command-priority") : "";
    if (declared !== null && declared !== "") {
      var parsed = Number(declared);
      if (isFinite(parsed)) return parsed;
    }
    return 100 + index;
  }

  /* #4194 — primary document actions stay in the visible row at desktop
     widths; only secondary commands collapse into the overflow menu. */
  function isPinnedCommand(el) {
    if (!el) return false;
    if (el.id === "slidesSaveBtn" || el.id === "slidesSavePptxBtn") return true;
    return !!(el.getAttribute && el.getAttribute("data-command-pinned") === "true");
  }

  /* #4195 — collapse lower-priority commands into the labeled, searchable
     overflow before the row develops an internal horizontal scroll. Collapsed
     controls stay in the DOM (display is not hidden) so the shared overflow
     menu still lists them with their labels and shortcuts. */
  function collapseToolbar() {
    var root = document.querySelector(".slides-toolbar-row-main .toolbar-center");
    if (!root || typeof root.querySelectorAll !== "function") return false;
    var selector = "button, select, input, .sl-color, label, [role='button']";
    var items = [];
    var raw = root.querySelectorAll(selector);
    for (var i = 0; i < raw.length; i += 1) {
      var el = raw[i];
      if (!el || el.classList.contains("toolbar-overflow-btn")) continue;
      if (el.closest && el.closest(".toolbar-overflow-menu")) continue;
      if (el.closest && el.closest(".gb-command-sheet")) continue;
      el.classList.remove("tb-overflow-collapsed");
      if (isPinnedCommand(el)) continue;
      items.push(el);
    }
    var groups = root.querySelectorAll(".toolbar-group");
    for (var g = 0; g < groups.length; g += 1) groups[g].classList.remove("tb-overflow-collapsed");
    var guard = 0;
    // #4195 — the row-level chevron lives outside the center strip now, so the
    // center must fit exactly; subtracting a fixed reserve collapsed every
    // command even at desktop widths once scrollWidth reached clientWidth.
    while (items.length && root.scrollWidth > root.clientWidth + 1 && guard < 200) {
      var visible = [];
      for (var j = 0; j < items.length; j += 1) {
        if (!items[j].classList.contains("tb-overflow-collapsed")) visible.push({ el: items[j], idx: j });
      }
      if (!visible.length) break;
      visible.sort(function (a, b) {
        return overflowPriority(b.el, b.idx) - overflowPriority(a.el, a.idx);
      });
      visible[0].el.classList.add("tb-overflow-collapsed");
      guard += 1;
    }
    for (var k = 0; k < groups.length; k += 1) {
      var kids = groups[k].querySelectorAll("button, select, input, .sl-color, label, [role='button']");
      if (!kids.length) continue;
      var all = true;
      for (var m = 0; m < kids.length; m += 1) {
        if (!kids[m].classList.contains("tb-overflow-collapsed")) { all = false; break; }
      }
      if (all) groups[k].classList.add("tb-overflow-collapsed");
    }
    var signature = "";
    for (var s = 0; s < items.length; s += 1) {
      if (items[s].classList.contains("tb-overflow-collapsed")) signature += (items[s].id || s) + ",";
    }
    for (var t = 0; t < groups.length; t += 1) {
      if (groups[t].classList.contains("tb-overflow-collapsed")) signature += "g" + t + ",";
    }
    if (signature === collapseSignature) return false;
    collapseSignature = signature;
    return true;
  }

  function scheduleCollapse() {
    if (collapseTimer && typeof window.clearTimeout === "function") window.clearTimeout(collapseTimer);
    collapseTimer = later(function () {
      collapseTimer = 0;
      if (collapseToolbar()) {
        try { window.dispatchEvent(new Event("resize")); } catch (error) { /* optional */ }
      }
    }, 60);
  }

  function enhanceOverflow() {
    // #4195 — one row-level overflow button per toolbar row. Initializing the
    // nested .toolbar-center as its own root used to create a second chevron
    // and a menu that omitted the .toolbar-right injected tools.
    var roots = queryAll(".slides-toolbar-row");
    for (var i = 0; i < roots.length; i += 1) {
      var root = roots[i];
      if (!root || typeof root.querySelector !== "function") continue;
      bindOverflowButton(root.querySelector(".toolbar-overflow-btn"));
    }
    scheduleCollapse();
  }

  function init() {
    if (window.GBToolbarOverflow) {
      window.GBToolbarOverflow.init({
        roots: ".slides-toolbar-row",
        commandSelector: "button, select, input, .sl-color, label, [role='button']",
        moreKey: "slides-overflow-more",
        moreFallback: "More commands",
        emptyKey: "slides-overflow-empty",
        emptyFallback: "No hidden commands",
        ensurePosition: true
      });
      enhanceOverflow();
    }
    bindShell();
    winOn("resize", scheduleCollapse);
  }

  window.gbSlidesRefreshShellState = refresh;
  window.slidesInitToolbarOverflow = init;
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
  later(init, 300);
  later(init, 1200);
})(window, document);
