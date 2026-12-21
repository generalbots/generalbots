(function (window) {
  "use strict";
  var WM = window.__GBWindowManager;
  if (!WM) return;
  var WindowManager = WM.WindowManager;
  var APPS_REGISTRY = WM.APPS_REGISTRY;
  var CATEGORY_LABELS = WM.CATEGORY_LABELS;
  var isCoreAppId = WM.isCoreAppId;

  // #4155 — a tile carries its search vocabulary in `data-search-terms`; the
  // attribute is escaped because the terms are translated text.
  function escapeTileAttr(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/"/g, "&quot;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");
  }
  // #4155 — one launcher search index per app: the visible (localized) label,
  // the canonical registry name, the id and the locale aliases all address the
  // same tile. A translated label alone hid "Docs" behind "Documentos", and
  // two apps sharing one label made the results indistinguishable.
  function launcherSearchTerms(app) {
    if (!app) return [];
    var terms = [];
    function add(value) {
      var term = String(value == null ? "" : value).replace(/\s+/g, " ").trim();
      if (!term) return;
      for (var i = 0; i < terms.length; i += 1) {
        if (terms[i].toLowerCase() === term.toLowerCase()) return;
      }
      terms.push(term);
    }
    add(window.gbAppTitle ? window.gbAppTitle(app) : app.title);
    add(app.title);
    add(app.id);
    var aliases = "";
    if ((window.gbTOptional || window.gbT) && app.id) {
      var lookup = window.gbTOptional || window.gbT;
      aliases = lookup("app-" + app.id + "-aliases", "");
    }
    String(aliases || "").split(",").forEach(add);
    return terms;
  }
  // Accents are folded so "Reuniões" is found by "reunioes"; the visible label
  // is never rewritten.
  function foldLauncherSearch(value) {
    var text = String(value == null ? "" : value).toLowerCase();
    try {
      text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    } catch (e) {
      // Older engines keep the accented form; the label still matches exactly.
    }
    return text;
  }
  function launcherSearchIndex(app) {
    return foldLauncherSearch(launcherSearchTerms(app).join(" "));
  }
  function tileSearchIndex(app) {
    return launcherSearchIndex(app);
  }
  // #4155 — shared launcher search vocabulary (label + canonical name + locale
  // aliases), available to any other launcher search field.
  WM.launcherSearchTerms = launcherSearchTerms;
  WM.launcherSearchIndex = launcherSearchIndex;
  WM.foldLauncherSearch = foldLauncherSearch;

  // Launch resolution is not the launcher list. `window.APPS_REGISTRY` is the
  // product-filtered view the start menu renders from, so an app the product
  // does not list (`apps=`/`preview_apps=`) is missing there even though the
  // shell still serves its route and deep link. The unfiltered
  // `WM.APPS_REGISTRY` keeps every addressable app, so a programmatic or
  // restored launch resolves `hxGet` there instead of returning an empty
  // shell. Menu visibility is unchanged: this lookup never adds tiles.
  function resolveLaunchApp(id) {
    var visible = window.APPS_REGISTRY || APPS_REGISTRY || [];
    var full = WM.APPS_REGISTRY || [];
    var fallback = null;
    for (var j = 0; j < full.length; j += 1) {
      if (full[j] && full[j].id === id) { fallback = full[j]; break; }
    }
    for (var i = 0; i < visible.length; i += 1) {
      if (!visible[i] || visible[i].id !== id) continue;
      // A filtered entry that cannot name its own content still leaves the
      // unfiltered entry as the authority for this id.
      if (typeof visible[i].hxGet === "string" || !fallback) return visible[i];
      break;
    }
    return fallback;
  }
  WM.resolveLaunchApp = resolveLaunchApp;

  WM.defineMethods(WindowManager.prototype, {
  toggleStartMenu() {
    if (this.startMenuOpen) {
      this.closeStartMenu();
    } else {
      this.openStartMenu();
    }
  },

  openStartMenu() {
    if (this.startMenuOpen) return;
    this.closeStartMenu();
    const overlay = document.createElement("div");
    overlay.id = "startMenuOverlay";
    overlay.className = "start-menu-overlay";
    overlay.onclick = (e) => { if (e.target === overlay) this.closeStartMenu(); };

    const menu = document.createElement("div");
    menu.id = "startMenu";
    menu.className = "start-menu";
    menu.innerHTML = this._buildStartMenuHTML();
    menu.addEventListener("click", (e) => e.stopPropagation());
    // #4155 — tiles are role="button" tabindex="0"; Enter/Space must launch the
    // focused app like a native button, and unavailable tiles stay inert.
    menu.addEventListener("keydown", (e) => {
      if (e.key !== "Enter" && e.key !== " " && e.key !== "Spacebar") return;
      const tile = e.target && e.target.closest ? e.target.closest(".start-menu-app") : null;
      if (!tile || tile.classList.contains("is-unavailable")) return;
      e.preventDefault();
      tile.click();
    });

    overlay.appendChild(menu);
    document.body.appendChild(overlay);
    document.body.classList.add("start-menu-open");
    this.startMenuOpen = true;

    const startBtn = document.getElementById("startBtn");
    if (startBtn) {
      const anchorRect = startBtn.getBoundingClientRect();
      const menuW = menu.offsetWidth || 660;
      const menuH = menu.offsetHeight || 560;
      const margin = 8;
      const left = Math.min(
        Math.max(margin, anchorRect.left),
        Math.max(margin, window.innerWidth - menuW - margin),
      );
      let top = anchorRect.top - menuH - margin;
      if (top < margin) {
        top = Math.max(margin, window.innerHeight - menuH - margin);
      }
      menu.style.position = "fixed";
      menu.style.margin = "0";
      menu.style.left = `${left}px`;
      menu.style.top = `${top}px`;
    }

    const input = menu.querySelector("#startMenuSearchInput");
    if (input) {
      setTimeout(() => input.focus(), 100);
      input.addEventListener("input", () => this._filterStartMenu());
    }
    if (typeof WM.startMenuUserEnsure === "function") WM.startMenuUserEnsure();

    const previewSwitch = menu.querySelector("#startMenuPreviewSwitch");
    if (previewSwitch) {
      previewSwitch.addEventListener("change", () => {
        if (window.GBPreviewMode) window.GBPreviewMode.set(previewSwitch.checked);
        else this._refreshStartMenuBody();
      });
    }
    if (!this._startMenuPreviewHandler) {
      this._startMenuPreviewHandler = (e) => {
        if (!this.startMenuOpen) return;
        const sw = document.querySelector("#startMenuPreviewSwitch");
        const on = window.GBPreviewMode ? window.GBPreviewMode.isOn() : !!(e && e.detail && e.detail.preview);
        if (sw) sw.checked = on;
        this._refreshStartMenuBody();
      };
      window.addEventListener("gb-preview-changed", this._startMenuPreviewHandler);
      window.addEventListener("gb-apps-catalog-loaded", this._startMenuPreviewHandler);
    }

    document.addEventListener("keydown", this._startMenuKeyHandler);
  },

  _refreshStartMenuBody() {
    if (!this.startMenuOpen) return;
    const body = document.getElementById("startMenuBody");
    if (!body) return;
    const input = document.getElementById("startMenuSearchInput");
    const query = input ? input.value : "";
    const full = this._buildStartMenuHTML();
    const tmp = document.createElement("div");
    tmp.innerHTML = full;
    const nextBody = tmp.querySelector("#startMenuBody");
    if (nextBody) body.innerHTML = nextBody.innerHTML;
    if (input && query) {
      input.value = query;
      this._filterStartMenu();
    }
  },

  closeStartMenu() {
    const overlay = document.getElementById("startMenuOverlay");
    if (overlay) overlay.remove();
    document.body.classList.remove("start-menu-open");
    this.startMenuOpen = false;
    document.removeEventListener("keydown", this._startMenuKeyHandler);
  },

  _buildStartMenuHTML() {
    const tr = (key, fallback) =>
      window.gbT ? window.gbT(key, fallback) : fallback;
    const recent = this.getRecentApps();
    const categories = ["ai", "business", "office", "dev", "system"];

    const product = window.productConfig || null;
    const productApps = product && Array.isArray(product.apps) ? product.apps : null;
    const productPreviewApps = product && Array.isArray(product.preview_apps)
      ? product.preview_apps
      : null;
    const allowedIds = (list) => new Set((list || [])
      .map(function (a) { return String(a).toLowerCase(); })
      .filter(function (a) {
        return !(typeof window.isAppHidden === "function" && window.isAppHidden(a));
      }));
    const enabledApps = productApps ? allowedIds(productApps) : null;
    // #3363 — a preview surface is listable only when preview mode is on AND
    // the product opted in (`apps=` or `preview_apps=`). A missing or empty
    // registry is not permission, so the preview launchers stay hidden.
    const previewAllowed = allowedIds(productApps);
    allowedIds(productPreviewApps).forEach(function (id) { previewAllowed.add(id); });
    const previewOn = !!(window.GBPreviewMode && window.GBPreviewMode.isOn());
    const isPreviewEntry = (app) =>
      app.preview === true ||
      app.launcher_visibility === "preview" ||
      !!(WM.isPreviewId && WM.isPreviewId(app.id));
    const listable = (app) => {
      // #3377/#3378/#3436 — internal surfaces (Preview, Minutes) and
      // administrator consoles are never start-menu tiles.
      if (app.internal === true || app.launcher_visibility === "internal") return false;
      if (app.admin === true || app.launcher_visibility === "admin") {
        return !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
      }
      if (isPreviewEntry(app)) {
        return previewOn && previewAllowed.has(String(app.id).toLowerCase());
      }
      return true;
    };

    let html = `<div class="start-menu-search-wrap"><div class="start-menu-search">
      <svg viewBox="0 0 24 24" fill="none" stroke-width="2"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>
      <input type="text" id="startMenuSearchInput" aria-label="${tr('start-menu-search', 'Search apps')}" placeholder="${tr('start-menu-search-placeholder', 'Type to find an app…')}"/>
    </div><label class="gb-side-switch start-menu-preview-switch" title="${tr('sidebar-preview-hint', 'Show the applications that are still in preview')}"><span class="gb-side-preview-label">${tr('sidebar-preview', 'Preview mode')}</span><input type="checkbox" id="startMenuPreviewSwitch"${previewOn ? " checked" : ""} aria-label="${tr('sidebar-preview-toggle', 'Toggle preview mode')}"><span class="gb-side-switch-slider"></span></label></div>`;

    html += `<div class="start-menu-body" id="startMenuBody">`;

    if (recent.length > 0) {
      html += `<div class="start-menu-recent"><div class="start-menu-section-title">${tr('start-menu-recent', 'Recent')}</div><div class="start-menu-grid">`;
      recent.forEach(function (app) {
        var inRegistry = (window.APPS_REGISTRY || APPS_REGISTRY).some(function (a) { return a.id === app.id; });
        if (!listable(app)) return;
        if (!enabledApps || enabledApps.has(app.id) || isPreviewEntry(app) || inRegistry || (app.launcher_visibility === "always")) {
          html += this._appTileHTML(app);
        }
      }.bind(this));
      html += `</div></div>`;
    }

    categories.forEach(function (cat) {
      var apps = (window.APPS_REGISTRY || APPS_REGISTRY).filter(function (a) {
        if (!listable(a)) return false;
        return !a.toolwindow && String(a.id).indexOf("vibe-") !== 0 &&
          (a.launcher_default !== false || a.preview) && a.category === cat;
      });
      if (enabledApps) {
        apps = apps.filter(function (a) {
          // listable() already enforced preview mode + product opt-in.
          if (isPreviewEntry(a)) return true;
          if (a.id.startsWith("bot-") || a.id.startsWith("vibeapp-") || isCoreAppId(a.id)) return true;
          if (a.launcher_visibility === "always") return true;
          return enabledApps.has(a.id);
        });
      }
      if (!apps.length) return;
      html += `<div class="start-menu-category" data-category="${cat}"><div class="start-menu-section-title">${tr('category-' + cat, CATEGORY_LABELS[cat] || cat)}</div><div class="start-menu-grid">`;
      apps.forEach(function (app) { html += this._appTileHTML(app); }.bind(this));
      html += `</div></div>`;
    }.bind(this));

    html += `<div id="startMenuEmpty" class="start-menu-filter-empty" style="display:none">${tr('start-menu-no-apps', 'No apps found')}</div>`;
    html += `</div>`;

    html += `<div class="start-menu-footer">
      ${typeof WM.startMenuUserFooterHTML === "function" ? WM.startMenuUserFooterHTML() : ""}
      <button type="button" class="start-menu-settings-btn" id="startMenuSettingsBtn" aria-label="${tr('launcher-settings', 'Settings')}" title="${tr('launcher-settings-file-associations-hint', 'Open Settings, including File associations')}" onclick="window.WindowManager.closeStartMenu(); window.WindowManager.openDeepLink('settings', { section: 'file-associations' }, {});">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>
        <span>${tr('launcher-settings', 'Settings')}</span>
      </button>
      <div class="start-menu-power" role="button" tabindex="0" title="Power" data-i18n-title="power-menu-title" aria-label="Power" data-i18n-aria-label="power-menu-title" onclick="window.PowerMenu && window.PowerMenu.open()">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" width="18" height="18"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>
      </div>
    </div>`;

    return html;
  },

  _appTileHTML(app) {
    const iconColor = app.color || "#88ccff";
    const label = window.gbAppTitle ? window.gbAppTitle(app) : app.title;
    // #4155 — unique accessible name + search index (label, canonical name,
    // id, locale aliases). The label text alone is no longer the whole index.
    const ariaLabel = escapeTileAttr(label);
    const searchTerms = escapeTileAttr(tileSearchIndex(app));
    if (app.unavailable_reason) {
      const reason = String(app.unavailable_reason).replace(/"/g, "&quot;").replace(/</g, "&lt;");
      return `<div class="start-menu-app is-unavailable" data-app-id="${app.id}" aria-disabled="true" aria-label="${ariaLabel} — ${reason}" data-search-terms="${searchTerms}" title="${reason}">
        <div class="start-menu-app-icon" style="background:${iconColor}22;color:${iconColor}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${app.icon}</svg></div>
        <div class="start-menu-app-label">${label}</div>
        <div class="start-menu-app-reason">${reason}</div>
      </div>`;
    }
    return `<div class="start-menu-app" role="button" tabindex="0" data-app-id="${app.id}" aria-label="${ariaLabel}" data-search-terms="${searchTerms}" onclick="window.WindowManager.launchFromMenu('${app.id}', '${label.replace(/'/g, "\\'")}', '${app.hxGet}')">
      <div class="start-menu-app-icon" style="background:${iconColor}22;color:${iconColor}"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${app.icon}</svg></div>
      <div class="start-menu-app-label">${label}</div>
    </div>`;
  },

  _filterStartMenu() {
    const input = document.getElementById("startMenuSearchInput");
    const raw = input ? input.value : "";
    const needle = foldLauncherSearch(raw);
    const tokens = needle.split(/\s+/).filter(Boolean);
    const body = document.getElementById("startMenuBody");
    if (!body) return;
    const tiles = body.querySelectorAll(".start-menu-app");
    const categories = body.querySelectorAll(".start-menu-category");
    const recent = body.querySelector(".start-menu-recent");
    const empty = document.getElementById("startMenuEmpty");
    let anyVisible = false;

    tiles.forEach((tile) => {
      const label = (tile.querySelector(".start-menu-app-label")?.textContent || "").toLowerCase();
      const indexed = tile.getAttribute("data-search-terms");
      const haystack = indexed != null ? indexed : foldLauncherSearch(label);
      const match = !tokens.length || tokens.every((token) => haystack.indexOf(token) !== -1);
      tile.style.display = match ? "" : "none";
      if (match) anyVisible = true;
    });

    categories.forEach((cat) => {
      let allHidden = true;
      cat.querySelectorAll(".start-menu-app").forEach((t) => {
        if (t.style.display !== "none") allHidden = false;
      });
      cat.style.display = (tokens.length && allHidden) ? "none" : "";
    });

    if (recent) {
      let recentHidden = true;
      recent.querySelectorAll(".start-menu-app").forEach((t) => {
        if (t.style.display !== "none") recentHidden = false;
      });
      recent.style.display = (tokens.length && recentHidden) ? "none" : "";
    }

    if (empty) empty.style.display = anyVisible ? "none" : "";
  },

  launchFromMenu(id, title, hxGet, opts) {
    // #3661 — the menu call is `launchFromMenu(id, title, hxGet)`, but a
    // launcher may carry explicit geometry as the third argument (or a fourth
    // `opts`). Normalize both forms so `{width,height}` reaches `open()`.
    if (hxGet && typeof hxGet === "object") {
      opts = hxGet;
      hxGet = "";
    }
    opts = opts || {};
    this.closeStartMenu();
    const app = resolveLaunchApp(id);
    const accessReason = WM.appAccessReason && WM.appAccessReason(id);
    if (accessReason && typeof this._openAccessDenied === "function") {
      this._openAccessDenied(id, title || (app && app.title) || id, opts, accessReason);
      return;
    }
    // A restored launcher or a programmatic call may pass only the id. The
    // registry still names the window, so fill the title from it.
    if (!title && app) {
      title = window.gbAppTitle ? window.gbAppTitle(app) : app.title;
    }
    const hasLaunchOptions = Object.keys(opts).some((key) => key !== "noMaximize");
    const deepLinkValues = app && app.deep_link_params;
    if (!hasLaunchOptions && deepLinkValues && !Array.isArray(deepLinkValues) &&
        typeof deepLinkValues === "object" && Object.keys(deepLinkValues).length) {
      this.openDeepLink(id, deepLinkValues);
      return;
    }
    if (!hxGet && app && typeof app.hxGet === "string") hxGet = app.hxGet;
    const existed = this.getWindow(id) !== null;
    this.open(id, title, "", Object.assign({ noMaximize: id === "vibe" }, opts));
    if (!existed) {
      // #4505 — a fresh launcher launch carries no deep-link params; do not
      // inherit a project/context left in the global params by another window.
      const launchedHost = document.getElementById(`window-${id}`);
      const launchedBody = document.getElementById(`window-body-${id}`);
      if (launchedHost) launchedHost.__gbWindowParams = {};
      if (launchedBody) launchedBody.__gbWindowParams = {};
    }
    // #3661 — the launch path always ends with the workspace clamp, even when
    // an explicit size or the cascade offset was applied by `open()`.
    if (typeof this._clampWindowIntoView === "function") {
      this._clampWindowIntoView(id);
    }
    if (existed) return;
    if (!hxGet) return;
    const record = this.openWindows.find((entry) => entry.id === id);
    const stillAllowed = () => this.openWindows.includes(record) && !(WM.appAccessReason && WM.appAccessReason(id));
    const sep = hxGet.indexOf("?") === -1 ? "?" : "&";
    fetch(hxGet + sep + "_=" + Date.now()).then((r) => r.text()).then((html) => {
      if (!stillAllowed()) return;
      const body = document.getElementById(`window-body-${id}`);
      if (body) this._injectBodyContent(id, html);
    }).catch(() => {
      if (!stillAllowed()) return;
      const body = document.getElementById(`window-body-${id}`);
      if (body) this._injectBodyContent(id, `<div style="padding:20px"><h3>${title}</h3><p>${window.gbT ? window.gbT('app-loading', 'Application loading…') : 'Application loading…'}</p></div>`);
    });
  },

  });

  window.addEventListener("localeChanged", function () {
    var wm = window.WindowManager;
    if (!wm || !wm.startMenuOpen) return;
    var current = document.getElementById("startMenuSearchInput");
    var query = current ? current.value : "";
    wm.closeStartMenu();
    wm.openStartMenu();
    var input = document.getElementById("startMenuSearchInput");
    if (input && query) {
      input.value = query;
      wm._filterStartMenu();
    }
  });
})(window);
