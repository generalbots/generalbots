"use strict";

// #4194 — live save/export watcher for the deck ledger. Keeps failed writes
// visible with a retry action, tracks fetch/htmx save receipts and resets the
// ledger when a deck opens or its canvas fragment is ready.
(function (window) {
  if (!window || !window.document) return;
  var doc = window.document;
  var ledger = window.GBSlidesLedger;
  if (!ledger) return;
  var state = ledger.state;

  function replayRequest(url, init) {
    var copy = Object.assign({}, init || {});
    return function () { return window.fetch(url, copy); };
  }

  function canReplay(url, init) {
    return typeof url === "string" && !!url &&
      (!init || init.body === undefined || init.body === null || typeof init.body === "string");
  }

  function interceptFetch() {
    if (typeof window.fetch !== "function" || window.__gbSlidesLedgerFetchWrapped) return;
    window.__gbSlidesLedgerFetchWrapped = true;
    var nativeFetch = window.fetch;
    window.fetch = function (input, init) {
      var url = typeof input === "string" ? input : (input && input.url) || "";
      var method = String((init && init.method) || "GET").toUpperCase();
      var isMutation = /\/api\/slides\/(?:element|slide\/|slides\/|theme|presentation|save|import|delete|media|rename|transition)(?:[/?]|$)/.test(url) &&
        method !== "GET";
      var isExport = /\/api\/slides\/export(?:[?/]|$)/.test(url);
      var isSave = /\/api\/slides\/save(?:[?/]|$)/.test(url);
      if (isMutation && !isExport) {
        state.modelPending = true;
        state.modelFailed = false;
        state.modelFailDetail = "";
        state.exportFailed = false;
        if (state.retryKind === "export" || state.retryKind === "save") ledger.clearRetry();
        ledger.render();
      }
      var result = nativeFetch.apply(window, arguments);
      if ((isMutation || isExport) && result && typeof result.then === "function") {
        result.then(function (response) {
          if (isExport) {
            if (!response.ok) {
              ledger.markExportFailed({
                message: "HTTP " + response.status,
                status: response.status
              }, response.headers);
            }
            return;
          }
          if (!isMutation) return;
          state.modelPending = false;
          if (response && response.ok) {
            state.modelSaved = true;
            state.modelFailed = false;
            state.modelFailDetail = "";
            if (isSave && response && typeof response.clone === "function") {
              response.clone().json().then(function (body) {
                ledger.applySaveReceipt(body);
                ledger.render();
                ledger.scheduleRefresh(80);
              }).catch(function () {
                ledger.render();
                ledger.scheduleRefresh(80);
              });
            } else {
              ledger.render();
              ledger.scheduleRefresh(80);
            }
          } else {
            var status = response && response.status ? response.status : 0;
            state.modelSaved = false;
            state.modelFailed = true;
            state.modelFailDetail = "HTTP " + (status || "?");
            ledger.setRetry("save", "slides-ledger-retry-save", "Retry save",
              (status === 0 || status >= 500 || status === 408 || status === 429) && canReplay(url, init)
                ? replayRequest(url, init) : ledger.saveRetry);
            ledger.render();
          }
        }, function () {
          if (isMutation) {
            state.modelPending = false;
            state.modelSaved = false;
            state.modelFailed = true;
            state.modelFailDetail = "offline";
            ledger.setRetry("save", "slides-ledger-retry-save", "Retry save",
              canReplay(url, init) ? replayRequest(url, init) : ledger.saveRetry);
            ledger.render();
          } else if (isExport) {
            ledger.markExportFailed({ message: "offline" });
          }
        });
      }
      return result;
    };
  }

  function resetOnOpen() {
    state.deckId = "";
    state.baseline = null;
    state.current = null;
    state.baselineRevision = null;
    state.lastRevision = null;
    state.modelSaved = false;
    state.modelPending = false;
    state.modelFailed = false;
    state.modelFailDetail = "";
    state.exportFailed = false;
    state.exportState = "";
    state.exportDetail = "";
    state.exportWarnings = [];
    state.lastExportRevision = null;
    state.flushPending = false;
    state.lastSaveReceipt = null;
    ledger.clearRetry();
    ledger.scheduleRefresh(30);
  }

  function bindEvents() {
    doc.addEventListener("htmx:afterSwap", function () { ledger.scheduleRefresh(30); });
    doc.addEventListener("gb:slides-canvas-ready", function () { ledger.scheduleRefresh(30); });
    doc.addEventListener("gb:slides-deck-open", resetOnOpen);
    doc.addEventListener("htmx:afterRequest", function (event) {
      var detail = event && event.detail || {};
      var path = detail.path || (detail.pathInfo && detail.pathInfo.requestPath) || "";
      if (!/\/api\/slides\/save/.test(String(path))) return;
      if (detail.successful === false) {
        state.modelSaved = false;
        state.modelFailed = true;
        state.modelFailDetail = "HTTP " + ((detail.xhr && detail.xhr.status) || "?");
        ledger.setRetry("save", "slides-ledger-retry-save", "Retry save", ledger.saveRetry);
      } else {
        state.modelSaved = true;
        state.modelFailed = false;
        state.modelFailDetail = "";
        ledger.clearRetry();
        try {
          var body = detail.xhr && detail.xhr.responseText
            ? JSON.parse(detail.xhr.responseText) : null;
          if (body) ledger.applySaveReceipt(body);
        } catch (_) { /* receipt is optional */ }
      }
      ledger.render();
      ledger.scheduleRefresh(60);
    });
  }

  function boot() {
    interceptFetch();
    bindEvents();
    if (doc.readyState === "loading") {
      doc.addEventListener("DOMContentLoaded", function () { ledger.scheduleRefresh(50); });
    } else {
      ledger.scheduleRefresh(50);
    }
    if (typeof window.MutationObserver === "function") {
      var observer = new window.MutationObserver(function () {
        if (doc.querySelector(".sl-view-header") && !doc.querySelector("[data-slides-ledger]")) {
          ledger.render();
        }
      });
      observer.observe(doc.body || doc.documentElement, { childList: true, subtree: true });
    }
    if (typeof window.setInterval === "function") {
      window.setInterval(function () {
        if (!doc.querySelector("[data-slides-ledger]")) ledger.render();
      }, 1200);
    }
  }

  ledger.interceptFetch = interceptFetch;
  ledger.bindEvents = bindEvents;
  ledger.boot = boot;
  boot();
})(typeof window !== "undefined" ? window : null);
