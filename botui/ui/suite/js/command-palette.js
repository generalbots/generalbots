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
    return window.GBPaletteCatalog ? window.GBPaletteCatalog.tours(tr) : [];
  }

  function computeResults(query) {
    var api = rank();
    if (!api) return [];
    var rows = api.rank({
      query: query,
      apps: authorizedApps(),
      catalog: state.catalog,
      tours: tours(),
      focused: focusedAppId(),
      appFilter: state.appFilter,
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

  function renderPalette(root) {
    var results = computeResults(state.query);
    state.results = results;
    if (state.selected == null || state.selected >= results.length) {
      state.selected = results.length ? 0 : null;
    }

    var html = '<div class="gb-palette-head">';
    html += '<input id="gb-palette-input" type="text" role="combobox" aria-expanded="true" ' +
      'aria-controls="gb-palette-body" aria-autocomplete="list" ' +
      'aria-activedescendant="' + (state.selected == null ? "" : "gb-palette-option-" + state.selected) + '" ' +
      'aria-label="' + escapeHtml(tr("palette-aria-label", "Search apps, commands and tours")) + '" ' +
      'placeholder="' + escapeHtml(tr("palette-placeholder", "Search apps and commands. Or type @ <command> to send to the assistant...")) + '" autocomplete="off"/>';
    html += '<select id="gb-palette-app-filter" class="gb-palette-filter" aria-label="' +
      escapeHtml(tr("palette-filter-label", "Filter by app")) + '">' + appFilterOptions(results) + "</select>";
    html += "</div>";
    html += '<div class="gb-palette-body" id="gb-palette-body" role="listbox" aria-label="' +
      escapeHtml(tr("palette-results-label", "Results")) + '">';
    if (!results.length) {
      var emptyHint = state.query.trim() || state.appFilter
        ? tr("palette-empty", "No matching apps or commands")
        : tr("palette-empty-hint", "Start typing an app or command name. Nothing runs until you press Enter.");
      html += '<div class="gb-palette-empty" role="status" aria-live="polite">' + escapeHtml(emptyHint) + "</div>";
    } else {
      var group = "";
    var groupKeys = [];
    var describedLabels = [];
      results.forEach(function (r, i) {
        if (r.group !== group) {
          group = r.group;
          groupKeys.push(group);
          html += '<div class="gb-palette-group" role="presentation">' + escapeHtml(groupLabel(group)) + "</div>";
        }
        html += rowHtml(r, i);
        describedLabels.push(r.title + (r.needs && r.needs.length
          ? " — " + tr("palette-needs", "Needs: {fields}", { fields: r.needs.join(", ") }) : ""));
      });
    }
    html += "</div>";
    html += '<div class="gb-palette-footer">';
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
    html += '<span class="gb-palette-hint">' + tr("palette-hint", "↑↓ navigate · Enter run · Esc close · Ctrl+K toggle") + "</span>";
    html += "</div>";

    root.innerHTML = html;
    // Text and accessible labels are applied as real text nodes/attributes so
    // screen readers announce the group, the destination, the required
    // selection and the result count, not just the visible glyphs.
    root.querySelectorAll(".gb-palette-group").forEach(function (node, index) {
      node.textContent = groupLabel(groupKeys[index]);
    });
    root.querySelectorAll(".gb-palette-item").forEach(function (node, index) {
      var label = describedLabels[index];
      if (label) node.setAttribute("aria-label", label);
    });
    var countNode = root.querySelector(".gb-palette-count");
    if (countNode) {
      countNode.textContent = tr("palette-count", "{shown} of {total} results", {
        shown: results.length,
        total: state.total,
      });
    }
    var moreButton = root.querySelector("#gb-palette-more");
    if (moreButton) {
      moreButton.textContent = tr("palette-more", "Show {count} more ({shown} of {total})", {
        count: Math.min(PAGE, state.total - results.length),
        shown: results.length,
        total: state.total,
      });
    }
    var input = root.querySelector("#gb-palette-input");
    if (input) {
      if (typeof input.focus === "function") input.focus();
      input.value = state.query;
      var len = input.value.length;
      try { input.setSelectionRange(len, len); } catch (e) { /* input type differs */ }
      input.addEventListener("input", function (e) {
        state.query = e.target.value;
        state.selected = 0;
        state.limit = PAGE;
        renderPalette(root);
      });
      input.addEventListener("keydown", function (e) { onKey(e, root); });
    }
    var filter = root.querySelector("#gb-palette-app-filter");
    if (filter) {
      filter.addEventListener("change", function (e) {
        state.appFilter = (e && e.target ? e.target.value : filter.value) || "";
        state.selected = 0;
        state.limit = PAGE;
        renderPalette(root);
      });
    }
    var more = root.querySelector("#gb-palette-more");
    if (more) {
      more.addEventListener("click", function () {
        state.limit += PAGE;
        renderPalette(root);
      });
    }
    root.querySelectorAll(".gb-palette-item").forEach(function (item) {
      item.setAttribute("role", "option");
      item.addEventListener("click", function () {
        runResult(parseInt(item.getAttribute("data-index"), 10), root);
      });
    });
    var active = root.querySelector(".gb-palette-item-active");
    if (active && typeof active.scrollIntoView === "function") active.scrollIntoView({ block: "nearest" });
  }

  function runResult(idx) {
    var r = state.results[idx];
    if (!r) return;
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
    if (!r.command) return;
    if (r.deepLink) {
      var api = rank();
      var required = (api ? api.commandNeeds(r.command) : r.needs) || [];
      if (!required.length) {
        window.openDeepLink(r.appId, {});
        return;
      }
      // A command that needs a selection never runs from typing alone: the
      // value is asked for, and cancelling leaves everything untouched.
      var params = {};
      (function askNext(index) {
        if (index >= required.length) { window.openDeepLink(r.appId, params); return; }
        var key = required[index];
        var promptText = tr("palette-value-prompt", "{name}: {summary} — value for {key}:", {
          name: r.command.name || "",
          summary: r.summary || "",
          key: key,
        });
        GBModal.prompt(promptText, function (value) {
          if (value === null) return;
          if (value.trim() !== "") params[key] = value.trim();
          askNext(index + 1);
        });
      })(0);
      return;
    }
    sendToChat(r.command);
  }

  function sendToChat(cmd) {
    var input = document.getElementById("messageInput");
    if (!input) {
      if (window.GBEntityChat && typeof window.GBEntityChat.open === "function") {
        window.GBEntityChat.open({
          app: "palette",
          entity: { type: "command", id: cmd.name || "", label: cmd.label || cmd.name || "" },
          facts: [{ label: tr("palette-kind-action", "Action"), value: cmd.summary || "" }],
          question: tr("palette-use-command", "Use the {command} command to {summary}.", {
            command: cmd.name || "command",
            summary: cmd.summary || cmd.label || "",
          }),
        });
      }
      return;
    }
    var text;
    if (cmd.method && cmd.path) {
      text = tr("palette-execute", "Execute {method} {path} and summarize the result.", {
        method: cmd.method,
        path: cmd.path,
      });
    } else {
      text = tr("palette-use-command", "Use the {command} command to {summary}.", {
        command: cmd.name || "command",
        summary: cmd.summary || cmd.label || "",
      });
    }
    input.value = text;
    input.dispatchEvent(new Event("input"));
    if (typeof input.focus === "function") input.focus();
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
    if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(e, { dialog: true })) return;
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

  window.addEventListener("localeChanged", function () {
    if (window.GBCommandPalette.overlay) renderPalette(window.GBCommandPalette.overlay);
  });

  window.GBCommandPalette.toggle = toggle;
  window.GBCommandPalette.open = openPalette;
  window.GBCommandPalette.close = closePalette;
})();
