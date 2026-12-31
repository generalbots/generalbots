/*
 * Narrow MAIN-world context provider for General Bots suite Sheets/Slides (#4798).
 * Injected only on suite pages so the isolated content script never reads page
 * globals. It answers explicit same-origin requests and returns only validated
 * range/cell or slide title/body context; speaker notes are never included.
 */
(function (global) {
  "use strict";

  // Manifest-declared MAIN scripts and the background chrome.scripting fallback
  // can both run on the same document. Register the listener once.
  if (global.__gbOfficeSuiteProviderInstalled === true) return;

  var core = global.GBOffice;
  if (!core) return;

  var REQUEST_TYPE = "GB_OFFICE_CONTEXT_REQUEST";
  var RESPONSE_TYPE = "GB_OFFICE_CONTEXT_RESPONSE";

  function validRequest(data, meta) {
    if (!data || typeof data !== "object") return false;
    if (data.type !== REQUEST_TYPE) return false;
    if (!meta || !meta.origin || meta.origin !== meta.expectedOrigin) return false;
    if (meta.sourceMatches !== true) return false;
    if (data.app !== "sheets" && data.app !== "slides") return false;
    if (typeof data.requestId !== "string" || !data.requestId ||
        data.requestId.length > 64) return false;
    if (!core.isSuiteUrl(location.href)) return false;
    return core.detectApp(location.href) === data.app;
  }

  function buildContext(app) {
    if (app === "sheets") {
      var sheet = core.collectSheetSelection(global, core.MAX_SHEET_CELLS);
      return sheet ? core.sanitizeSuiteContext("sheets", sheet) : null;
    }
    if (app === "slides") {
      var slide = core.collectSlidesContext(global.document, global);
      return slide ? core.sanitizeSuiteContext("slides", slide) : null;
    }
    return null;
  }

  function reply(data, ok, context, reason) {
    var message = {
      type: RESPONSE_TYPE,
      requestId: data.requestId,
      app: data.app,
      ok: ok
    };
    if (ok) message.context = context;
    else if (reason) message.reason = reason;
    try { global.postMessage(message, location.origin); } catch (error) { /* ignore */ }
  }

  function onMessage(event) {
    if (!event || !event.source || event.origin !== location.origin) return;
    if (event.source !== global) return;
    var data = event.data;
    if (!validRequest(data, {
      origin: event.origin,
      expectedOrigin: location.origin,
      sourceMatches: event.source === global
    })) return;
    try {
      reply(data, true, buildContext(data.app));
    } catch (error) {
      reply(data, false, null, "unavailable");
    }
  }

  if (typeof global.addEventListener === "function" &&
      typeof global.postMessage === "function") {
    global.addEventListener("message", onMessage);
  }

  global.GBOfficeSuiteProvider = {
    validRequest: validRequest,
    buildContext: buildContext
  };
  global.__gbOfficeSuiteProviderInstalled = true;
  try {
    global.postMessage({
      type: "GB_OFFICE_PROVIDER_READY",
      version: 1,
      app: core.detectApp(global.location ? global.location.href : "")
    }, global.location.origin);
  } catch (error) { /* ignore */ }
})(globalThis);
