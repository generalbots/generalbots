/*
 * Background request bridge for the Docs/Sheets/Slides assistant (#4798).
 * Loaded by the service worker/event page after office/00_core.js.
 * Validates the request, sends it only to the configured server, and returns
 * sanitized result/error envelopes. It never logs document text or tokens.
 */
(function (global) {
  "use strict";

  async function handleOfficeTransform(app, actionId, context, options, tabUrl, defaults) {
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
    var controller =
      typeof AbortController === "function" ? new AbortController() : null;
    var timer = controller
      ? setTimeout(function () { controller.abort(); }, 60000)
      : null;
    var response;
    try {
      response = await fetch(baseUrl + endpoint, {
        method: "POST",
        headers: headers,
        credentials: suiteRequest ? "include" : "omit",
        body: JSON.stringify(built.payload),
        signal: controller ? controller.signal : undefined
      });
    } catch (error) {
      if (timer) clearTimeout(timer);
      return { success: false, error: "network_error" };
    }
    if (timer) clearTimeout(timer);
    if (!response.ok) {
      var body = null;
      try {
        body = await response.json();
      } catch (error) {
        body = null;
      }
      if (response.status === 503 && body && body.error === "ai_unavailable") {
        var reason =
          body.reason === "not_configured" || body.reason === "provider_error"
            ? body.reason
            : undefined;
        return { success: false, error: "ai_unavailable", reason: reason };
      }
      if (response.status === 401 || response.status === 403) {
        return { success: false, error: "auth_required" };
      }
      return { success: false, error: "http_" + response.status };
    }
    var responseBody;
    try {
      responseBody = await response.json();
    } catch (error) {
      return { success: false, error: "invalid_response" };
    }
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
      defaults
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
    handleOfficeContextMenu: handleOfficeContextMenu
  };
})(globalThis);
