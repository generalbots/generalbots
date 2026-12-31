/*
 * Content-script transport helpers for the BotPlugin office assistant (#4798).
 * Reads the JS-readable double-submit CSRF token for same-origin suite
 * requests and asks the background worker to inject the MAIN-world provider
 * on demand. It never logs or persists the token.
 */
(function (global) {
  "use strict";

  function ensureSuiteProvider(targetApp) {
    return new Promise(function (resolve) {
      if (typeof chrome === "undefined" || !chrome.runtime ||
          typeof chrome.runtime.sendMessage !== "function") {
        resolve(false);
        return;
      }
      var settled = false;
      function done(value) {
        if (settled) return;
        settled = true;
        resolve(Boolean(value));
      }
      try {
        var maybe = chrome.runtime.sendMessage({
          action: "officeEnsureProvider",
          app: targetApp
        }, function (response) {
          if (chrome.runtime.lastError) {
            done(false);
            return;
          }
          done(response && response.success);
        });
        if (maybe && typeof maybe.then === "function") {
          maybe.then(function (response) { done(response && response.success); })
            .catch(function () { done(false); });
        }
      } catch (error) {
        done(false);
      }
    });
  }

  function readCsrfToken() {
    var token = "";
    try {
      var meta = document.querySelector(
        'meta[name="csrf-token"], meta[name="gb-csrf-token"]');
      if (meta && meta.content) token = String(meta.content);
    } catch (error) {
      token = "";
    }
    if (!token) {
      try {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) {
          try { token = decodeURIComponent(match[1]); } catch (e) { token = match[1]; }
        }
      } catch (error) {
        token = "";
      }
    }
    token = String(token || "").trim();
    if (!token || token.length > 512 || /[\r\n]/.test(token)) return "";
    return token;
  }

  global.GBOfficeTransport = {
    ensureSuiteProvider: ensureSuiteProvider,
    readCsrfToken: readCsrfToken
  };
})(globalThis);
