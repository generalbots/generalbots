"use strict";

(function () {
  window.SheetCore = {};

  // #3802 — the Advanced Actions cards run the same scoped fragment request as
  // the toolbar. The panel is inserted with innerHTML, so HTMX never sees the
  // cards on its own; this helper mounts one panel, initializes only the new
  // subtree and keeps one delegated click dispatcher per workbook window.
  var ENDPOINTS = {
    "conditional-format": "/suite/sheet/modals/conditional-format",
    "data-validation": "/suite/sheet/modals/data-validation",
    "chart": "/suite/sheet/modals/chart",
    "print-preview": "/suite/sheet/modals/print-preview",
    "ai": "/suite/sheet/modals/ai",
    "find-replace": "/suite/sheet/modals/find-replace",
  };

  function text(key, fallback) {
    if (typeof window._t === "function") {
      var value = window._t(key, fallback);
      if (value && value !== key) return value;
    }
    if (typeof window.gbT === "function") return window.gbT(key, fallback);
    return fallback;
  }

  function activeInstance() {
    try {
      var defaults = window.SheetDefaults;
      if (defaults && typeof defaults.getActiveSheetInstance === "function") {
        return defaults.getActiveSheetInstance();
      }
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet advanced actions") : console.error(error);
    }
    return null;
  }

  function instanceFor(node) {
    var body = ownerBody(node);
    var instances = window.__SHEET_INSTANCES__;
    var winId = body && (body.dataset.windowId || String(body.id || "").replace("window-body-", ""));
    if (instances && winId && instances[winId]) return instances[winId];
    return activeInstance();
  }

  function ownerBody(node) {
    if (node && node.closest) {
      var body = node.closest("[data-window-id]");
      if (body) return body;
      body = node.closest('[id^="window-body-"]');
      if (body) return body;
    }
    var instance = activeInstance();
    return (instance && instance.body) || document.body;
  }

  function panelFor(node) {
    return node && node.closest ? node.closest(".ss-advanced-actions") : null;
  }

  function statusFor(button) {
    var panel = panelFor(button);
    return panel ? panel.querySelector("[data-sheet-action-status]") : null;
  }

  function actionLabel(button) {
    return (
      button.getAttribute("data-sheet-action-label") ||
      String(button.textContent || "").trim() ||
      button.getAttribute("data-sheet-action") ||
      ""
    );
  }

  function retryButton(button) {
    var retry = document.createElement("button");
    retry.type = "button";
    retry.className = "ss-action-retry";
    retry.setAttribute("data-sheet-action", button.getAttribute("data-sheet-action") || "");
    retry.setAttribute("data-sheet-action-label", actionLabel(button));
    retry.textContent = text("action-retry", "Retry");
    return retry;
  }

  function showReason(button, message, retry) {
    var status = statusFor(button);
    if (!status) {
      if (typeof window.sheetNotify === "function") window.sheetNotify(message, true);
      return;
    }
    status.setAttribute("data-state", "error");
    status.textContent = message;
    if (retry) status.appendChild(retryButton(button));
  }

  function clearReason(button) {
    var status = statusFor(button);
    if (!status) return;
    status.removeAttribute("data-state");
    status.textContent = "";
  }

  function modalHost(node) {
    var body = ownerBody(node);
    if (body && body.querySelector) {
      var local = body.querySelector("#sheet-modal-container");
      if (local) return local;
    }
    return document.getElementById("sheet-modal-container");
  }

  function sheetId(button) {
    var panel = panelFor(button);
    var bound = panel && panel.getAttribute ? panel.getAttribute("data-sheet-id") : "";
    if (bound && bound !== "current") return bound;
    var instance = instanceFor(button);
    if (instance && instance.loadedSheet && instance.loadedSheet.id) return instance.loadedSheet.id;
    if (window.__LOADED_SHEET && window.__LOADED_SHEET.id) return window.__LOADED_SHEET.id;
    return "current";
  }

  function worksheetIndex(button) {
    var instance = instanceFor(button);
    if (instance && typeof instance.worksheetIndex === "number") {
      return Math.max(0, Math.floor(instance.worksheetIndex));
    }
    if (window.SheetCore && typeof window.SheetCore.wsIndex === "function") {
      return window.SheetCore.wsIndex();
    }
    return 0;
  }

  function panelHost(node) {
    var body = ownerBody(node);
    if (body && body.querySelector) {
      var local = body.querySelector("#sheet-content");
      if (local) return local;
    }
    return document.getElementById("sheet-content");
  }

  function requestHeaders() {
    var headers = { "Content-Type": "application/json" };
    try {
      if (typeof window.getGBAccessToken === "function") {
        var token = window.getGBAccessToken();
        if (token) headers.Authorization = "Bearer " + token;
      }
    } catch (error) {
      window.gbLogError ? window.gbLogError(error, "sheet advanced actions token") : console.error(error);
    }
    return headers;
  }

  function focusFirst(host) {
    var field = host && host.querySelector ? host.querySelector("input, select, textarea, button") : null;
    if (field && typeof field.focus === "function") field.focus();
  }

  function runAction(button) {
    var action = button.getAttribute("data-sheet-action") || "";
    var endpoint = ENDPOINTS[action];
    var label = actionLabel(button);

    if (button.getAttribute("aria-busy") === "true") {
      return Promise.resolve({ ok: false, action: action, reason: "busy" });
    }
    if (!endpoint) {
      showReason(button, text("app-actions-unavailable", "Not available") + ": " + label, false);
      return Promise.resolve({ ok: false, action: action, reason: "unavailable" });
    }

    var host = modalHost(button);
    if (!host) {
      showReason(
        button,
        text("app-actions-unavailable", "Not available") + ": " + label + " — " +
          text("sheet-panel-target-missing", "this window has no dialog area."),
        false
      );
      return Promise.resolve({ ok: false, action: action, reason: "missing-target" });
    }

    button.setAttribute("aria-busy", "true");
    var request;
    try {
      request = fetch(endpoint, {
        method: "POST",
        credentials: "same-origin",
        headers: requestHeaders(),
        body: JSON.stringify({ id: sheetId(button), worksheet_index: worksheetIndex(button) }),
      });
    } catch (error) {
      var thrown = error && error.message ? error.message : String(error);
      showReason(button, text("sheet-panel-load-error", "Error loading panel.") + " " + label + " · " + thrown, true);
      button.removeAttribute("aria-busy");
      return Promise.resolve({ ok: false, action: action, endpoint: endpoint, reason: thrown });
    }
    return request
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.text();
      })
      .then(function (html) {
        host.innerHTML = html;
        host.removeAttribute("aria-busy");
        if (window.htmx && typeof window.htmx.process === "function") window.htmx.process(host);
        clearReason(button);
        focusFirst(host);
        return { ok: true, action: action, endpoint: endpoint };
      })
      .catch(function (error) {
        var message = error && error.message ? error.message : String(error);
        showReason(button, text("sheet-panel-load-error", "Error loading panel.") + " " + label + " · " + message, true);
        return { ok: false, action: action, endpoint: endpoint, reason: message };
      })
      .then(function (result) {
        button.removeAttribute("aria-busy");
        return result;
      });
  }

  function onClick(event) {
    var button = event.target && event.target.closest ? event.target.closest("[data-sheet-action]") : null;
    if (!button || !panelFor(button)) return;
    if (event.preventDefault) event.preventDefault();
    runAction(button);
  }

  function bind(host) {
    if (!host || typeof host.addEventListener !== "function") return false;
    if (host.__ssAdvancedActionsBound) return false;
    host.addEventListener("click", onClick);
    host.__ssAdvancedActionsBound = true;
    return true;
  }

  function release(host) {
    if (!host || typeof host.removeEventListener !== "function") return false;
    if (!host.__ssAdvancedActionsBound) return false;
    host.removeEventListener("click", onClick);
    host.__ssAdvancedActionsBound = false;
    return true;
  }

  // #3803 — the inspector loader writes fragments into #sheet-panel-drawer-body
  // instead of #sheet-content. Every host that receives the advanced panel goes
  // through mount(), so the same delegated dispatcher is installed once per host
  // and removed when the host is cleared (close, newer pick, workbook switch).
  function mount(host, html) {
    if (!host) return null;
    host.innerHTML = html;
    host.removeAttribute("aria-busy");
    var panel = host.querySelector ? host.querySelector(".ss-advanced-actions") : null;
    if (panel) {
      panel.removeAttribute("aria-busy");
      bind(host);
    } else {
      release(host);
    }
    if (window.htmx && typeof window.htmx.process === "function") window.htmx.process(host);
    return panel;
  }

  window.SheetAdvancedPanel = {
    mount: mount,
    host: panelHost,
    bind: bind,
    release: release,
    run: runAction,
    endpoints: ENDPOINTS,
  };
})();
