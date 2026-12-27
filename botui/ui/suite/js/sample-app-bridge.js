/* Normal-app Sample workday panel (#4244).
 * Loaded by the desktop shell: when an app window carries sample/sample_group
 * deep-link params it renders the persisted training records beside the real
 * app data (never inside it) and wires sample-only actions to the run API.
 */
"use strict";
(function (window, document) {
  var API = "/api/settings/sample";
  var R = window.GBSampleAppRender || {
    title: function () { return "Sample workday"; },
    body: function () { return ""; },
    shell: function () { return ""; },
    records: function (records, appId) {
      return (Array.isArray(records) ? records : []).filter(function (record) { return record && record.app_id === appId; });
    }
  };
  var observed = typeof WeakMap === "function" ? new WeakMap() : null;
  var syncTimer = null;

  function t(key, fallback, params) {
    var text = null;
    if (typeof window.gbT === "function") {
      try { text = window.gbT(key, fallback, params); } catch (_) { text = null; }
    }
    if (text == null || text === key) text = fallback == null ? key : String(fallback);
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  }
  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[ch];
    });
  }
  function currentLocale() {
    try { if (window.i18n && typeof window.i18n.getLocale === "function") return window.i18n.getLocale(); } catch (_) {}
    try { if (window.localStorage) return window.localStorage.getItem("gb-locale") || "en"; } catch (_) {}
    return "en";
  }
  function authHeaders() {
    var headers = { "Accept": "application/json", "X-Locale": currentLocale() };
    try {
      var token = "";
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") token = window.GBSecurity.getToken() || "";
      else if (window.GBSession && typeof window.GBSession.token === "function") token = window.GBSession.token() || "";
      if (token) headers.Authorization = "Bearer " + token;
      if (window.GBSecurity && typeof window.GBSecurity.csrfToken === "function") {
        var csrf = window.GBSecurity.csrfToken();
        if (csrf) headers["X-CSRF-Token"] = csrf;
      }
    } catch (_) {}
    return headers;
  }
  function request(method, url, body) {
    var options = { method: method, credentials: "same-origin", cache: "no-store", headers: authHeaders() };
    if (body !== undefined) {
      options.headers["Content-Type"] = "application/json";
      options.body = JSON.stringify(body);
    }
    return Promise.resolve(window.fetch(url, options)).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        if (text) { try { data = JSON.parse(text); } catch (_) { data = { detail: text }; } }
        return { ok: response.ok, status: response.status, body: data };
      });
    });
  }
  function closeContainer(container) {
    var panel = container.querySelector ? container.querySelector(".gb-sample-app-panel") : null;
    if (panel && panel.parentNode) panel.parentNode.removeChild(panel);
    container._samplePanel = null;
    container._sampleKey = null;
    container._sampleContext = null;
  }
  function appIdFor(container) {
    var body = container.closest ? container.closest("[data-gb-window-app]") : null;
    if (body) {
      var attr = body.getAttribute("data-gb-window-app");
      if (attr) return attr;
    }
    var root = container.querySelector ? container.querySelector("[data-gb-app]") : null;
    var raw = root ? root.getAttribute("data-gb-app") : "";
    if (raw === "explorer") return "drive";
    if (raw === "sheets") return "sheet";
    return raw || "";
  }
  function windowParams(container, appId) {
    var body = container.closest ? container.closest("[data-gb-window-app]") : null;
    var host = body && body.closest ? body.closest("[id^='window-']") : null;
    var raw = (body && body.__gbWindowParams) || (host && host.__gbWindowParams) || null;
    if (!raw || !raw.sample) {
      try {
        var query = new URLSearchParams(window.location.search || "");
        if (query.get("sample") && (!query.get("app") || query.get("app") === appId)) {
          raw = {
            sample: query.get("sample"),
            sample_group: query.get("sample_group") || "",
            sample_run: query.get("sample_run") || "",
            sample_locale: query.get("sample_locale") || ""
          };
        }
      } catch (_) {}
    }
    if (!raw || !raw.sample) raw = window.__gbAppParams__ || {};
    return raw || {};
  }
  function appRoot(container, appId) {
    var selector = appId === "drive" ? "#drive-app" : (appId === "sheet" ? "#sheet-app" : '[data-gb-app="' + appId + '"]');
    return container.querySelector(selector) || container.querySelector(".gb-app, .mail-layout, .tasks-app, .analytics-container") || container.firstElementChild;
  }
  function setPanelStatus(panel, message) {
    var node = panel && panel.querySelector ? panel.querySelector(".gb-sample-app-status") : null;
    if (node) node.textContent = message || "";
  }
  function renderRecords(container, panel, appId, run, records, drive) {
    panel.innerHTML = R.shell(run, appId, R.body(appId, R.records(records, appId), drive), "");
  }
  function renderMessage(panel, run, appId, message) {
    panel.innerHTML = R.shell(run, appId, '<p class="note">' + esc(message) + "</p>" +
      '<button type="button" class="gb-sample-app-btn" data-sample-retry="1">' +
      esc(t("sample-retry", "Retry")) + "</button>", "");
  }
  function loadContext(container, appId, params, panel) {
    panel.innerHTML = R.shell(null, appId, '<p class="note">' +
      esc(t("sample-app-loading", "Loading sample data…")) + "</p>", "");
    return request("GET", API).then(function (result) {
      if (!result.ok || !result.body) {
        renderMessage(panel, null, appId, t("sample-app-load-failed", "Could not load the sample data for this app."));
        return;
      }
      var body = result.body;
      var run = body.run || null;
      var activeTemplate = body.template || (run && run.template) || null;
      if ((params.sample && activeTemplate && params.sample !== activeTemplate) ||
          (params.sample_run && run && run.id && params.sample_run !== run.id)) {
        renderMessage(panel, run, appId, t("sample-app-mismatch", "The active sample belongs to a different company. Open Settings → Sample to switch."));
        return;
      }
      if (!activeTemplate || !run || !run.id || run.status !== "active") {
        renderMessage(panel, run, appId, t("sample-app-no-active", "No active sample workday for this company. Open Settings → Sample to start or resume it."));
        return;
      }
      var groups = Array.isArray(run.enabled_groups) ? run.enabled_groups : [];
      if (params.sample_group && groups.length && groups.indexOf(params.sample_group) === -1) {
        renderMessage(panel, run, appId, t("sample-app-no-active", "No active sample workday for this company. Open Settings → Sample to start or resume it."));
        return;
      }
      var base = API + "/runs/" + encodeURIComponent(run.id);
      var pending = [request("GET", base + "/records?app=" + encodeURIComponent(appId))];
      if (appId === "drive") pending.push(request("GET", base + "/drive"));
      return Promise.all(pending).then(function (responses) {
        var recordsResult = responses[0];
        var driveResult = responses[1];
        if (!recordsResult || !recordsResult.ok || (appId === "drive" && (!driveResult || !driveResult.ok))) {
          renderMessage(panel, run, appId, t("sample-app-load-failed", "Could not load the sample data for this app."));
          return;
        }
        container._sampleContext = { appId: appId, params: params, run: run };
        renderRecords(container, panel, appId, run, recordsResult.body.records || [], driveResult ? driveResult.body : null);
      });
    }).catch(function () {
      renderMessage(panel, null, appId, t("sample-app-load-failed", "Could not load the sample data for this app."));
    });
  }
  function syncContainer(container, force) {
    if (!container) return;
    var appId = appIdFor(container);
    var params = windowParams(container, appId);
    if (!appId || !params || !params.sample || !container.querySelector) {
      if (container._samplePanel) closeContainer(container);
      return;
    }
    var key = [appId, params.sample || "", params.sample_group || "", params.sample_run || ""].join("|");
    var panel = container._samplePanel;
    if (panel && panel.parentNode !== container && container.querySelector) {
      panel = container.querySelector(".gb-sample-app-panel");
      container._samplePanel = panel;
    }
    if (panel && container._sampleKey === key && !force) return;
    if (!panel) {
      panel = document.createElement("section");
      panel.className = "gb-sample-app-panel";
      panel.setAttribute("role", "region");
      panel.setAttribute("aria-label", t("sample-workday-title", "Sample workday"));
      var root = appRoot(container, appId);
      var host = root && root.parentNode ? root.parentNode : container;
      host.insertBefore(panel, root || container.firstChild || null);
      container._samplePanel = panel;
      container._sampleContext = { appId: appId, params: params };
    }
    panel.setAttribute("data-gb-sample-app", appId);
    container._sampleKey = key;
    loadContext(container, appId, params, panel);
  }
  function syncAll(force) {
    var containers = document.querySelectorAll(".gb-window-content");
    Array.prototype.forEach.call(containers, function (container) { syncContainer(container, !!force); });
  }
  function scheduleSync() {
    if (syncTimer) return;
    syncTimer = setTimeout(function () { syncTimer = null; syncAll(false); }, 20);
  }
  function containerForNode(node) {
    if (!node) return null;
    var el = node.nodeType === 1 ? node : node.parentNode;
    if (!el || !el.closest) return null;
    return el.closest(".gb-window-content");
  }
  function refreshContainer(container) {
    if (!container || !container._sampleContext) return Promise.resolve();
    var context = container._sampleContext;
    var panel = container._samplePanel;
    if (!panel) return Promise.resolve();
    return loadContext(container, context.appId, context.params, panel);
  }
  function transition(container, key, action) {
    var context = container && container._sampleContext;
    var panel = container && container._samplePanel;
    if (!context || !panel) return;
    var comment = "";
    if (action === "return" || action === "reply") {
      var promptText = action === "return"
        ? t("sample-colleague-return-prompt", "Reason for returning")
        : t("sample-colleague-reply-prompt", "Reply message");
      try { comment = window.prompt(promptText, "") || ""; } catch (_) { comment = ""; }
    }
    var url = API + "/runs/" + encodeURIComponent(context.run.id) + "/records/" +
      encodeURIComponent(key) + "/transition";
    request("POST", url, { action: action, comment: comment }).then(function (result) {
      if (!result.ok) {
        setPanelStatus(panel, t("sample-colleague-action-failed", "That action could not be completed."));
        return;
      }
      setPanelStatus(panel, result.body && result.body.duplicate
        ? t("sample-colleague-already-recorded", "Already recorded.")
        : t("sample-colleague-saved", "Saved."));
      refreshContainer(container);
    }).catch(function () {
      setPanelStatus(panel, t("sample-colleague-action-failed", "That action could not be completed."));
    });
  }
  function updateCell(container, path, cell, value) {
    var context = container && container._sampleContext;
    var panel = container && container._samplePanel;
    if (!context || !panel) return;
    var url = API + "/runs/" + encodeURIComponent(context.run.id) + "/drive/update";
    request("POST", url, { path: path, cell: cell, value: Number(value) }).then(function (result) {
      if (!result.ok) {
        setPanelStatus(panel, t("sample-colleague-workbook-failed", "The workbook update failed."));
        return;
      }
      setPanelStatus(panel, t("sample-colleague-workbook-saved", "Workbook saved."));
      refreshContainer(container);
    }).catch(function () {
      setPanelStatus(panel, t("sample-colleague-workbook-failed", "The workbook update failed."));
    });
  }
  function download(container, path) {
    var context = container && container._sampleContext;
    if (!context) return;
    var url = API + "/runs/" + encodeURIComponent(context.run.id) + "/drive/content?path=" + encodeURIComponent(path);
    request("GET", url).then(function (result) {
      if (!result.ok || !result.body.content_base64 || typeof window.atob !== "function") return;
      var binary = window.atob(result.body.content_base64);
      var bytes = new Uint8Array(binary.length);
      for (var i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
      var blob = new Blob([bytes], { type: result.body.mime_type || "application/octet-stream" });
      var href = URL.createObjectURL(blob);
      var anchor = document.createElement("a");
      anchor.href = href;
      anchor.download = result.body.filename || "sample-file";
      document.body.appendChild(anchor);
      anchor.click();
      document.body.removeChild(anchor);
      setTimeout(function () { URL.revokeObjectURL(href); }, 1500);
    });
  }
  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var panel = target.closest(".gb-sample-app-panel");
    if (!panel) return;
    var container = containerForNode(panel);
    if (!container) return;
    if (target.closest("[data-sample-retry]")) { refreshContainer(container); return; }
    var transitionBtn = target.closest("[data-sample-transition]");
    if (transitionBtn) {
      transition(container, transitionBtn.getAttribute("data-sample-key"), transitionBtn.getAttribute("data-sample-transition"));
      return;
    }
    var downloadBtn = target.closest("[data-sample-download]");
    if (downloadBtn) { download(container, downloadBtn.getAttribute("data-sample-download")); return; }
    var saveBtn = target.closest("[data-sample-cell-save]");
    if (saveBtn) {
      var cellInput = panel.querySelector("[data-sample-cell-input]");
      var valueInput = panel.querySelector("[data-sample-value-input]");
      updateCell(container, saveBtn.getAttribute("data-sample-cell-save"),
        cellInput ? cellInput.value : "E8", valueInput ? valueInput.value : "0");
    }
  });
  window.addEventListener("gb:sample-changed", function () { syncAll(true); });
  window.addEventListener("gb-sample-refresh", function () { syncAll(true); });
  window.addEventListener("localeChanged", function () { syncAll(true); });
  window.addEventListener("i18n:localeChanged", function () { syncAll(true); });
  window.addEventListener("storage", function (event) {
    if (event && event.key === "gb-sample-refresh") syncAll(true);
  });
  document.addEventListener("gb:deep-link", scheduleSync);
  document.addEventListener("gb-window-changed", scheduleSync);
  if (typeof MutationObserver === "function" && document.body) {
    var observer = new MutationObserver(function (mutations) {
      for (var i = 0; i < mutations.length; i++) {
        var added = mutations[i].addedNodes || [];
        for (var j = 0; j < added.length; j++) {
          var node = added[j];
          if (node.nodeType !== 1) continue;
          if (node.classList && (node.classList.contains("gb-window-content") || node.classList.contains("gb-sample-app-panel")) ||
              (node.querySelector && node.querySelector(".gb-window-content"))) {
            scheduleSync();
            return;
          }
        }
      }
    });
    observer.observe(document.body, { childList: true, subtree: true });
  }
  window.GBSampleAppBridge = {
    sync: syncAll,
    refresh: refreshContainer,
    _syncContainer: syncContainer
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", function () { syncAll(false); });
  else syncAll(false);
})(window, document);
