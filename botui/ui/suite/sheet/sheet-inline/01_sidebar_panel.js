"use strict";

/*
 * #3803 — the sidebar panel loader used to write the fragment into
 * #sheet-content. The grid was unmounted, and a slower earlier response could
 * overwrite the panel chosen last.
 *
 * The inspector below is its own container beside the grid on wide windows and
 * a bottom sheet on phones. The grid is never touched. Every open gets a
 * per-window version and workbook token; close, file switch and a newer pick
 * all invalidate the older response before it can mount.
 */
(function () {
  var PANEL_LABELS = {
    "named-ranges": ["sheet-named-ranges", "Named Ranges"],
    "charts": ["sheet-charts", "Charts"],
    "validations": ["sheet-validations", "Validations"],
    "conditional-formats": ["sheet-conditional-format", "Conditional Formatting"],
    "external-links": ["sheet-external-links", "External Links"],
    "protection": ["sheet-protection", "Protection"],
    "array-formulas": ["sheet-array-formulas", "Array Formulas"],
    "advanced-ranges": ["sheet-advanced-ranges", "Advanced Actions"]
  };

  function text(key, fallback) {
    if (typeof window._t === "function") {
      var translated = window._t(key, fallback);
      if (translated && translated !== key) return translated;
    }
    if (window.SheetI18n && typeof window.SheetI18n.t === "function") {
      var sheetText = window.SheetI18n.t(key, fallback);
      if (sheetText && sheetText !== key) return sheetText;
    }
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function panelCtx(arg) {
    if (typeof window._sheetCtx === "function") return window._sheetCtx(arg);
    var node = arg;
    if (node && node.target) node = node.target;
    var body = node && node.closest ? node.closest('[id^="window-body-"]') : null;
    if (!body && arg && arg.body) body = arg.body;
    if (!body) body = document.querySelector('[id^="window-body-"]') || document.body;
    return { body: body, inst: null };
  }

  function stateFor(body) {
    if (!body) return null;
    if (!body.__gbSheetPanelState) {
      body.__gbSheetPanelState = {
        version: 0,
        controller: null,
        panel: "",
        book: "",
        closed: true,
        trigger: null
      };
    }
    return body.__gbSheetPanelState;
  }

  function rootFor(ctx) {
    var body = ctx && ctx.body;
    var root = body && body.querySelector ? body.querySelector("#sheet-panel-drawer") : null;
    return root || document.getElementById("sheet-panel-drawer");
  }

  function part(root, selector) {
    return root && root.querySelector ? root.querySelector(selector) : null;
  }

  function bookFor(ctx) {
    var inst = ctx && ctx.inst;
    var id = inst
      ? ((inst.loadedSheet && inst.loadedSheet.id) || inst.sheetId || "")
      : ((window.__LOADED_SHEET && window.__LOADED_SHEET.id) || window.__SHEET_INITIAL_ID || "");
    return String(id || "current");
  }

  function loadedSheet(ctx) {
    return (ctx && ctx.inst && ctx.inst.loadedSheet) || window.__LOADED_SHEET || null;
  }

  function setOpen(root, open) {
    if (!root) return;
    if (open) {
      root.removeAttribute("hidden");
      root.setAttribute("aria-hidden", "false");
    } else {
      root.setAttribute("hidden", "hidden");
      root.setAttribute("aria-hidden", "true");
    }
    if (window.SheetCore && typeof window.SheetCore.refreshWidths === "function") {
      window.SheetCore.refreshWidths();
    }
  }

  function setTitle(root, panel) {
    var title = part(root, "#sheet-panel-drawer-title");
    if (!title) return;
    var labels = PANEL_LABELS[panel];
    title.textContent = labels ? text(labels[0], labels[1]) : String(panel || "");
  }

  function bodyOf(root) {
    return part(root, "#sheet-panel-drawer-body");
  }

  function clearBusy(body) {
    if (body) body.removeAttribute("aria-busy");
  }

  function focusFirst(root) {
    var body = bodyOf(root);
    var first = body && body.querySelector ? body.querySelector("input, select, textarea, button") : null;
    if (first && typeof first.focus === "function") first.focus();
  }

  function stateHtml(kind, message, panel, canRetry) {
    var closeLabel = text("sheet-panel-back", "Back to sheet");
    var html = '<div class="sheet-inspector-state" role="' +
      (kind === "error" || kind === "empty" ? "alert" : "status") +
      '" aria-live="polite">';
    html += '<p class="sheet-inspector-message">' + escapeHtml(message) + "</p>";
    html += '<div class="sheet-inspector-actions">';
    if (canRetry) {
      html += '<button type="button" class="sheet-inspector-retry" data-sheet-panel-retry="' +
        escapeHtml(panel) + '">' + escapeHtml(text("action-retry", "Retry")) + "</button>";
    }
    html += '<button type="button" class="sheet-inspector-back" data-sheet-panel-close="1">' +
      escapeHtml(closeLabel) + "</button>";
    html += "</div></div>";
    return html;
  }

  // #3803 — the drawer is not #sheet-content, so it never went through
  // SheetAdvancedPanel.mount. Fragments are mounted through that helper when it
  // is loaded: it installs the one delegated card dispatcher on the drawer body
  // and releases it again whenever the body is replaced or closed.
  function advancedPanel() {
    var panel = window.SheetAdvancedPanel;
    return panel && typeof panel.mount === "function" ? panel : null;
  }

  function mountFragment(body, html) {
    var panel = advancedPanel();
    if (panel) {
      panel.mount(body, html);
      return true;
    }
    body.innerHTML = html;
    return false;
  }

  function releaseFragment(body) {
    var panel = advancedPanel();
    if (panel && typeof panel.release === "function") panel.release(body);
  }

  function renderState(root, html, busy) {
    var body = bodyOf(root);
    if (!body) return;
    releaseFragment(body);
    body.innerHTML = html;
    if (busy) body.setAttribute("aria-busy", "true");
    else clearBusy(body);
  }

  function isCurrent(ctx, root, state, version, book) {
    if (!state || state.version !== version || state.closed) return false;
    if (rootFor(ctx) !== root) return false;
    if (root && root.isConnected === false) return false;
    return state.book === book;
  }

  function abort(state) {
    if (!state || !state.controller) return;
    try {
      if (typeof state.controller.abort === "function") state.controller.abort();
    } catch (_) {
      if (window.gbLogError) window.gbLogError(_, "sheet panel abort");
    }
    state.controller = null;
  }

  function restoreFocus(state) {
    var trigger = state && state.trigger;
    if (trigger && trigger.focus && trigger.isConnected !== false) trigger.focus();
  }

  function closeFor(arg, restore) {
    var ctx = panelCtx(arg);
    var root = rootFor(ctx);
    var state = stateFor(ctx && ctx.body);
    if (!state) return;
    state.version += 1;
    abort(state);
    state.closed = true;
    state.panel = "";
    state.book = "";
    setOpen(root, false);
    setTitle(root, "");
    renderState(root, "", false);
    if (restore) restoreFocus(state);
  }

  function rememberTrigger(ctx, state) {
    var active = document.activeElement;
    state.trigger = active && active.closest && (
      active.closest('[data-window-id]') || active.closest('[id^="window-body-"]')
    ) === ctx.body ? active : null;
  }

  function requestHeaders() {
    var headers = { "Content-Type": "application/json" };
    try {
      var token = typeof window.getGBAccessToken === "function" ? window.getGBAccessToken() : "";
      if (!token) token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
      if (token) headers.Authorization = "Bearer " + token;
    } catch (_) {
      if (window.gbLogError) window.gbLogError(_, "sheet panel token");
    }
    return headers;
  }

  function openPanel(panel, arg) {
    var ctx = panelCtx(arg);
    var root = rootFor(ctx);
    if (!root || !ctx || !ctx.body) return;
    var state = stateFor(ctx.body);
    var version = state.version + 1;
    var book = bookFor(ctx);
    state.version = version;
    abort(state);
    state.panel = panel;
    state.book = book;
    state.closed = false;
    rememberTrigger(ctx, state);

    var controller = typeof AbortController === "function" ? new AbortController() : null;
    state.controller = controller;
    setTitle(root, panel);
    setOpen(root, true);
    renderState(root, stateHtml("loading", text("sheet-loading", "Loading..."), panel, false), true);

    var sheet = loadedSheet(ctx);
    if (!sheet) {
      renderState(root, stateHtml("empty", text("sheet-sidebar-load-first", "Load a spreadsheet first."), panel, false), false);
      state.controller = null;
      return;
    }

    var request;
    try {
      request = fetch("/suite/sheet/fragments/" + panel, {
        method: "POST",
        credentials: "same-origin",
        headers: requestHeaders(),
        body: JSON.stringify(sheet),
        signal: controller ? controller.signal : undefined
      });
    } catch (error) {
      if (isCurrent(ctx, root, state, version, book)) {
        renderState(root, stateHtml("error", text("sheet-panel-load-error", "Error loading panel.") + " " + (error && error.message ? error.message : error), panel, true), false);
      }
      state.controller = null;
      return;
    }

    request
      .then(function (response) {
        return response.text().then(function (html) {
          if (!response.ok) throw new Error("HTTP " + response.status);
          return html;
        });
      })
      .then(function (html) {
        if (state.version === version && !state.closed && state.book !== bookFor(ctx)) {
          closeFor(ctx, false);
          return;
        }
        if (!isCurrent(ctx, root, state, version, book)) return;
        var body = bodyOf(root);
        if (!body) return;
        var mounted = mountFragment(body, html);
        clearBusy(body);
        state.controller = null;
        if (!mounted && window.htmx && typeof window.htmx.process === "function") window.htmx.process(root);
        focusFirst(root);
      })
      .catch(function (error) {
        if (controller && controller.signal && controller.signal.aborted) return;
        if (state.version === version && !state.closed && state.book !== bookFor(ctx)) {
          closeFor(ctx, false);
          return;
        }
        if (!isCurrent(ctx, root, state, version, book)) return;
        state.controller = null;
        renderState(root, stateHtml("error", text("sheet-panel-load-error", "Error loading panel.") + " " + (error && error.message ? error.message : error), panel, true), false);
      });
  }

  function invalidateForTarget(id) {
    var target = String(id || "");
    var bodies = document.querySelectorAll('[data-window-id]');
    for (var i = 0; i < bodies.length; i += 1) {
      var body = bodies[i];
      var state = stateFor(body);
      if (!state || state.closed) continue;
      if (String(state.book || "") === target) continue;
      closeFor(body, false);
    }
  }

  if (!window.__gbSheetPanelDelegated) {
    window.__gbSheetPanelDelegated = true;
    document.addEventListener("click", function (event) {
      var target = event.target;
      if (!target || !target.closest) return;
      var retry = target.closest("[data-sheet-panel-retry]");
      if (retry) {
        event.preventDefault();
        openPanel(retry.getAttribute("data-sheet-panel-retry"), retry);
        return;
      }
      var close = target.closest("[data-sheet-panel-close]");
      if (close) {
        event.preventDefault();
        closeFor(close, true);
      }
    });
    document.addEventListener("keydown", function (event) {
      if (event.key !== "Escape") return;
      var ctx = panelCtx(event);
      var state = stateFor(ctx && ctx.body);
      if (state && !state.closed) closeFor(ctx, true);
    });
  }

  if (typeof window.loadSheet === "function" && !window.loadSheet.__gbPanelWrapped) {
    var originalLoadSheet = window.loadSheet;
    var wrappedLoadSheet = function (id) {
      invalidateForTarget(id);
      return originalLoadSheet.apply(this, arguments);
    };
    wrappedLoadSheet.__gbPanelWrapped = true;
    window.loadSheet = wrappedLoadSheet;
  }

  window.SheetPanelDrawer = {
    open: openPanel,
    close: closeFor,
    invalidateForTarget: invalidateForTarget
  };
  window.openSheetPanel = function (panel) {
    return openPanel(panel, typeof event !== "undefined" ? event : null);
  };
  window.closeSheetPanel = function () {
    return closeFor(null, true);
  };
})();
