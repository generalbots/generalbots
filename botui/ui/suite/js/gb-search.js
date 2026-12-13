(function () {
  "use strict";
  if (window.GBUniversalSearch) return;
  var SEARCH_DEBOUNCE_MS = 300;
  var MIN_QUERY_LEN = 2;
  var panel = null, input = null, timer = null, previewEl = null, items = [];
  // #3602 — the view survives inspecting a record. Only explicit dismissal
  // (Escape, outside click, close()) or an identity change clears it.
  var state = {
    query: "", filters: {}, results: [], selected: -1,
    scrollTop: 0, inspecting: false, identity: "",
  };
  var APP_LABELS = { people: "People", xrm: "XRM", products: "Products", tickets: "Tickets", research: "Research", drive: "Drive", admin: "Admin", integrations: "Integrations" };
  var TYPE_LABELS = { person: "Person", contact: "Contact", product: "Product", ticket: "Ticket", document: "Document", file: "File", bot: "Bot", connector: "Connector" };
  var TYPE_ICONS = {
    person: "\u{1F464}", contact: "\u{1F4C7}", product: "\u{1F4E6}", ticket: "\u{1F4CB}",
    document: "\u{1F4C4}", file: "\u{1F4C1}", bot: "\u{1F916}", connector: "\u{1F50C}",
  };
  function tr(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name])).split("{$" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }
  function authToken() {
    return window.GBAuthGuard && window.GBAuthGuard.getToken
      ? window.GBAuthGuard.getToken()
      : (window.localStorage ? localStorage.getItem("gb-access-token") : null);
  }
  function identityKey() {
    var product = window.productConfig || {};
    return [authToken() || "", product.organization_id || product.org_id || "", window.__INITIAL_BOT_NAME__ || ""].join("|");
  }
  /** True when a different identity was detected and the view was cleared. */
  function syncIdentity() {
    var next = identityKey();
    if (state.identity === next) return false;
    var known = state.identity !== "";
    state.identity = next;
    if (known) dismiss();
    return known;
  }
  function appLabel(r) { return tr("search-app-" + r.app, APP_LABELS[r.app] || r.app || ""); }
  function typeLabel(r) { return tr("search-type-" + r.type, TYPE_LABELS[r.type] || r.type || ""); }
  function fullTitle(r) { return String(r.title || r.subtitle || typeLabel(r)).trim(); }
  /** Concise authorized distinction: app, record type and folder/status. */
  function distinction(r) {
    var meta = tr("search-result-meta", "{app} \u00b7 {type}", { app: appLabel(r), type: typeLabel(r) });
    var detail = String(r.subtitle || "").trim();
    return detail ? meta + " \u00b7 " + detail : meta;
  }
  function accessibleLabel(r) { return fullTitle(r) + " \u2014 " + distinction(r); }
  function line(text, css) {
    var el = document.createElement("div");
    el.textContent = text;
    if (css) el.style.cssText = css;
    return el;
  }
  function buildPanel() {
    if (panel) return panel;
    panel = document.createElement("div");
    panel.id = "gb-search-panel";
    panel.setAttribute("role", "listbox");
    panel.setAttribute("aria-label", tr("search-results-label", "Search results"));
    panel.style.cssText =
      "position:fixed;top:48px;left:50%;transform:translateX(-50%);width:520px;max-width:92vw;" +
      "max-height:60vh;overflow-y:auto;background:var(--id-surface-solid,#1b1b1f);" +
      "border:1px solid var(--id-line,#3a3a3f);border-radius:var(--id-radius-panel,10px);" +
      "box-shadow:var(--id-shadow-float,0 12px 40px rgba(0,0,0,.5));z-index:var(--z-top);" +
      "display:none;font-family:var(--id-font-mono,'Fira Code',monospace);font-size:13px;" +
      "color:var(--id-ink,#e8e8e8);";
    document.body.appendChild(panel);
    panel.addEventListener("pointerdown", function (e) { e.stopPropagation(); });
    panel.addEventListener("scroll", function () { state.scrollTop = panel.scrollTop || 0; });
    return panel;
  }
  function showPanel() {
    if (panel) panel.style.display = "block";
    if (input) input.setAttribute("aria-expanded", "true");
  }
  function hidePanel() {
    if (panel) panel.style.display = "none";
    if (input) input.setAttribute("aria-expanded", "false");
  }
  function clearState() {
    state.query = "";
    state.filters = {};
    state.results = [];
    state.selected = -1;
    state.scrollTop = 0;
    state.inspecting = false;
    items = [];
    previewEl = null;
    if (input) {
      input.value = "";
      input.setAttribute("aria-activedescendant", "");
      input.setAttribute("aria-expanded", "false");
    }
  }
  function dismiss() {
    clearTimeout(timer);
    timer = null;
    clearState();
    hidePanel();
  }
  function groupByApp(results) {
    var groups = {};
    results.forEach(function (r) {
      (groups[r.app] || (groups[r.app] = [])).push(r);
    });
    return groups;
  }
  function ensurePreview() {
    if (!panel) return null;
    if (previewEl && previewEl.parentNode === panel) return previewEl;
    previewEl = document.createElement("div");
    previewEl.id = "gb-search-preview";
    previewEl.setAttribute("role", "status");
    previewEl.setAttribute("aria-live", "polite");
    previewEl.setAttribute("aria-atomic", "true");
    previewEl.style.cssText =
      "padding:8px 14px;border-top:1px solid var(--id-line,#2a2a2e);font-size:11px;line-height:1.5;" +
      "color:var(--id-text,#a1a1a1);white-space:normal;overflow-wrap:anywhere;display:none;";
    panel.appendChild(previewEl);
    return previewEl;
  }
  function updatePreview(r) {
    var el = ensurePreview();
    if (!el) return;
    el.textContent = r ? accessibleLabel(r) : "";
    el.style.display = r ? "block" : "none";
  }
  function setExpanded(item, expanded) {
    item.setAttribute("data-expanded", expanded ? "true" : "false");
    var body = item.children && item.children[1];
    [body && body.children && body.children[0], body && body.children && body.children[2]].forEach(function (el) {
      if (!el) return;
      el.style.whiteSpace = expanded ? "normal" : "nowrap";
      el.style.overflow = expanded ? "visible" : "hidden";
      el.style.textOverflow = expanded ? "clip" : "ellipsis";
    });
  }
  function selectResult(index, options) {
    options = options || {};
    if (!state.results.length) return;
    index = Math.max(0, Math.min(index, state.results.length - 1));
    state.selected = index;
    items.forEach(function (item, i) {
      var on = i === index;
      item.setAttribute("aria-selected", on ? "true" : "false");
      item.tabIndex = on ? 0 : -1;
      item.style.background = on ? "var(--id-accent-soft,#26262b)" : "transparent";
    });
    var active = items[index];
    if (input && active && active.id) input.setAttribute("aria-activedescendant", active.id);
    updatePreview(state.results[index]);
    if (options.scroll && active && typeof active.scrollIntoView === "function") {
      active.scrollIntoView({ block: "nearest" });
    }
  }
  function moveSelection(delta) {
    if (!state.results.length) return;
    var next = state.selected < 0 ? (delta > 0 ? 0 : state.results.length - 1) : state.selected + delta;
    if (next < 0) next = state.results.length - 1;
    if (next >= state.results.length) next = 0;
    selectResult(next, { scroll: true });
  }
  function createResultItem(r, index) {
    var item = document.createElement("div");
    item.id = "gb-search-result-" + index;
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", "false");
    item.setAttribute("aria-label", accessibleLabel(r));
    item.setAttribute("aria-posinset", String(index + 1));
    item.setAttribute("aria-setsize", String(state.results.length));
    item.setAttribute("data-search-index", String(index));
    item.tabIndex = -1;
    item.style.cssText = "padding:8px 14px;display:flex;align-items:center;gap:10px;cursor:pointer;border-top:1px solid var(--id-line,#2a2a2e);";
    var icon = line(TYPE_ICONS[r.type] || "\u{1F50D}", "font-size:16px");
    var body = document.createElement("div");
    body.style.cssText = "flex:1;min-width:0";
    var title = line(fullTitle(r), "font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;");
    title.title = fullTitle(r);
    var meta = line(tr("search-result-meta", "{app} \u00b7 {type}", { app: appLabel(r), type: typeLabel(r) }),
      "font-size:11px;color:var(--id-accent-text,#22c55e);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;");
    var detail = line(String(r.subtitle || "").trim(),
      "font-size:11px;color:var(--id-muted,#888);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;");
    body.appendChild(title);
    body.appendChild(meta);
    if (detail.textContent) body.appendChild(detail);
    var previewBtn = document.createElement("button");
    previewBtn.type = "button";
    previewBtn.setAttribute("data-gb-preview", "1");
    previewBtn.setAttribute("aria-expanded", "false");
    previewBtn.setAttribute("aria-label", tr("search-preview-label", "Preview full title and details"));
    previewBtn.title = tr("search-preview", "Preview");
    previewBtn.textContent = "\u2922";
    previewBtn.style.cssText =
      "border:0;background:transparent;color:var(--id-muted,#888);cursor:pointer;" +
      "font-size:14px;line-height:1;padding:4px;border-radius:var(--id-radius-sm,4px);";
    previewBtn.addEventListener("click", function (e) {
      if (e && e.stopPropagation) e.stopPropagation();
      if (e && e.preventDefault) e.preventDefault();
      var expanded = item.getAttribute("data-expanded") === "true";
      setExpanded(item, !expanded);
      previewBtn.setAttribute("aria-expanded", expanded ? "false" : "true");
      selectResult(index, { scroll: false });
    });
    var arrow = line("\u2197", "color:var(--id-accent-text,#22c55e)");
    item.appendChild(icon);
    item.appendChild(body);
    item.appendChild(previewBtn);
    item.appendChild(arrow);
    item.onmouseover = function () {
      if (state.selected !== index) item.style.background = "var(--id-fill,#26262b)";
    };
    item.onmouseout = function () {
      if (state.selected !== index) item.style.background = "transparent";
    };
    item.addEventListener("focus", function () { selectResult(index, { scroll: false }); });
    item.onclick = function (e) {
      if (e && e.stopPropagation) e.stopPropagation();
      selectResult(index, { scroll: false });
      openResult(r);
    };
    return item;
  }
  function renderResults(results) {
    var p = buildPanel();
    state.results = results || [];
    if (state.selected >= state.results.length) state.selected = state.results.length - 1;
    p.innerHTML = "";
    previewEl = null;
    items = [];
    if (!state.results.length) {
      state.selected = -1;
      p.appendChild(line(tr("search-no-results", "No results for '{query}'", { query: state.query }),
        "padding:16px;text-align:center;color:var(--id-muted,#888)"));
      showPanel();
      return;
    }
    var flatIndex = 0;
    Object.keys(groupByApp(state.results)).forEach(function (app) {
      var header = line(tr("search-app-" + app, APP_LABELS[app] || app),
        "padding:8px 14px 4px;font-size:11px;text-transform:uppercase;letter-spacing:.08em;color:var(--id-accent-text,#22c55e);");
      header.setAttribute("role", "presentation");
      p.appendChild(header);
      groupByApp(state.results)[app].forEach(function (r) {
        var item = createResultItem(r, flatIndex);
        items.push(item);
        p.appendChild(item);
        flatIndex += 1;
      });
    });
    if (state.selected >= 0) selectResult(state.selected, { scroll: false });
    else updatePreview(null);
    p.scrollTop = state.scrollTop;
    showPanel();
  }
  function showPanelMessage(text, color) {
    var p = buildPanel();
    p.innerHTML = "";
    previewEl = null;
    items = [];
    state.results = [];
    state.selected = -1;
    p.appendChild(line(text, "padding:16px;text-align:center;color:" + color));
    showPanel();
  }
  function openResult(r) {
    if (!r) return;
    if (panel) state.scrollTop = panel.scrollTop || 0;
    state.inspecting = true;
    try {
      if ((r.type === "person" || r.type === "contact") && r.id &&
          window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
        window.WindowManager.openDeepLink(r.app, { person_id: r.id }, { ownerId: "search" });
        hidePanel();
        return;
      }
      if (window.GBUiOrchestrator && typeof window.GBUiOrchestrator.focusEntity === "function") {
        window.GBUiOrchestrator.focusEntity(r);
        hidePanel();
        return;
      }
      if (r.url) {
        var w = window.open(r.url, "_blank", "noopener,noreferrer");
        if (w) {
          try { w.opener = null; }
          catch (e) { window.gbLogError ? gbLogError(e, "onclick") : console.error("onclick", e); }
        }
        hidePanel();
        return;
      }
      state.inspecting = false;
      updatePreview({ title: tr("search-cannot-open", "This result cannot be opened"), subtitle: "" });
    } catch (e) {
      state.inspecting = false;
      showPanelMessage(tr("search-open-failed", "Could not open the selected result"), "var(--id-danger,#ef4444)");
      window.gbLogError ? gbLogError(e, "gb-search-open") : console.error("gb-search-open", e);
    }
  }
  /** Back from the opened record restores the exact search evidence. */
  function restore() {
    if (syncIdentity()) return;
    if (!state.results.length) return;
    if (input) input.value = state.query;
    showPanel();
    if (panel) panel.scrollTop = state.scrollTop;
    if (state.selected >= 0) selectResult(state.selected, { scroll: false });
  }
  function applyFilters(results) {
    var filters = state.filters || {};
    return results.filter(function (r) {
      if (filters.app && r.app !== filters.app) return false;
      if (filters.type && r.type !== filters.type) return false;
      return true;
    });
  }
  function doSearch(query) {
    if (syncIdentity()) return;
    if (state.query !== query) {
      state.selected = -1;
      state.scrollTop = 0;
    }
    state.query = query;
    state.inspecting = false;
    var headers = {};
    var token = authToken();
    if (token) headers["Authorization"] = "Bearer " + token;
    fetch("/api/ui/search?q=" + encodeURIComponent(query), { headers: headers, credentials: "same-origin" })
      .then(function (r) {
        if (r.status === 401) {
          showPanelMessage(tr("search-sign-in", "Sign in to search across apps"), "var(--id-warn,#f59e0b)");
          throw new Error("auth");
        }
        return r.ok ? r.json() : { results: [] };
      })
      .then(function (data) {
        if (state.query !== query) return;
        renderResults(applyFilters((data && data.results) || []));
      })
      .catch(function (e) {
        if (e && e.message === "auth") return;
        showPanelMessage(tr("search-unavailable", "Search service unavailable"), "var(--id-danger,#ef4444)");
      });
  }
  function onInput() {
    if (syncIdentity()) return;
    var q = (input.value || "").trim();
    clearTimeout(timer);
    timer = null;
    if (q.length < MIN_QUERY_LEN) {
      state.query = q;
      state.results = [];
      state.selected = -1;
      state.scrollTop = 0;
      state.inspecting = false;
      hidePanel();
      return;
    }
    timer = setTimeout(function () { doSearch(q); }, SEARCH_DEBOUNCE_MS);
  }
  function onKeyDown(e) {
    if (e.key === "Escape") { dismiss(); return; }
    if (!panel || panel.style.display !== "block") return;
    if (e.key === "ArrowDown" || e.key === "Down") {
      if (e.preventDefault) e.preventDefault();
      moveSelection(1);
    } else if (e.key === "ArrowUp" || e.key === "Up") {
      if (e.preventDefault) e.preventDefault();
      moveSelection(-1);
    } else if (e.key === "Home") {
      if (e.preventDefault) e.preventDefault();
      selectResult(0, { scroll: true });
    } else if (e.key === "End") {
      if (e.preventDefault) e.preventDefault();
      selectResult(state.results.length - 1, { scroll: true });
    } else if (e.key === "Enter" && state.selected >= 0) {
      if (e.preventDefault) e.preventDefault();
      openResult(state.results[state.selected]);
    }
  }
  function onFocus() {
    if (syncIdentity()) return;
    var q = (input.value || "").trim();
    if (!q) return;
    if (state.query === q && state.results.length) restore();
    else if (q.length >= MIN_QUERY_LEN) doSearch(q);
  }
  function onReturn() {
    if (syncIdentity()) return;
    if (state.inspecting) restore();
  }
  function mount(inputEl) {
    if (!inputEl) return;
    input = inputEl;
    state.identity = identityKey();
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-controls", "gb-search-panel");
    input.setAttribute("aria-expanded", "false");
    input.setAttribute("aria-haspopup", "listbox");
    input.addEventListener("input", onInput);
    input.addEventListener("keydown", onKeyDown);
    input.addEventListener("focus", onFocus);
    document.addEventListener("pointerdown", function (e) {
      if (panel && panel.style.display === "block" && !panel.contains(e.target) && e.target !== input) dismiss();
    });
    document.addEventListener("gb-window-close", onReturn);
    document.addEventListener("gb-identity-changed", onReturn);
    document.addEventListener("gb-org-changed", onReturn);
    window.addEventListener("storage", onReturn);
    window.addEventListener("focus", onReturn);
    document.addEventListener("visibilitychange", function () {
      if (document.visibilityState !== "hidden") onReturn();
    });
  }
  function setFilters(filters) {
    state.filters = filters && typeof filters === "object" ? filters : {};
    state.results = [];
    state.selected = -1;
    state.scrollTop = 0;
    var q = input ? (input.value || "").trim() : "";
    if (q.length >= MIN_QUERY_LEN) doSearch(q);
  }
  window.GBUniversalSearch = { mount: mount, close: dismiss, restore: restore, setFilters: setFilters };
})();
