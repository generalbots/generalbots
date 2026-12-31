/*
 * Background request bridge for the Docs/Sheets/Slides assistant (#4798).
 * Loaded by the service worker/event page after office/00_core.js.
 * Validates the request, sends it only to the configured server, and returns
 * sanitized result/error envelopes. It never logs document text or tokens.
 */
(function (global) {
  "use strict";

  var SUITE_PROVIDER_FILES = [
    "office/00_core.js",
    "office/00_selection.js",
    "office/00_suite_provider.js"
  ];
  var suiteProviderInjections = {};

  function isSuiteProviderUrl(url) {
    var core = global.GBOffice;
    if (!core || !url || !core.isSuiteUrl(url)) return false;
    var app = core.detectApp(url);
    return app === "sheets" || app === "slides";
  }

  function injectSuiteProvider(tabId, tabUrl, expectedApp) {
    var core = global.GBOffice;
    if (!core || !Number.isInteger(tabId) || tabId < 0 || !isSuiteProviderUrl(tabUrl)) {
      return Promise.resolve(false);
    }
    if (expectedApp && core.detectApp(tabUrl) !== expectedApp) {
      return Promise.resolve(false);
    }
    if (typeof chrome === "undefined" || !chrome.scripting ||
        typeof chrome.scripting.executeScript !== "function") {
      return Promise.resolve(false);
    }
    var key = String(tabId);
    if (suiteProviderInjections[key]) return suiteProviderInjections[key];
    var pending = Promise.resolve()
      .then(function () {
        return chrome.scripting.executeScript({
          target: { tabId: tabId, allFrames: false },
          world: "MAIN",
          files: SUITE_PROVIDER_FILES.slice()
        });
      })
      .then(function () { return true; })
      .catch(function () { return false; });
    suiteProviderInjections[key] = pending;
    pending.then(function () { delete suiteProviderInjections[key]; });
    return pending;
  }

  function installSuiteProviderInjection() {
    if (typeof chrome === "undefined") return;
    if (chrome.webNavigation && chrome.webNavigation.onCommitted &&
        typeof chrome.webNavigation.onCommitted.addListener === "function") {
      chrome.webNavigation.onCommitted.addListener(function (details) {
        if (!details || details.frameId !== 0) return;
        injectSuiteProvider(details.tabId, details.url, null);
      });
    }
    if (chrome.tabs && chrome.tabs.onUpdated &&
        typeof chrome.tabs.onUpdated.addListener === "function") {
      chrome.tabs.onUpdated.addListener(function (tabId, changeInfo, tab) {
        if (!changeInfo) return;
        if (changeInfo.status !== "loading" && changeInfo.status !== "complete") return;
        var url = changeInfo.url || (tab && tab.url) || "";
        if (!url) return;
        injectSuiteProvider(tabId, url, null);
      });
    }
    function backfill() {
      if (!chrome.tabs || typeof chrome.tabs.query !== "function") return;
      try {
        var maybe = chrome.tabs.query({});
        if (maybe && typeof maybe.then === "function") {
          maybe.then(function (tabs) {
            (tabs || []).forEach(function (tab) {
              if (tab && Number.isInteger(tab.id)) {
                injectSuiteProvider(tab.id, tab.url || "", null);
              }
            });
          }).catch(function () {});
        }
      } catch (error) { /* ignore */ }
    }
    if (chrome.runtime && chrome.runtime.onInstalled &&
        typeof chrome.runtime.onInstalled.addListener === "function") {
      chrome.runtime.onInstalled.addListener(backfill);
    }
    if (chrome.runtime && chrome.runtime.onStartup &&
        typeof chrome.runtime.onStartup.addListener === "function") {
      chrome.runtime.onStartup.addListener(backfill);
    }
    backfill();
  }

  function validCsrfToken(value) {
    if (typeof value !== "string") return "";
    var token = value.trim();
    if (!token || token.length > 512 || /[\r\n]/.test(token)) return "";
    return token;
  }

  function readTabCsrfToken(tabId) {
    return new Promise(function (resolve) {
      if (!Number.isInteger(tabId) || tabId < 0 || typeof chrome === "undefined" ||
          !chrome.tabs || typeof chrome.tabs.sendMessage !== "function") {
        resolve("");
        return;
      }
      var settled = false;
      function done(value) {
        if (settled) return;
        settled = true;
        resolve(validCsrfToken(value));
      }
      try {
        var maybe = chrome.tabs.sendMessage(tabId, {
          action: "gbOfficeGetCsrfToken"
        }, function (response) {
          if (chrome.runtime && chrome.runtime.lastError) {
            done("");
            return;
          }
          done(response && response.success ? response.token : "");
        });
        if (maybe && typeof maybe.then === "function") {
          maybe.then(function (response) {
            done(response && response.success ? response.token : "");
          }).catch(function () { done(""); });
        }
      } catch (error) {
        done("");
      }
    });
  }

  async function getSuiteCsrfToken(tabId) {
    var token = await readTabCsrfToken(tabId);
    if (token) return token;
    if (!Number.isInteger(tabId) || tabId < 0 || typeof chrome === "undefined" ||
        !chrome.scripting || typeof chrome.scripting.executeScript !== "function") {
      return "";
    }
    try {
      var results = await chrome.scripting.executeScript({
        target: { tabId: tabId, allFrames: false },
        func: function () {
          var value = "";
          try {
            var meta = document.querySelector(
              'meta[name="csrf-token"], meta[name="gb-csrf-token"]');
            if (meta && meta.content) value = String(meta.content);
          } catch (error) { value = ""; }
          if (!value) {
            try {
              var match = String(document.cookie || "").match(
                /(?:^|;\s*)csrf_token=([^;]+)/);
              if (match) {
                try { value = decodeURIComponent(match[1]); } catch (e) { value = match[1]; }
              }
            } catch (error) { value = ""; }
          }
          return String(value || "").trim();
        }
      });
      var result = results && results[0] ? results[0].result : "";
      return validCsrfToken(result);
    } catch (error) {
      return "";
    }
  }

  async function postOfficeJson(url, headers, payload, suiteRequest) {
    var controller =
      typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller
      ? setTimeout(function () { controller.abort(); }, 60000)
      : null;
    try {
      var response = await fetch(url, {
        method: "POST",
        headers: headers,
        credentials: suiteRequest ? "include" : "omit",
        body: JSON.stringify(payload),
        signal: controller ? controller.signal : undefined
      });
      if (timer) clearTimeout(timer);
      return { response: response };
    } catch (error) {
      if (timer) clearTimeout(timer);
      return { networkError: true };
    }
  }

  async function readJsonBody(response) {
    try {
      return await response.json();
    } catch (error) {
      return null;
    }
  }

  async function handleOfficeTransform(
    app, actionId, context, options, tabUrl, defaults, tabId
  ) {
    var core = global.GBOffice;
    if (!core) return { success: false, error: "unsupported_app" };
    var settings = await chrome.storage.sync.get(defaults || {});
    var language =
      (options && options.targetLanguage) ||
      settings.officeTargetLanguage ||
      "English";
    var built = core.buildRequest(app, actionId, context, {
      targetLanguage: language
    });
    if (!built.ok) return { success: false, error: built.error };

    var baseUrl = core.resolveBaseUrl(tabUrl, settings.serverUrl);
    var endpoint = core.endpointFor(app);
    if (!endpoint) return { success: false, error: "unsupported_app" };
    var suiteRequest = Boolean(tabUrl && core.isSuiteUrl(tabUrl));

    var headers = { "Content-Type": "application/json" };
    if (!suiteRequest && settings.authToken) {
      headers.Authorization = "Bearer " + settings.authToken;
    }
    var csrfToken = "";
    if (suiteRequest) {
      csrfToken = await getSuiteCsrfToken(tabId);
      if (csrfToken) headers["X-CSRF-Token"] = csrfToken;
    }
    var response = null;
    var body = null;
    for (var attempt = 0; attempt < 2; attempt += 1) {
      var posted = await postOfficeJson(baseUrl + endpoint, headers, built.payload, suiteRequest);
      if (posted.networkError) return { success: false, error: "network_error" };
      response = posted.response;
      if (response.ok) break;
      body = await readJsonBody(response);
      if (attempt === 0 && suiteRequest && response.status === 403 &&
          body && body.error === "csrf_validation_failed") {
        var refreshed = await getSuiteCsrfToken(tabId);
        if (refreshed && refreshed !== csrfToken) {
          csrfToken = refreshed;
          headers["X-CSRF-Token"] = csrfToken;
          body = null;
          continue;
        }
        return { success: false, error: "csrf_required" };
      }
      break;
    }
    if (!response.ok) {
      if (response.status === 503 && body && body.error === "ai_unavailable") {
        var reason =
          body.reason === "not_configured" || body.reason === "provider_error"
            ? body.reason
            : undefined;
        return { success: false, error: "ai_unavailable", reason: reason };
      }
      if (response.status === 401 || response.status === 403) {
        if (body && body.error === "csrf_validation_failed") {
          return { success: false, error: "csrf_required" };
        }
        return { success: false, error: "auth_required" };
      }
      return { success: false, error: "http_" + response.status };
    }
    var responseBody = await readJsonBody(response);
    if (!responseBody) return { success: false, error: "invalid_response" };
    var parsed = core.parseResponse(responseBody);
    if (!parsed.ok) {
      return { success: false, error: parsed.error, reason: parsed.reason };
    }
    return { success: true, text: parsed.text };
  }

  async function handleOfficeContextMenu(info, tab, app, actionId, defaults, notify) {
    var settings = await chrome.storage.sync.get(defaults || {});
    var result = await handleOfficeTransform(
      app,
      actionId,
      { text: info.selectionText },
      { targetLanguage: settings.officeTargetLanguage || "English" },
      tab && tab.url ? tab.url : "",
      defaults,
      tab && Number.isInteger(tab.id) ? tab.id : undefined
    );
    if (!tab || !tab.id) return;
    if (result.success && result.text) {
      chrome.tabs
        .sendMessage(tab.id, {
          action: "gbOfficeShowResult",
          actionId: actionId,
          text: result.text
        })
        .catch(function () {
          if (notify) {
            notify(
              "General Bots",
              "Open the General Bots sidebar or reload the page to see the result."
            );
          }
        });
      return;
    }
    var key =
      result.error === "ai_unavailable"
        ? "office-status-ai-unavailable"
        : result.error === "auth_required"
          ? "office-status-auth-required"
          : result.error === "csrf_required" ||
              result.error === "csrf_validation_failed"
            ? "office-status-csrf-required"
            : result.error === "selection_unavailable"
              ? "office-status-selection-unreadable"
              : result.error === "too_long"
                ? "office-status-too-long"
                : "office-status-error";
    chrome.tabs
      .sendMessage(tab.id, { action: "gbOfficeShowError", key: key })
      .catch(function () {
        if (notify) {
          notify("General Bots", "The office action failed and nothing was changed.");
        }
      });
  }

  global.GBOfficeBackground = {
    handleOfficeTransform: handleOfficeTransform,
    handleOfficeContextMenu: handleOfficeContextMenu,
    injectSuiteProvider: injectSuiteProvider,
    installSuiteProviderInjection: installSuiteProviderInjection,
    getSuiteCsrfToken: getSuiteCsrfToken
  };
})(globalThis);
