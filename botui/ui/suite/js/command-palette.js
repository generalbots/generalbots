"use strict";

/*
 * Command palette (#3464 / #3599).
 *
 * Discovery surface over the authorized app catalog. The ranking contract:
 *   1. exact label / exact app title (or exact alias) wins over a prefix;
 *   2. a prefix wins over a word-start, a word-start over a substring, and a
 *      loose subsequence match loses to all of them;
 *   3. ties prefer an applicable action of the focused app, then the stable
 *      order action → application → help, then localized title order, then
 *      the command name/id so two identically titled rows never swap;
 * Any unavailable/internal entry is filtered out before scoring, so a
 * higher-ranked but forbidden row can never occupy a slot.
 *
 * Typing only narrows the list. Nothing runs until the user presses Enter or
 * clicks a row; a command that needs a value asks for it instead of guessing.
 */
(function () {
  if (window.GBCommandPalette) return;
  window.GBCommandPalette = {};

  var PAGE = 40;
  var GROUP_ORDER = { application: 0, action: 1, help: 2 };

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

  /** Lowercase + strip diacritics so "Configurações" matches "configuracoes". */
  function fold(s) {
    var text = String(s == null ? "" : s).toLowerCase();
    if (typeof text.normalize === "function") {
      text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    }
    return text.replace(/\s+/g, " ").trim();
  }

  function locale() {
    if (document.documentElement && document.documentElement.lang) return document.documentElement.lang;
    if (typeof navigator !== "undefined" && navigator.language) return navigator.language;
    return "en";
  }

  function compareText(a, b) {
    try {
      return String(a).localeCompare(String(b), locale(), { sensitivity: "base" });
    } catch (e) {
      return String(a).localeCompare(String(b));
    }
  }

  /** Score one candidate text against the needle. 0 means "no match". */
  function scoreText(text, needle) {
    if (!needle) return 1;
    var hay = fold(text);
    if (!hay) return 0;
    if (hay === needle) return 1000;
    if (hay.indexOf(needle + " ") === 0 || hay.indexOf(needle + ".") === 0) return 760;
    if (hay.indexOf(needle) === 0) return 700;
    var words = hay.split(/[\s._/()-]+/);
    for (var i = 0; i < words.length; i++) {
      if (words[i] === needle) return 640;
      if (words[i].indexOf(needle) === 0) return 560;
    }
    if (hay.indexOf(needle) !== -1) return 380;
    // Loose subsequence ("cpsl" → "Command palette"): always weakest.
    var at = 0;
    for (var c = 0; c < needle.length; c++) {
      at = hay.indexOf(needle.charAt(c), at);
      if (at === -1) return 0;
      at += 1;
    }
    return 120;
  }

  function bestScore(candidates, needle) {
    var best = 0;
    candidates.forEach(function (text) {
      var value = scoreText(text, needle);
      if (value > best) best = value;
    });
    return best;
  }

  function loadCatalog() {
    if (state.catalog.length) return Promise.resolve(state.catalog);
    return fetch("/api/apps/catalog", { credentials: "same-origin" })
      .then(function (r) { if (!r.ok) throw new Error("catalog"); return r.json(); })
      .then(function (data) {
        state.catalog = (data && Array.isArray(data.apps)) ? data.apps : [];
        return state.catalog;
      })
      .catch(function () { return state.catalog; });
  }

  /** Authorized apps only: internal, admin-gated, disabled and compiled-out rows stay out. */
  function authorizedApps() {
    var WM = window.__GBWindowManager || {};
    var apps = (window.APPS_REGISTRY || []).filter(function (a) {
      if (a.internal === true || a.launcher_visibility === "internal") return false;
      if (a.admin === true || a.launcher_visibility === "admin") {
        return !!(WM.canSeeAdminApps && WM.canSeeAdminApps());
      }
      return a.enabled !== false && a.compiled !== false && !a.toolwindow && String(a.id).indexOf("vibe-") !== 0;
    });
    if (!apps.length) {
      apps = state.catalog.filter(function (a) {
        if (a.internal === true) return false;
        return a.enabled !== false && a.compiled !== false && a.hidden !== true;
      });
    }
    return apps;
  }

  function focusedAppId() {
    var WM = window.WindowManager || {};
    return String(WM.activeWindowId || window.__GBActiveAppId || "");
  }

  function commandAliases(command) {
    var names = [];
    if (command.name) {
      names.push(String(command.name).split(".").pop());
    }
    if (Array.isArray(command.aliases)) command.aliases.forEach(function (a) { names.push(a); });
    if (typeof command.alias === "string") names.push(command.alias);
    return names;
  }

  function commandNeeds(command) {
    var link = command.deep_link;
    if (!link) return [];
    return (link.match(/\{([^}]+)\}/g) || [])
      .map(function (p) { return p.slice(1, -1).trim(); })
      .filter(function (p) { return p.charAt(p.length - 1) !== "?"; });
  }

  function collect(query) {
    var needle = fold(query);
    var focused = focusedAppId();
    var apps = authorizedApps();
    var cmdByApp = {};
    (state.catalog || []).forEach(function (a) { cmdByApp[a.id] = a.commands || []; });

    var rows = [];
    apps.forEach(function (app) {
      if (state.appFilter && app.id !== state.appFilter) return;
      var title = app.title || app.id;
      var appScore = bestScore([title, app.id].concat(app.aliases || []), needle);
      var appBroad = bestScore([app.keywords || "", app.description || ""], needle);
      // A description/keyword hit ranks below a title hit of the same class.
      var score = Math.max(appScore, appBroad > 0 ? appBroad - 100 : 0);
      if (!needle) score = 1;
      if (score <= 0) return;
      rows.push({
        type: "app",
        group: "application",
        appId: app.id,
        title: title,
        appTitle: title,
        score: score,
        exact: appScore === 1000,
        focused: app.id === focused,
        order: String(app.title || app.id) + "\u0000" + app.id,
        destination: tr("palette-open-app", "Open {app}", { app: title }),
        needs: [],
        app: app,
      });

      (cmdByApp[app.id] || []).forEach(function (command) {
        var label = command.label || command.name || "";
        var labelScore = bestScore([label], needle);
        var aliasScore = bestScore(commandAliases(command), needle);
        var summaryScore = Math.min(bestScore([command.summary || ""], needle), 300);
        var score2 = Math.max(labelScore, aliasScore, summaryScore ? summaryScore - 100 : 0);
        if (!needle) score2 = 1;
        if (score2 <= 0) return;
        var help = command.category === "help" || command.kind === "help";
        rows.push({
          type: "command",
          group: help ? "help" : "action",
          appId: app.id,
          appTitle: title,
          command: command,
          title: label,
          summary: command.summary,
          score: score2,
          exact: labelScore === 1000 || aliasScore === 1000,
          focused: app.id === focused,
          order: label + "\u0000" + String(command.name || ""),
          destination: title + (command.name ? " · " + command.name : ""),
          needs: commandNeeds(command),
          deepLink: command.deep_link || null,
        });
      });
    });

    var tourIds = (window.GBTour && typeof window.GBTour.definitionIds === "function")
      ? window.GBTour.definitionIds()
      : [];
    tourIds.forEach(function (id) {
      if (state.appFilter && id !== state.appFilter) return;
      var app = (window.APPS_REGISTRY || []).filter(function (a) { return a.id === id; })[0] || { id: id, title: id };
      var title = tr("palette-show-tour", "Show tour: {app}", { app: app.title || id });
      var score = bestScore([title, id, app.title || ""], needle);
      if (!needle) score = 1;
      if (score <= 0) return;
      rows.push({
        type: "tour",
        group: "help",
        appId: id,
        appTitle: app.title || id,
        title: title,
        summary: tr("palette-show-tour-hint", "Replay the guided tour"),
        score: score,
        exact: false,
        focused: id === focused,
        order: title + "\u0000" + id,
        destination: app.title || id,
        needs: [],
      });
    });

    rows.sort(function (a, b) {
      if (b.score !== a.score) return b.score - a.score;
      if (a.exact !== b.exact) return a.exact ? -1 : 1;
      if (a.focused !== b.focused) return a.focused ? -1 : 1;
      var group = GROUP_ORDER[a.group] - GROUP_ORDER[b.group];
      if (group !== 0) return group;
      var byTitle = compareText(a.title, b.title);
      if (byTitle !== 0) return byTitle;
      return a.order < b.order ? -1 : (a.order > b.order ? 1 : 0);
    });
    return rows;
  }

  function computeResults(query) {
    var rows = collect(query);
    state.total = rows.length;
    return rows.slice(0, state.limit);
  }

  function groupLabel(group) {
    if (group === "application") return tr("palette-group-apps", "Applications");
    if (group === "help") return tr("palette-group-help", "Help");
    return tr("palette-group-actions", "Actions");
  }

  function appFilterOptions() {
    var apps = authorizedApps().slice().sort(function (a, b) {
      return compareText(a.title || a.id, b.title || b.id);
    });
    var html = '<option value="">' + escapeHtml(tr("palette-filter-all-apps", "All apps")) + "</option>";
    apps.forEach(function (app) {
      var selected = state.appFilter === app.id ? " selected" : "";
      html += '<option value="' + escapeHtml(app.id) + '"' + selected + ">" +
        escapeHtml(app.title || app.id) + "</option>";
    });
    return html;
  }

  function rowHtml(r, index) {
    var active = index === state.selected ? " gb-palette-item-active" : "";
    var label = r.title + (r.destination && r.type !== "app" ? " — " + r.destination : "");
    var html = '<div class="gb-palette-item' + active + '" role="option" id="gb-palette-option-' + index +
      '" data-index="' + index + '" aria-selected="' + (index === state.selected ? "true" : "false") +
      '" aria-label="' + escapeHtml(label) + '" title="' + escapeHtml(label) + '">';
    if (r.type === "app") {
      html += '<span class="gb-palette-icon" style="color:' + escapeHtml(r.app.color) + '">' +
        (r.app.icon ? '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">' + r.app.icon + "</svg>" : "") + "</span>";
      html += '<span class="gb-palette-label">' + escapeHtml(r.title) + "</span>";
      html += '<span class="gb-palette-kind">' + tr("palette-kind-app", "App") + "</span>";
    } else if (r.type === "tour") {
      html += '<span class="gb-palette-label"><b>' + escapeHtml(r.title) + "</b>" +
        '<span class="gb-palette-app">' + escapeHtml(r.destination) + "</span></span>";
      html += '<span class="gb-palette-kind">' + tr("palette-kind-tour", "Tour") + "</span>";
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
    if (state.selected == null || state.selected >= results.length) state.selected = results.length ? 0 : null;

    var html = '<div class="gb-palette-head">';
    html += '<input id="gb-palette-input" type="text" role="combobox" aria-expanded="true" ' +
      'aria-controls="gb-palette-body" aria-autocomplete="list" ' +
      'aria-activedescendant="' + (state.selected == null ? "" : "gb-palette-option-" + state.selected) + '" ' +
      'aria-label="' + escapeHtml(tr("palette-aria-label", "Search apps, commands and tours")) + '" ' +
      'placeholder="' + escapeHtml(tr("palette-placeholder", "Search apps and commands. Or type @ <command> to send to the assistant...")) + '" autocomplete="off"/>';
    html += '<select id="gb-palette-app-filter" class="gb-palette-filter" aria-label="' +
      escapeHtml(tr("palette-filter-label", "Filter by app")) + '">' + appFilterOptions() + "</select>";
    html += "</div>";
    html += '<div class="gb-palette-body" id="gb-palette-body" role="listbox" aria-label="' +
      escapeHtml(tr("palette-results-label", "Results")) + '">';
    if (!results.length) {
      html += '<div class="gb-palette-empty" role="status" aria-live="polite">' +
        truncateHint() + "</div>";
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
    var input = root.querySelector("#gb-palette-input");
    if (input) {
      input.focus();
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

  function truncateHint() {
    if (state.query.trim() || state.appFilter) {
      return tr("palette-empty", "No matching apps or commands");
    }
    return tr("palette-empty-hint", "Start typing an app or command name. Nothing runs until you press Enter.");
  }

  function runResult(idx, overlay) {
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
      if (window.GBTour && typeof window.GBTour.start === "function") {
        window.GBTour.start(r.appId, { force: true });
      }
      return;
    }
    if (r.type === "command" && r.deepLink) {
      var required = r.needs || [];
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
          name: (r.command && r.command.name) || "",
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
    execCommand(r);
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
    loadCatalog().then(function () { renderPalette(overlay); });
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
    if (e.key === "Escape") { e.preventDefault(); closePalette(); }
    else if (e.key === "ArrowDown") { e.preventDefault(); move(1, overlay); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1, overlay); }
    else if (e.key === "Home") { e.preventDefault(); select(0, overlay); }
    else if (e.key === "End") { e.preventDefault(); select(state.results.length - 1, overlay); }
    else if (e.key === "Enter") {
      e.preventDefault();
      if (state.selected != null) runResult(state.selected, overlay);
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
    var next = (state.selected + dir + state.results.length) % state.results.length;
    select(next, overlay);
  }

  document.addEventListener("keydown", function (e) {
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "k") {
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
