"use strict";

/*
 * Command palette (#3464 / #3599).
 *
 * Discovery surface over the authorized app catalog. Ordering lives in
 * js/command-palette-rank.js (exact label/title first, then prefix, word-start,
 * substring and finally loose subsequence; ties prefer the focused app, the
 * stable application → action → help order and the localized title). Rows are
 * grouped by kind, show their destination and any required selection, and the
 * list can be widened past the page limit or narrowed with an app filter.
 *
 * Local editor toolbar actions are collected by js/command-palette-editor.js.
 *
 * Typing only narrows the list. Nothing runs until the user presses Enter or
 * clicks a row; a command that needs a value asks for it instead of guessing,
 * and closing restores the focus and the typed draft.
 */
(function () {
  if (window.GBCommandPalette) return;
  window.GBCommandPalette = {};

  var PAGE = 40;

  var state = {
    catalog: [],
    query: "",
    selected: 0,
    results: [],
    total: 0,
    limit: PAGE,
    appFilter: "",
    opener: null,
  };

  function rank() {
    return window.GBPaletteRank;
  }

  function tr(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(params[name]);
      });
    }
    return text;
  }

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function compareText(a, b) {
    var api = rank();
    if (api) return api.compareText(a, b);
    return String(a).localeCompare(String(b));
  }

  function loadCatalog() {
    var catalog = window.GBPaletteCatalog;
    if (!catalog) return Promise.resolve(state.catalog);
    return catalog.load().then(function (data) {
      if (data === null) return state.catalog;
      state.catalog = data;
      return data;
    });
  }

  function authorizedApps() {
    return window.GBPaletteCatalog
      ? window.GBPaletteCatalog.apps(state.catalog)
      : state.catalog;
  }

  function focusedAppId() {
    return window.GBPaletteCatalog ? window.GBPaletteCatalog.focusedAppId() : "";
  }

  function tours() {
    var ids = (window.GBTour && typeof window.GBTour.definitionIds === "function")
      ? window.GBTour.definitionIds()
      : [];
    return ids.map(function (id) {
      var app = (window.APPS_REGISTRY || []).filter(function (entry) { return entry.id === id; })[0] ||
        { id: id, title: id };
      return {
        id: id,
        title: tr("palette-show-tour", "Show tour: {app}", { app: app.title || id }),
        appTitle: app.title || id,
        summary: tr("palette-show-tour-hint", "Replay the guided tour"),
      };
    });
  }

  function computeResults(query) {
    var api = rank();
    if (!api) return [];
    var apps = authorizedApps();
    var focused = focusedAppId();
    var rows = api.rank({
      query: query,
      apps: apps,
      catalog: state.catalog,
      tours: tours(),
      focused: focused,
      appFilter: state.appFilter,
      localCommands: window.GBPaletteEditor
        ? window.GBPaletteEditor.collect({ focused: focused, apps: apps, appFilter: state.appFilter })
        : [],
    });
    state.total = rows.length;
    return rows.slice(0, state.limit);
  }

  function groupLabel(group) {
    if (group === "application") return tr("palette-group-apps", "Applications");
    if (group === "help") return tr("palette-group-help", "Help");
    return tr("palette-group-actions", "Actions");
  }

  function appFilterOptions(results) {
    var catalog = window.GBPaletteCatalog;
    if (!catalog) return "";
    return catalog.filterOptions(results, {
      tr: tr,
      compareText: compareText,
      catalog: state.catalog,
      appFilter: state.appFilter,
    });
  }

  function rowHtml(r, index) {
    var active = index === state.selected ? " gb-palette-item-active" : "";
    var destination = r.type === "app"
      ? tr("palette-open-app", "Open {app}", { app: r.title })
      : (r.destination || "");
    var described = r.title + (destination ? " — " + destination : "");
    if (r.summary) described += " — " + r.summary;
    if (r.needs && r.needs.length) {
      described += " — " + tr("palette-needs", "Needs: {fields}", { fields: r.needs.join(", ") });
    }
    var disabled = r.tourDisabled || r.disabled;
    var html = '<div class="gb-palette-item' + active + (disabled ? " gb-palette-item-disabled" : "") +
      '" role="option" id="gb-palette-option-' + index +
      '" data-index="' + index + '" aria-selected="' + (index === state.selected ? "true" : "false") +
      '" aria-disabled="' + (disabled ? "true" : "false") +
      '" aria-label="' + escapeHtml(described) + '" title="' + escapeHtml(described) + '">';
    if (r.type === "app") {
      html += '<span class="gb-palette-icon" style="color:' + escapeHtml(r.app.color) + '">' +
        (r.app.icon ? '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">' + r.app.icon + "</svg>" : "") + "</span>";
      html += '<span class="gb-palette-label">' + escapeHtml(r.title) + "</span>";
      html += '<span class="gb-palette-kind">' + tr("palette-kind-app", "App") + "</span>";
    } else if (r.type === "tour") {
      html += '<span class="gb-palette-label"><b>' + escapeHtml(r.title) + "</b>" +
        '<span class="gb-palette-app">' + escapeHtml(r.destination) + "</span></span>";
      html += '<span class="gb-palette-kind">' + tr("palette-kind-tour", "Tour") + "</span>";
      if (disabled && r.summary) {
        html += '<span class="gb-palette-needs">' + escapeHtml(r.summary) + "</span>";
      }
    } else if (r.type === "local") {
      html += window.GBPaletteEditor ? window.GBPaletteEditor.rowHtml(r) : "";
    } else {
      html += '<span class="gb-palette-label"><b>' + escapeHtml(r.title) + "</b>" +
        '<span class="gb-palette-app">' + escapeHtml(r.appTitle) + "</span></span>";
      html += '<span class="gb-palette-kind">' + escapeHtml((r.command && r.command.name) || "") + "</span>";
    }
    if (r.needs && r.needs.length) {
      html += '<span class="gb-palette-needs">' +
        escapeHtml(tr("palette-needs", "Needs: {fields}", { fields: r.needs.join(", ") })) + "</span>";
    }
    html += "</div>";
    return html;
  }

  /*
   * #3782 — the search input and its handlers must outlive a results
   * re-render: mount the overlay once, rewrite only the body/footer, and
   * delegate keyboard/input/change/click on the stable root exactly once.
   */
  function mountPalette(root) {
    if (root.querySelector("#gb-palette-input")) return;
    root.innerHTML = '<div class="gb-palette-head">' +
      '<input id="gb-palette-input" type="text" role="combobox" aria-expanded="true" ' +
      'aria-controls="gb-palette-body" aria-autocomplete="list" ' +
      'aria-activedescendant="" aria-label="" placeholder="" autocomplete="off"/>' +
      '<select id="gb-palette-app-filter" class="gb-palette-filter" aria-label=""></select>' +
      "</div>" +
      '<div class="gb-palette-body" id="gb-palette-body" role="listbox" aria-label=""></div>' +
      '<div class="gb-palette-footer" id="gb-palette-footer"></div>';

    root.addEventListener("keydown", function (e) { onKey(e, root); });
    root.addEventListener("input", function (e) { onQueryInput(e, root); });
    root.addEventListener("change", function (e) { onFilterChange(e, root); });
    root.addEventListener("click", function (e) { onClick(e, root); });

    var input = root.querySelector("#gb-palette-input");
    if (!input) return;
    input.value = state.query;
    var len = input.value.length;
    try { input.setSelectionRange(len, len); } catch (e) { /* input type differs */ }
    if (typeof input.focus === "function") input.focus();
  }

  function onQueryInput(e, root) {
    var target = e && e.target;
    if (!target || target.id !== "gb-palette-input") return;
    state.query = target.value;
    state.selected = 0;
    state.limit = PAGE;
    renderPalette(root);
  }

  function onFilterChange(e, root) {
    var target = e && e.target;
    if (!target || target.id !== "gb-palette-app-filter") return;
    state.appFilter = target.value || "";
    state.selected = 0;
    state.limit = PAGE;
    renderPalette(root);
  }

  function onClick(e, root) {
    var target = e && e.target;
    if (!target || typeof target.closest !== "function") return;
    if (target.closest("#gb-palette-more")) {
      state.limit += PAGE;
      renderPalette(root);
      return;
    }
    var item = target.closest(".gb-palette-item");
    if (!item) return;
    runResult(parseInt(item.getAttribute("data-index"), 10), root);
  }

  function footerHtml(results) {
    var html = "";
    if (state.total > results.length) {
      html += '<button type="button" class="gb-palette-more" id="gb-palette-more">' +
        escapeHtml(tr("palette-more", "Show {count} more ({shown} of {total})", {
          count: Math.min(PAGE, state.total - results.length),
          shown: results.length,
          total: state.total,
        })) + "</button>";
    }
    html += '<span class="gb-palette-count" role="status" aria-live="polite">' +
      escapeHtml(tr("palette-count", "{shown} of {total} results", { shown: results.length, total: state.total })) + "</span>";
    html += '<span class="gb-palette-hint">' +
      escapeHtml(tr("palette-hint", "↑↓ navigate · Enter run · Esc close · Ctrl+K toggle")) + "</span>";
    return html;
  }

  function renderPalette(root) {
    if (!root) return;
    mountPalette(root);
    var results = computeResults(state.query);
    state.results = results;
    if (state.selected == null || state.selected >= results.length) {
      state.selected = results.length ? 0 : null;
    }

    var body = root.querySelector("#gb-palette-body");
    var html = "";
    if (!results.length) {
      var reason = rank() && rank().describeEmpty
        ? rank().describeEmpty(state.query, state.appFilter)
        : { key: "palette-empty", fallback: "No matching apps or commands" };
      html += '<div class="gb-palette-empty" role="status" aria-live="polite">' + escapeHtml(tr(reason.key, reason.fallback, reason.params)) + "</div>";
    } else {
      var group = "";
      results.forEach(function (r, i) {
        if (r.group !== group) {
          group = r.group;
          html += '<div class="gb-palette-group" role="presentation">' + escapeHtml(groupLabel(group)) + "</div>";
        }
        html += rowHtml(r, i);
      });
    }
    if (body) {
      body.setAttribute("aria-label", tr("palette-results-label", "Results"));
      body.innerHTML = html;
    }
    var footer = root.querySelector("#gb-palette-footer");
    if (footer) footer.innerHTML = footerHtml(results);

    var input = root.querySelector("#gb-palette-input");
    if (input) {
      input.setAttribute("aria-label", tr("palette-aria-label", "Search apps, commands and tours"));
      input.setAttribute("placeholder", tr("palette-placeholder",
        "Search apps and commands. Or type @ <command> to send to the assistant..."));
      input.setAttribute("aria-activedescendant",
        state.selected == null ? "" : "gb-palette-option-" + state.selected);
      if (input.value !== state.query) {
        input.value = state.query;
        var len = input.value.length;
        try { input.setSelectionRange(len, len); } catch (e) { /* input type differs */ }
      }
    }

    var filter = root.querySelector("#gb-palette-app-filter");
    if (filter) {
      filter.setAttribute("aria-label", tr("palette-filter-label", "Filter by app"));
      filter.innerHTML = appFilterOptions(results);
    }

    var active = root.querySelector(".gb-palette-item-active");
    if (active && typeof active.scrollIntoView === "function") active.scrollIntoView({ block: "nearest" });
  }

  function runResult(idx) {
    var r = state.results[idx];
    if (!r) return;
    var policy = window.GBPaletteCatalog;
    if (policy && policy.canOffer && !policy.canOffer(r.appId, r.command)) return;
    if (r.command && policy && policy.commandDisposition) {
      var overlay = window.GBCommandPalette.overlay;
      if (!overlay || overlay.getAttribute("aria-busy") === "true") return;
      overlay.setAttribute("aria-busy", "true");
      policy.commandDisposition(r.command).then(function (disposition) {
        overlay.removeAttribute("aria-busy");
        if (overlay !== window.GBCommandPalette.overlay) return;
        if (disposition === "stale") return;
        if (disposition !== "route_allowed" && disposition !== "context_required") {
          if (window.GBToasts) window.GBToasts.show(
            tr(disposition === "denied" ? "error-permission-denied" : "app-service-unavailable",
              disposition === "denied" ? "Permission denied" : "Service unavailable"),
            r.title, "error");
          return;
        }
        if (policy.canOffer(r.appId, r.command)) activateResult(r);
      });
      return;
    }
    activateResult(r);
  }

  function activateResult(r) {
    closePalette();
    if (r.type === "app") {
      var app = r.app || authorizedApps().filter(function (a) { return a.id === r.appId; })[0];
      if (app && window.WindowManager) {
        window.WindowManager.launchFromMenu(app.id, app.title || app.id, app.hxGet || "/(suite/" + app.id + ".html)");
      }
      return;
    }
    if (r.type === "tour") {
      if (r.tourDisabled || r.disabled) return;
      var tourApi = window.GBTour || {};
      var tourAction = r.tourAction || r.action || "start";
      if (tourAction === "skip") {
        if (typeof tourApi.skipApp === "function") tourApi.skipApp(r.appId);
        return;
      }
      if (typeof tourApi.start !== "function") return;
      var tourOptions = { force: true };
      if (tourAction === "resume") tourOptions.resume = true;
      if (tourAction === "restart") tourOptions.restart = true;
      tourApi.start(r.appId, tourOptions);
      return;
    }
    if (r.type === "local") {
      if (window.GBPaletteEditor) window.GBPaletteEditor.run(r);
      return;
    }
    if (!r.command) return;
    if (window.GBPaletteNav && window.GBPaletteNav.run(r, tr)) return;
    if (window.GBPaletteChat) window.GBPaletteChat.send(r.command, tr);
  }

  function openPalette() {
    if (window.GBCommandPalette.overlay) return;
    state.opener = document.activeElement;
    var overlay = document.createElement("div");
    overlay.id = "gb-palette";
    overlay.className = "gb-palette";
    overlay.setAttribute("role", "dialog");
    overlay.setAttribute("aria-modal", "true");
    overlay.setAttribute("aria-label", tr("palette-title", "Command palette"));
    overlay.addEventListener("pointerdown", function (e) { if (e.target === overlay) closePalette(); });
    document.body.appendChild(overlay);
    window.GBCommandPalette.overlay = overlay;
    if (state.catalog.length) {
      renderPalette(overlay);
      return;
    }
    loadCatalog().then(function () {
      if (window.GBCommandPalette.overlay === overlay) renderPalette(overlay);
    });
  }

  function closePalette() {
    var overlay = window.GBCommandPalette && window.GBCommandPalette.overlay;
    if (overlay) overlay.remove();
    window.GBCommandPalette.overlay = null;
    var opener = state.opener;
    state.opener = null;
    if (opener && typeof opener.focus === "function" &&
        (typeof document.contains !== "function" || document.contains(opener))) opener.focus();
  }

  function toggle() {
    if (window.GBCommandPalette.overlay) closePalette();
    else openPalette();
  }

  function onKey(e, overlay) {
    // The palette input is an editable layer that deliberately owns its own
    // navigation keys: opt into both the dialog and the editor precedence
    // (#3610), otherwise GBKeyboard drops every key while the input has focus.
    if (window.GBKeyboard &&
        !window.GBKeyboard.commandAllowed(e, { dialog: true, editor: true })) return;
    if (!window.GBCommandPalette.overlay) return;
    if (e.key === "Escape") { e.preventDefault(); closePalette(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); move(1, overlay); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1, overlay); }
    else if (e.key === "Home") { e.preventDefault(); select(0, overlay); }
    else if (e.key === "End") { e.preventDefault(); select(state.results.length - 1, overlay); }
    else if (e.key === "Enter") {
      e.preventDefault();
      if (state.selected != null) runResult(state.selected);
    }
  }

  function select(idx, overlay) {
    if (!state.results.length) return;
    state.selected = Math.max(0, Math.min(idx, state.results.length - 1));
    overlay.querySelectorAll(".gb-palette-item").forEach(function (item) {
      var on = parseInt(item.getAttribute("data-index"), 10) === state.selected;
      item.classList.toggle("gb-palette-item-active", on);
      item.setAttribute("aria-selected", on ? "true" : "false");
    });
    var input = overlay.querySelector("#gb-palette-input");
    if (input) input.setAttribute("aria-activedescendant", "gb-palette-option-" + state.selected);
    var active = overlay.querySelector(".gb-palette-item-active");
    if (active && typeof active.scrollIntoView === "function") active.scrollIntoView({ block: "nearest" });
  }

  function move(dir, overlay) {
    if (!state.results.length) return;
    select((state.selected + dir + state.results.length) % state.results.length, overlay);
  }

  document.addEventListener("keydown", function (e) {
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
      var kb = window.GBKeyboard;
      var paletteOpen = !!(window.GBCommandPalette && window.GBCommandPalette.overlay);
      if (kb && !kb.commandAllowed(e, { dialog: paletteOpen })) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      toggle();
    }
  });

  function refreshOpenPalette() {
    if (window.GBCommandPalette.overlay) renderPalette(window.GBCommandPalette.overlay);
  }
  function refreshSessionCatalog() {
    var catalog = window.GBPaletteCatalog;
    if (catalog && catalog.invalidate) catalog.invalidate();
    state.catalog = [];
    refreshOpenPalette();
    if (window.GBCommandPalette.overlay) loadCatalog().then(refreshOpenPalette);
  }

  window.addEventListener("gb:session:ready", refreshSessionCatalog);
  window.addEventListener("gb:session:cleared", refreshSessionCatalog);
  window.addEventListener("localeChanged", refreshOpenPalette);
  window.addEventListener("gb-apps-catalog-loaded", refreshOpenPalette);

  window.GBCommandPalette.toggle = toggle;
  window.GBCommandPalette.open = openPalette;
  window.GBCommandPalette.close = closePalette;
})();
