"use strict";

/*
 * Universal search overlay (#2505 / #3602).
 *
 * One query spans every authorized app. Each row carries a distinction line
 * (app · record type · folder or status) so two identically titled records can
 * be told apart without hovering, and a keyboard/touch preview reveals the full
 * title before anything is opened.
 *
 * Searching keeps its state: opening a result hides the panel but never clears
 * the query, the app filter, the selected row or the scroll position, so coming
 * back (Alt-Tab, Back, or clicking the search field again) restores the same
 * evidence and revalidates it. Only an explicit dismissal or an identity change
 * clears the search. Query text never reaches the URL, localStorage or
 * telemetry.
 */
(function () {
  if (window.GBUniversalSearch) return;

  var SEARCH_DEBOUNCE_MS = 300;
  var MIN_QUERY_LEN = 2;
  var panel = null;
  var input = null;
  var timer = null;
  var requestId = 0;

  var APP_LABELS = {
    people: "People",
    xrm: "XRM",
    products: "Products",
    tickets: "Tickets",
    research: "Research",
    drive: "Drive",
    admin: "Admin",
    integrations: "Integrations",
  };

  var TYPE_LABELS = {
    person: "Person",
    contact: "Contact",
    product: "Product",
    ticket: "Ticket",
    document: "Document",
    file: "File",
    bot: "Bot",
    connector: "Connector",
  };

  var TYPE_ICONS = {
    person: "\u{1F464}",
    contact: "\u{1F4C7}",
    product: "\u{1F4E6}",
    ticket: "\u{1F4CB}",
    document: "\u{1F4C4}",
    file: "\u{1F4C1}",
    bot: "\u{1F916}",
    connector: "\u{1F50C}",
  };

  var state = {
    query: "",
    results: [],
    appFilter: "",
    selected: -1,
    scrollTop: 0,
    open: false,
    hiddenByOpen: false,
    identity: null,
    previewId: null,
    status: "",
  };

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
      return out.split("{" + name + "}").join(String(params[name]));
    }, text);
  }

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function identityKey() {
    var session = window.GBSession || {};
    var user = session.user || {};
    var auth = session.auth || {};
    var active = window.__GB_SESSION__ || {};
    return JSON.stringify([
      active.user_id || auth.user_id || user.user_id || user.id || "",
      auth.organization_id || user.organizationId || user.org_id || window.__GB_ORGANIZATION_ID__ || "",
      auth.workspace_id || active.workspace_id || "",
      auth.branch_id || active.branch_id || "",
      active.bot_id || auth.bot_id || active.bot_name || ""
    ]);
  }

  function appLabel(app) {
    return t("search-app-" + app, APP_LABELS[app] || app);
  }

  function typeLabel(type) {
    return t("search-type-" + type, TYPE_LABELS[type] || type || t("search-type-record", "Record"));
  }

  function distinction(result) {
    var parts = [appLabel(result.app), typeLabel(result.type)];
    if (result.subtitle) parts.push(String(result.subtitle));
    return parts.join(" \u00B7 ");
  }

  function buildPanel() {
    if (panel) return panel;
    panel = document.createElement("div");
    panel.id = "gb-search-panel";
    panel.className = "gb-search-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", t("search-results", "Search results"));
    panel.style.display = "none";
    panel.addEventListener("pointerdown", function (e) { e.stopPropagation(); });
    document.body.appendChild(panel);
    return panel;
  }

  function hidePanel() {
    state.open = false;
    if (panel) panel.style.display = "none";
  }

  function closePanel() {
    hidePanel();
    state.previewId = null;
  }

  /** Explicit dismissal: clears the query, the filter and the result set. */
  function dismiss() {
    requestId++;
    state.status = "";
    state.openedId = null;
    clearTimeout(timer);
    timer = null;
    state.query = "";
    state.results = [];
    state.appFilter = "";
    state.selected = -1;
    state.previewId = null;
    state.scrollTop = 0;
    state.hiddenByOpen = false;
    closePanel();
    if (panel) panel.innerHTML = "";
    if (input) input.value = "";
  }

  function filtered() {
    if (!state.appFilter) return state.results;
    return state.results.filter(function (r) { return r.app === state.appFilter; });
  }

  function filtersHtml() {
    var apps = [];
    state.results.forEach(function (r) {
      if (apps.indexOf(r.app) < 0) apps.push(r.app);
    });
    if (apps.length < 2) return "";
    apps.sort();
    var html = '<div class="gb-search-filters" role="group" aria-label="' +
      escapeHtml(t("search-filter-label", "Filter by app")) + '">';
    var all = !state.appFilter;
    html += '<button type="button" class="gb-search-filter" data-app="" aria-pressed="' + all + '">' +
      escapeHtml(t("search-filter-all", "All")) + "</button>";
    apps.forEach(function (app) {
      var on = state.appFilter === app;
      html += '<button type="button" class="gb-search-filter" data-app="' + escapeHtml(app) +
        '" aria-pressed="' + on + '">' + escapeHtml(appLabel(app)) + "</button>";
    });
    return html + "</div>";
  }

  function rowHtml(result, index) {
    var active = index === state.selected ? " is-active" : "";
    var full = escapeHtml(result.title);
    var html = '<div class="gb-search-result' + active + '" role="option" data-index="' + index +
      '" data-id="' + escapeHtml(result.id || "") + '" aria-selected="' + (index === state.selected) +
      '" aria-label="' + full + " — " + escapeHtml(distinction(result)) + '">';
    html += '<span class="gb-search-icon" aria-hidden="true">' + (TYPE_ICONS[result.type] || "\u{1F50D}") + "</span>";
    html += '<span class="gb-search-body">';
    html += '<span class="gb-search-title">' + full + "</span>";
    html += '<span class="gb-search-distinction">' + escapeHtml(distinction(result)) + "</span>";
    html += "</span>";
    html += '<span class="gb-search-type">' + escapeHtml(typeLabel(result.type)) + "</span>";
    html += '<button type="button" class="gb-search-preview-btn" data-preview="' + index + '" aria-label="' +
      escapeHtml(t("search-preview", "Preview {title}", { title: result.title })) + '" title="' +
      escapeHtml(t("search-preview", "Preview {title}", { title: result.title })) + '">i</button>';
    html += "</div>";
    return html;
  }

  function previewHtml() {
    var result = null;
    state.results.forEach(function (r) { if (String(r.id) === String(state.previewId)) result = r; });
    if (!result) return "";
    var html = '<div class="gb-search-preview" role="group" aria-label="' +
      escapeHtml(t("search-preview-title", "Preview")) + '">';
    html += "<p class=\"gb-search-preview-title\">" + escapeHtml(result.title) + "</p>";
    html += '<p class="gb-search-preview-meta">' + escapeHtml(distinction(result)) + "</p>";
    html += '<div class="gb-search-preview-actions">';
    html += '<button type="button" class="btn-secondary" data-preview-open="1">' +
      escapeHtml(t("search-open", "Open")) + "</button>";
    html += '<button type="button" class="btn-secondary" data-preview-close="1">' +
      escapeHtml(t("search-back", "Back to results")) + "</button>";
    html += "</div></div>";
    return html;
  }

  function messageHtml() {
    if (!state.status) return "";
    return '<p class="gb-search-status" role="status" aria-live="polite">' + escapeHtml(state.status) + "</p>";
  }

  function renderResults() {
    var p = buildPanel();
    var rows = filtered();
    var html = messageHtml() + filtersHtml();
    if (!rows.length) {
      html += '<p class="gb-search-empty" role="status" aria-live="polite">' +
        escapeHtml(t("search-no-results", "No results found")) + " '" + escapeHtml(state.query) + "'</p>";
    } else {
      var group = "";
      rows.forEach(function (result, index) {
        if (result.app !== group) {
          group = result.app;
          html += '<div class="gb-search-group" role="presentation">' + escapeHtml(appLabel(group)) + "</div>";
        }
        html += rowHtml(result, index);
      });
    }
    html += previewHtml();
    html += '<p class="gb-search-hint">' +
      escapeHtml(t("search-hint", "↑↓ move · Enter open · Space preview · Esc close")) + "</p>";
    p.innerHTML = html;

    p.querySelectorAll(".gb-search-group").forEach(function (node) {
      node.textContent = node.getAttribute("data-app") || node.textContent;
    });
    p.querySelectorAll(".gb-search-result").forEach(function (node) {
      node.onclick = function () {
        var index = parseInt(node.getAttribute("data-index"), 10);
        openResult(rows[index]);
      };
    });
    p.querySelectorAll("[data-preview]").forEach(function (node) {
      node.addEventListener("click", function (event) {
        event.stopPropagation();
        togglePreview(rows[parseInt(node.getAttribute("data-preview"), 10)]);
      });
    });
    p.querySelectorAll(".gb-search-filter").forEach(function (node) {
      node.addEventListener("click", function (event) {
        event.stopPropagation();
        state.appFilter = node.getAttribute("data-app") || "";
        state.selected = -1;
        renderResults();
      });
    });
    p.querySelectorAll("[data-preview-open]").forEach(function (node) {
      node.addEventListener("click", function () {
        var result = null;
        state.results.forEach(function (r) { if (String(r.id) === String(state.previewId)) result = r; });
        if (result) openResult(result);
      });
    });
    p.querySelectorAll("[data-preview-close]").forEach(function (node) {
      node.addEventListener("click", function () {
        state.previewId = null;
        renderResults();
      });
    });
    p.style.display = "block";
    state.open = true;
    p.scrollTop = state.scrollTop || 0;
  }

  function togglePreview(result) {
    if (!result) return;
    state.previewId = String(state.previewId) === String(result.id) ? null : result.id;
    renderResults();
    var node = panel && panel.querySelector(".gb-search-preview");
    if (node && typeof node.scrollIntoView === "function") node.scrollIntoView({ block: "nearest" });
  }

  function openResult(r) {
    if (!r) return;
    state.openedId = r.id;
    state.scrollTop = panel ? panel.scrollTop : 0;
    hidePanel();
    state.hiddenByOpen = true;
    if (
      (r.type === "person" || r.type === "contact") &&
      r.id &&
      window.WindowManager &&
      typeof window.WindowManager.openDeepLink === "function"
    ) {
      window.WindowManager.openDeepLink(r.app, { person_id: r.id }, { ownerId: "search" });
      return;
    }
    if (window.GBUiOrchestrator) {
      window.GBUiOrchestrator.focusEntity(r);
      return;
    }
    var w = window.GBOpen.external(r.url);
    if (w) {
      try { w.opener = null; } catch (e) {
        if (window.gbLogError) window.gbLogError(e, "search"); else console.error("search open", e);
      }
    }
  }

  function setStatus(text) {
    state.status = text || "";
    if (panel && panel.style.display === "block") {
      state.scrollTop = panel.scrollTop;
      renderResults();
    }
  }

  function doSearch(query) {
    state.query = query;
    var scope = identityKey();
    var id = ++requestId;
    state.identity = scope;
    function isCurrent() {
      return id === requestId && state.query === query && scope === identityKey();
    }
    var options = { credentials: "same-origin", mode: "same-origin", cache: "no-store" };
    var fetch = window.GBSession && typeof window.GBSession.fetch === "function"
      ? window.GBSession.fetch.bind(window.GBSession) : window.fetch.bind(window);
    fetch("/api/ui/search?q=" + encodeURIComponent(query), options)
      .then(function (r) {
        if (!isCurrent()) return null;
        if (r.status === 401) {
          state.results = [];
          state.status = t("search-sign-in", "Sign in to search across apps");
          renderResults();
          return null;
        }
        if (r.status === 403) {
          state.results = [];
          state.status = t("search-denied", "You do not have access to these results.");
          renderResults();
          return null;
        }
        return r.ok ? r.json() : { results: [] };
      })
      .then(function (data) {
        if (!data) return;
        if (!isCurrent()) return;
        var rows = (data && Array.isArray(data.results)) ? data.results : [];
        state.results = rows.filter(function (row) { return row && row.app && row.title; });
        state.status = "";
        var previous = state.selected;
        state.selected = state.results.length ? Math.max(0, Math.min(previous, state.results.length - 1)) : -1;
        renderResults();
        if (state.openedId && !state.results.some(function (row) { return String(row.id) === String(state.openedId); })) {
          state.status = t("search-gone", "That result is no longer available.");
          state.openedId = null;
          renderResults();
        }
      })
      .catch(function () {
        if (!isCurrent()) return;
        state.status = t("search-unavailable", "Search service unavailable");
        renderResults();
      });
  }

  function ensureIdentity() {
    var current = identityKey();
    if (state.identity != null && current !== state.identity) dismiss();
    state.identity = current;
    return current;
  }

  function onInput() {
    requestId++;
    var q = (input.value || "").trim();
    clearTimeout(timer);
    if (q.length < MIN_QUERY_LEN) {
      closePanel();
      return;
    }
    timer = setTimeout(function () { doSearch(q); }, SEARCH_DEBOUNCE_MS);
  }

  function moveSelection(dir) {
    var rows = filtered();
    if (!rows.length) return;
    state.selected = (state.selected + dir + rows.length) % rows.length;
    var nodes = panel.querySelectorAll(".gb-search-result");
    nodes.forEach(function (node) {
      var on = parseInt(node.getAttribute("data-index"), 10) === state.selected;
      node.classList.toggle("is-active", on);
      node.setAttribute("aria-selected", on ? "true" : "false");
      if (on && typeof node.scrollIntoView === "function") node.scrollIntoView({ block: "nearest" });
    });
  }

  function onKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      if (state.previewId) { state.previewId = null; renderResults(); return; }
      dismiss();
      return;
    }
    if (!state.open) return;
    if (e.key === "ArrowDown") { e.preventDefault(); moveSelection(1); return; }
    if (e.key === "ArrowUp") { e.preventDefault(); moveSelection(-1); return; }
    if (e.key === " ") {
      e.preventDefault();
      var rows = filtered();
      togglePreview(rows[state.selected] || rows[0]);
      return;
    }
    if (e.key === "Enter") {
      e.preventDefault();
      var list = filtered();
      openResult(state.previewId
        ? state.results.filter(function (r) { return String(r.id) === String(state.previewId); })[0]
        : (list[state.selected] || list[0]));
    }
  }

  function mount(inputEl) {
    input = inputEl;
    state.identity = identityKey();
    input.addEventListener("input", onInput);
    input.addEventListener("keydown", onKeyDown);
    input.addEventListener("focus", function () {
      ensureIdentity();
      if ((input.value || "").trim().length >= MIN_QUERY_LEN && !state.open) {
        doSearch(input.value.trim());
      }
    });
    document.addEventListener("pointerdown", function (e) {
      if (panel && panel.style.display === "block") {
        if (!panel.contains(e.target) && e.target !== input) {
          state.scrollTop = panel.scrollTop;
          hidePanel();
        }
      }
    });
    window.addEventListener("focus", function () {
      if (!state.hiddenByOpen) return;
      state.hiddenByOpen = false;
      ensureIdentity();
      if (state.query) doSearch(state.query);
    });
  }

  window.addEventListener("gb:session:cleared", dismiss);
  window.addEventListener("gb:session:ready", ensureIdentity);
  window.GBUniversalSearch = {
    mount: mount,
    close: dismiss,
    hide: closePanel,
  };
})();
