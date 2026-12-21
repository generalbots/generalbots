(function (window, document) {
  "use strict";
  if (window.GBLauncher) return;

  var overlay = null;
  var lastFocus = null;
  var nativeWindowMode = false;

  function t(key, fallback, vars) {
    if (window.gbT && typeof window.gbT === "function") {
      try {
        var value = window.gbT(key, fallback, vars);
        if (value) return value;
      } catch (e) {}
    }
    var text = fallback || key;
    if (vars) {
      Object.keys(vars).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(vars[name]));
      });
    }
    return text;
  }

  function catalog() {
    return window.GBDesktopCatalog || (window.__GBWindowManager && window.__GBWindowManager.desktopCatalog);
  }

  function entries() {
    var c = catalog();
    if (!c) return [];
    return c.desktopEntries();
  }

  function fold(value) {
    var text = String(value == null ? "" : value).toLowerCase();
    try {
      return text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    } catch (e) {
      return text;
    }
  }

  function entryTerms(app) {
    var c = catalog();
    var terms = [app.displayName, app.title, app.id];
    if ((window.gbTOptional || window.gbT) && app.id) {
      var lookup = window.gbTOptional || window.gbT;
      var aliases = lookup("app-" + app.id + "-aliases", "");
      String(aliases || "").split(",").forEach(function (part) { terms.push(part); });
    }
    // Product name search resolves to every installed app.
    terms.push("General Bots");
    if (c && c.formatGroups) {
      c.formatGroups().forEach(function (group) {
        if (group.target && group.target.id === app.id) {
          group.formats.forEach(function (row) { terms.push(row.ext, row.mime, row.uti); });
        }
      });
    }
    return terms.join(" ").replace(/\s+/g, " ").trim().toLowerCase();
  }

  function filterEntries(list, query) {
    var needle = fold(query).trim();
    if (!needle) return list.slice();
    var tokens = needle.split(/\s+/).filter(Boolean);
    return list.filter(function (app) {
      var haystack = fold(entryTerms(app));
      return tokens.every(function (token) { return haystack.indexOf(token) !== -1; });
    });
  }

  function categoryLabel(category) {
    var wm = window.__GBWindowManager;
    var labels = (wm && wm.CATEGORY_LABELS) || {};
    return t("category-" + category, labels[category] || category);
  }

  function iconNode(app) {
    var box = document.createElement("span");
    box.className = "gb-launcher-icon";
    box.setAttribute("aria-hidden", "true");
    if (app.color) box.style.background = "color-mix(in srgb, " + app.color + " 20%, transparent)";
    if (app.color) box.style.color = app.color;
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "2");
    svg.setAttribute("stroke-linecap", "round");
    svg.setAttribute("stroke-linejoin", "round");
    // Registry icons are trusted local markup from 01_registry.js.
    if (app.icon) svg.innerHTML = app.icon;
    box.appendChild(svg);
    return box;
  }

  function nativeInvoke(command, args) {
    var api = window.GBTAURI;
    if (!api || api.available === false || typeof api.invoke !== "function") {
      return null;
    }
    return api.invoke(command, args || {});
  }

  function finishFromLauncher() {
    if (nativeWindowMode) closeLauncherWindow();
    else close(true);
  }

  function openApp(app) {
    var wm = window.WindowManager;
    var pending = nativeInvoke("desktop_open_app_window", { appId: app.id });
    if (pending) {
      pending.then(function () { finishFromLauncher(); }, function () {
        finishFromLauncher();
        if (wm && typeof wm.openDeepLink === "function") wm.openDeepLink(app.id, {}, {});
      });
      return;
    }
    if (!wm || typeof wm.openDeepLink !== "function") return;
    finishFromLauncher();
    wm.openDeepLink(app.id, {}, {});
  }

  function openSettings() {
    var wm = window.WindowManager;
    var pending = nativeInvoke("desktop_open_settings_window", {});
    if (pending) {
      pending.then(function () { finishFromLauncher(); }, function () {
        finishFromLauncher();
        if (wm && typeof wm.openDeepLink === "function") {
          wm.openDeepLink("settings", { section: "file-associations" }, {});
        }
      });
      return;
    }
    if (!wm || typeof wm.openDeepLink !== "function") return;
    finishFromLauncher();
    wm.openDeepLink("settings", { section: "file-associations" }, {});
  }

  function requestQuit() {
    var wm = window.WindowManager;
    var pending = nativeInvoke("desktop_request_quit", {});
    if (pending) {
      pending.then(function (result) {
        if (!result || result.started === false) {
          var status = document.getElementById("gbLauncherQuitStatus");
          if (status) status.textContent = t("quit-in-progress", "Finishing quit… wait for open windows to confirm.");
        }
      }, function () {});
      return;
    }
    if (wm && typeof wm.closeAll === "function") wm.closeAll();
  }

  function closeLauncherWindow() {
    if (nativeWindowMode && window.GBTAURI && window.GBTAURI.available &&
        window.GBTAURI.window && typeof window.GBTAURI.window.getCurrentWindow === "function") {
      var win = window.GBTAURI.window.getCurrentWindow();
      if (win && typeof win.close === "function") {
        win.close();
        return;
      }
    }
    close(true);
  }

  function buildTile(app, index) {
    var tile = document.createElement("button");
    tile.type = "button";
    tile.className = "gb-launcher-tile";
    tile.setAttribute("data-app-id", app.id);
    tile.setAttribute("aria-label", app.displayName);
    tile.setAttribute("data-search-terms", entryTerms(app));
    tile.tabIndex = index === 0 ? 0 : -1;
    tile.appendChild(iconNode(app));
    var label = document.createElement("span");
    label.className = "gb-launcher-tile-label";
    label.textContent = app.displayName;
    tile.appendChild(label);
    tile.addEventListener("click", function () { openApp(app); });
    return tile;
  }

  function renderGrid(grid, list) {
    grid.textContent = "";
    if (!list.length) return;
    var order = ["ai", "business", "office", "dev", "system", "tools"];
    var grouped = {};
    list.forEach(function (app) {
      var cat = order.indexOf(app.category) === -1 ? "system" : app.category;
      if (!grouped[cat]) grouped[cat] = [];
      grouped[cat].push(app);
    });
    var first = true;
    order.forEach(function (cat) {
      if (!grouped[cat] || !grouped[cat].length) return;
      var section = document.createElement("section");
      section.className = "gb-launcher-category";
      section.setAttribute("aria-label", categoryLabel(cat));
      var heading = document.createElement("h3");
      heading.className = "gb-launcher-category-title";
      heading.textContent = categoryLabel(cat);
      section.appendChild(heading);
      var row = document.createElement("div");
      row.className = "gb-launcher-grid";
      grouped[cat].forEach(function (app) {
        row.appendChild(buildTile(app, first ? 0 : -1));
        first = false;
      });
      section.appendChild(row);
      grid.appendChild(section);
    });
  }

  function setupKeyboard(root) {
    var grid = root.querySelector("#gbLauncherGrid");
    function tiles() {
      return Array.prototype.slice.call(root.querySelectorAll(".gb-launcher-tile")).filter(function (el) {
        return el.offsetParent !== null;
      });
    }
    function moveFocus(delta) {
      var list = tiles();
      if (!list.length) return;
      var at = list.indexOf(document.activeElement);
      var next = at === -1 ? (delta > 0 ? 0 : list.length - 1) : (at + delta + list.length) % list.length;
      list.forEach(function (el, i) { el.tabIndex = i === next ? 0 : -1; });
      list[next].focus();
    }
    root.addEventListener("keydown", function (event) {
      if (event.key === "Escape" || event.key === "Esc") {
        event.preventDefault();
        closeLauncherWindow();
        return;
      }
      if (event.key === "ArrowDown" || event.key === "ArrowRight") {
        event.preventDefault();
        moveFocus(1);
      } else if (event.key === "ArrowUp" || event.key === "ArrowLeft") {
        event.preventDefault();
        moveFocus(-1);
      } else if (event.key === "Enter" && document.activeElement && document.activeElement.classList.contains("gb-launcher-tile")) {
        event.preventDefault();
        document.activeElement.click();
      }
    });
  }

  function open(options) {
    options = options || {};
    if (options.windowMode) nativeWindowMode = true;
    if (overlay) {
      focusSearch();
      return overlay;
    }
    lastFocus = document.activeElement;
    overlay = document.createElement("div");
    overlay.id = "gbLauncherOverlay";
    overlay.className = "gb-launcher-overlay" + (options.windowMode ? " is-window" : "");
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", t("launcher-title", "General Bots launcher"));
    overlay.innerHTML =
      '<div class="gb-launcher-shell">' +
      '<header class="gb-launcher-header">' +
      '<div class="gb-launcher-brand">' + t("launcher-title", "General Bots launcher") + "</div>" +
      '<div class="gb-launcher-actions">' +
      '<button type="button" class="gb-launcher-settings" id="gbLauncherSettingsBtn">' +
      '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>' +
      "<span>" + t("launcher-settings", "Settings") + "</span></button>" +
      '<button type="button" class="gb-launcher-quit" id="gbLauncherQuitBtn">' +
      "<span>" + t("launcher-quit", "Quit General Bots") + "</span></button>" +
      '<button type="button" class="gb-launcher-close" id="gbLauncherCloseBtn" aria-label="' + t("action-close", "Close") + '" title="' + t("action-close", "Close") + '">×</button>' +
      "</div></header>" +
      '<label class="gb-launcher-search" for="gbLauncherSearch">' +
      '<span class="sr-only">' + t("start-menu-search", "Search apps") + "</span>" +
      '<input id="gbLauncherSearch" type="search" autocomplete="off" spellcheck="false" placeholder="' + t("launcher-search-placeholder", "Search apps, files and tasks") + '" aria-label="' + t("start-menu-search", "Search apps") + '">' +
      "</label>" +
      '<div class="gb-launcher-grid-wrap" id="gbLauncherGrid" role="list"></div>' +
      '<p class="gb-launcher-empty" id="gbLauncherEmpty" role="status" aria-live="polite" hidden>' + t("start-menu-no-apps", "No apps found") + "</p>" +
      '<p class="gb-launcher-quit-status" id="gbLauncherQuitStatus" role="status" aria-live="polite"></p>' +
      "</div>";
    document.body.appendChild(overlay);

    var input = overlay.querySelector("#gbLauncherSearch");
    var grid = overlay.querySelector("#gbLauncherGrid");
    var empty = overlay.querySelector("#gbLauncherEmpty");
    var settingsBtn = overlay.querySelector("#gbLauncherSettingsBtn");
    var quitBtn = overlay.querySelector("#gbLauncherQuitBtn");
    var closeBtn = overlay.querySelector("#gbLauncherCloseBtn");
    function paint() {
      var list = filterEntries(entries(), input ? input.value : "");
      renderGrid(grid, list);
      if (empty) empty.hidden = list.length > 0;
      var first = grid.querySelector(".gb-launcher-tile");
      if (first) first.tabIndex = 0;
    }
    if (input) input.addEventListener("input", paint);
    if (settingsBtn) settingsBtn.addEventListener("click", openSettings);
    if (quitBtn) quitBtn.addEventListener("click", requestQuit);
    if (closeBtn) closeBtn.addEventListener("click", closeLauncherWindow);
    overlay.addEventListener("mousedown", function (event) {
      if (event.target === overlay && !nativeWindowMode) close(true);
    });
    setupKeyboard(overlay);
    paint();
    document.body.classList.add("gb-launcher-open");
    if (input) {
      window.setTimeout(function () { input.focus(); if (input.select) input.select(); }, 30);
    }
    return overlay;
  }

  function focusSearch() {
    if (!overlay) return false;
    var input = overlay.querySelector("#gbLauncherSearch");
    if (input && typeof input.focus === "function") { input.focus(); if (input.select) input.select(); }
    return !!input;
  }

  function close(restoreFocus) {
    if (!overlay) return false;
    overlay.remove();
    overlay = null;
    document.body.classList.remove("gb-launcher-open");
    if (restoreFocus !== false && !nativeWindowMode && lastFocus && typeof lastFocus.focus === "function") {
      try { lastFocus.focus(); } catch (e) {}
    }
    lastFocus = null;
    return true;
  }

  function isOpen() {
    return !!overlay;
  }

  function bootFromUrl() {
    var params;
    try { params = new URLSearchParams(window.location.search || ""); }
    catch (e) { params = null; }
    if (!params) return;
    var mode = params.get("ui");
    var app = params.get("app");
    var launcher = params.get("launcher");
    var section = params.get("section");
    if (mode === "launcher" || launcher === "1") {
      nativeWindowMode = true;
      document.documentElement.classList.add("gb-launcher-window");
      window.setTimeout(function () { open({ windowMode: true }); }, 0);
    }
    if (mode === "app") {
      nativeWindowMode = true;
      document.documentElement.classList.add("gb-native-app-window");
    }
    if (app) {
      window.setTimeout(function () {
        var c = catalog();
        var id = c ? c.canonicalId(app) : app;
        if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
          var deepParams = {};
          if (section) deepParams.section = section;
          window.WindowManager.openDeepLink(id, deepParams, {});
        }
      }, 0);
    }
  }

  function shellReadyForRequests() {
    if (!window.WindowManager) return false;
    var product = window.productConfig || null;
    if (product && product.no_security === true) return true;
    var session = window.GBSession;
    if (session && typeof session.isAuthenticated === "function") {
      return !!session.isAuthenticated();
    }
    return false;
  }

  function boot() {
    bootFromUrl();
    var requests = window.GBDesktopRequests;
    if (requests && typeof requests.installNativeBridge === "function") {
      requests.installNativeBridge({
        openLauncher: function () { open(); },
        canDeliver: shellReadyForRequests,
      });
      window.addEventListener("gb:session:ready", function () {
        if (shellReadyForRequests()) requests.drainNativeQueue();
      });
      window.addEventListener("gb-apps-catalog-loaded", function () {
        if (shellReadyForRequests()) requests.drainNativeQueue();
      });
    }
  }

  window.GBLauncher = {
    open: open,
    close: close,
    focusSearch: focusSearch,
    isOpen: isOpen,
    filterEntries: filterEntries,
    entryTerms: entryTerms,
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
})(window, document);
