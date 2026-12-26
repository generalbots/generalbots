/*
 * Shared office-assistant contracts for BotPlugin (#4798).
 * Used by the content script and the background service worker; pure data
 * helpers only. It never reads storage, clipboard, credentials or the network.
 */
(function (global) {
  "use strict";

  var APPS = ["docs", "sheets", "slides"];
  var MAX_TEXT = 8000;
  var MAX_SHEET_CELLS = 500;
  var MAX_SLIDE_CHARS = 4000;

  var ACTION_DEFS = {
    summarize: {
      apps: ["docs", "sheets", "slides"],
      replace: false,
      prompt: "Summarize this text concisely, preserving the key facts."
    },
    improve: {
      apps: ["docs", "sheets", "slides"],
      replace: true,
      prompt: "Improve this text: fix grammar, spelling, clarity and flow while preserving meaning."
    },
    simplify: {
      apps: ["docs", "sheets", "slides"],
      replace: true,
      prompt: "Rewrite this text more simply and concisely using everyday words."
    },
    grammar: {
      apps: ["docs", "sheets", "slides"],
      replace: true,
      prompt: "Fix grammar and spelling while preserving the original meaning."
    },
    translate: {
      apps: ["docs", "sheets", "slides"],
      replace: true,
      needsLanguage: true,
      prompt: "Translate this text faithfully, preserving tone and meaning."
    },
    explain: {
      apps: ["docs", "sheets", "slides"],
      replace: false,
      prompt: "Explain this text clearly and concisely."
    },
    formulaExplain: {
      apps: ["sheets"],
      replace: false,
      prompt: "Explain the selected spreadsheet cells and any formulas in them."
    },
    formulaGenerate: {
      apps: ["sheets"],
      replace: false,
      prompt: "Generate a spreadsheet formula for the selected cells or request."
    },
    cleanData: {
      apps: ["sheets"],
      replace: false,
      prompt: "Clean and normalize the selected spreadsheet data and describe the changes."
    },
    slideOutline: {
      apps: ["slides"],
      replace: false,
      prompt: "Turn this slide content into a concise outline."
    },
    speakerNotes: {
      apps: ["slides"],
      replace: false,
      prompt: "Write concise speaker notes for this slide."
    },
    slideTranslate: {
      apps: ["slides"],
      replace: false,
      needsLanguage: true,
      prompt: "Translate the slide text faithfully, preserving structure and tone."
    }
  };

  var APP_ACTIONS = {
    docs: ["summarize", "improve", "simplify", "grammar", "translate", "explain"],
    sheets: ["summarize", "improve", "formulaExplain", "formulaGenerate", "cleanData", "translate"],
    slides: ["summarize", "slideOutline", "speakerNotes", "improve", "slideTranslate"]
  };

  var ENDPOINTS = {
    docs: "/api/docs/ai",
    sheets: "/api/sheet/ai",
    slides: "/api/slides/ai"
  };

  function isSuiteHost(host) {
    return host === "localhost" || host === "127.0.0.1" ||
      host === "generalbots.org" || host.endsWith(".generalbots.org") ||
      host === "generalbots.com" || host.endsWith(".generalbots.com") ||
      host === "pragmatismo.com.br" || host.endsWith(".pragmatismo.com.br");
  }

  function detectApp(url) {
    var parsed;
    try {
      parsed = new URL(String(url || ""));
    } catch (error) {
      return null;
    }
    var host = parsed.hostname.toLowerCase();
    var path = parsed.pathname;
    if (host === "docs.google.com") {
      if (path.indexOf("/document") === 0) return "docs";
      if (path.indexOf("/spreadsheets") === 0) return "sheets";
      if (path.indexOf("/presentation") === 0) return "slides";
      return null;
    }
    if (host === "sheets.google.com") return "sheets";
    if (host === "slides.google.com") return "slides";
    if (!isSuiteHost(host)) return null;
    if (/\/suite\/docs(\/|$)/.test(path)) return "docs";
    if (/\/suite\/sheet(\/|$)/.test(path)) return "sheets";
    if (/\/suite\/slides(\/|$)/.test(path)) return "slides";
    return null;
  }

  function isSuiteUrl(url) {
    try {
      var parsed = new URL(String(url || ""));
      if (!isSuiteHost(parsed.hostname.toLowerCase())) return false;
      return /\/suite\/(docs|sheet|slides)(\/|$)/.test(parsed.pathname);
    } catch (error) {
      return false;
    }
  }

  function resolveBaseUrl(tabUrl, configuredServerUrl) {
    if (tabUrl && isSuiteUrl(tabUrl)) {
      try {
        return new URL(tabUrl).origin;
      } catch (error) {
        // fall through to the configured server
      }
    }
    return String(configuredServerUrl || "https://api.generalbots.com").replace(/\/+$/, "");
  }

  function endpointFor(app) {
    return Object.prototype.hasOwnProperty.call(ENDPOINTS, app) ? ENDPOINTS[app] : "";
  }

  function isOfficeApp(app) {
    return APPS.indexOf(app) >= 0;
  }

  function actionsFor(app) {
    return (APP_ACTIONS[app] || []).slice();
  }

  function actionAllowed(app, actionId) {
    var def = ACTION_DEFS[actionId];
    return Boolean(def && def.apps.indexOf(app) >= 0);
  }

  function cleanText(value) {
    return String(value == null ? "" : value)
      .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, " ")
      .trim();
  }

  function targetLanguage(options) {
    var language = cleanText(options && options.targetLanguage);
    return language || "English";
  }

  function buildHandshake() {
    return {
      type: "GB_BOTPLUGIN_READY",
      version: 1,
      apps: APPS.slice(),
      sources: ["docs", "sheets", "slides"],
      capabilities: [
        "selection-transform", "clipboard-copy", "clipboard-cut",
        "clipboard-paste", "shortcuts"
      ],
      shortcuts: [
        "copy", "cut", "paste", "selectAll", "undo", "redo", "save", "find"
      ]
    };
  }

  function sheetHasContent(context) {
    if (cleanText(context.text)) return true;
    var sheet = context.sheetSelection;
    if (!sheet || typeof sheet !== "object") return false;
    if (Array.isArray(sheet.cells) && sheet.cells.length) return true;
    if (cleanText(sheet.range)) return true;
    return Boolean(context.activeCell);
  }

  function slideHasContent(context) {
    return Boolean(cleanText(context.text) ||
      cleanText(context.slideTitle) || cleanText(context.slideContent));
  }

  function buildRequest(app, actionId, context, options) {
    if (!isOfficeApp(app)) return { ok: false, error: "unsupported_app" };
    if (!actionAllowed(app, actionId)) return { ok: false, error: "unsupported_action" };
    var ctx = context && typeof context === "object" ? context : {};
    var text = cleanText(ctx.text);
    if (text.length > MAX_TEXT) return { ok: false, error: "too_long" };
    var language = targetLanguage(options);
    var def = ACTION_DEFS[actionId];
    var prompt = def.prompt;
    if (def.needsLanguage) prompt = prompt + " Target language: " + language + ".";
    if (app === "docs") {
      if (!text) return { ok: false, error: "empty" };
      var docsPayload = {
        action: actionId === "translate" ? "translate" : actionId,
        command: actionId === "translate" ? "translate" : actionId,
        prompt: actionId === "translate" ? language : prompt,
        selected_text: text,
        text: text
      };
      if (cleanText(ctx.docId)) docsPayload.doc_id = cleanText(ctx.docId).slice(0, 200);
      return { ok: true, payload: docsPayload };
    }
    if (app === "sheets") {
      if (!sheetHasContent(ctx)) return { ok: false, error: "empty" };
      var sheetSelection = ctx.sheetSelection && typeof ctx.sheetSelection === "object"
        ? ctx.sheetSelection
        : { text: text };
      if (Array.isArray(sheetSelection.cells) && sheetSelection.cells.length > MAX_SHEET_CELLS) {
        sheetSelection = Object.assign({}, sheetSelection, {
          cells: sheetSelection.cells.slice(0, MAX_SHEET_CELLS),
          truncated: true
        });
      }
      var sheetPayload = {
        command: prompt,
        selection: sheetSelection
      };
      if (ctx.activeCell && typeof ctx.activeCell === "object") {
        sheetPayload.active_cell = ctx.activeCell;
      }
      if (cleanText(ctx.sheetId)) sheetPayload.sheet_id = cleanText(ctx.sheetId);
      return { ok: true, payload: sheetPayload };
    }
    if (!slideHasContent(ctx)) return { ok: false, error: "empty" };
    var slideContent = cleanText(ctx.slideContent) || text;
    if (slideContent.length > MAX_SLIDE_CHARS) slideContent = slideContent.slice(0, MAX_SLIDE_CHARS);
    var command = prompt;
    if (text && slideContent.indexOf(text) < 0) {
      command += "\nSelected text:\n" + text.slice(0, MAX_TEXT);
    }
    var slidesPayload = { command: command };
    if (Number.isInteger(ctx.slideIndex) && ctx.slideIndex >= 0) {
      slidesPayload.slide_index = ctx.slideIndex;
    }
    if (cleanText(ctx.presentationId)) {
      slidesPayload.presentation_id = cleanText(ctx.presentationId);
    }
    if (cleanText(ctx.slideTitle)) {
      slidesPayload.slide_title = cleanText(ctx.slideTitle).slice(0, 240);
    }
    if (slideContent) slidesPayload.slide_content = slideContent;
    return { ok: true, payload: slidesPayload };
  }

  function parseResponse(data) {
    if (!data || typeof data !== "object") {
      return { ok: false, error: "invalid_response" };
    }
    if (data.error) {
      var code = data.error === "ai_unavailable" ? "ai_unavailable" : "server_error";
      var out = { ok: false, error: code };
      if (typeof data.reason === "string") out.reason = data.reason;
      return out;
    }
    var value = null;
    var keys = ["response", "content", "result", "text"];
    for (var i = 0; i < keys.length; i += 1) {
      if (typeof data[keys[i]] === "string" && data[keys[i]].trim()) {
        value = data[keys[i]];
        break;
      }
    }
    if (!value) return { ok: false, error: "empty_response" };
    return { ok: true, text: value.trim() };
  }

  function sanitizeErrorMessage(message) {
    var text = String(message == null ? "" : message);
    text = text.replace(/Bearer\s+[A-Za-z0-9._~+/=-]+/gi, "Bearer [redacted]");
    text = text.replace(/\b(sk|pk|ghp|gho|ghs|nvapi|xox[baprs])[-_][A-Za-z0-9_-]{6,}/gi, "[redacted]");
    text = text.replace(/\b(authorization|token|password|secret|api[_-]?key)\s*[:=]\s*[^\s,;]+/gi,
      "$1=[redacted]");
    text = text.replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "[redacted-email]");
    return text.replace(/\s+/g, " ").trim().slice(0, 240);
  }

  function validateIncoming(message) {
    if (!message || typeof message !== "object") return "invalid_request";
    if (!isOfficeApp(message.app)) return "unsupported_app";
    if (!actionAllowed(message.app, message.actionId)) return "unsupported_action";
    var context = message.context;
    if (!context || typeof context !== "object") return "empty";
    if (typeof context.text === "string" && context.text.length > MAX_TEXT * 2) return "too_long";
    return "";
  }

  global.GBOffice = {
    APPS: APPS,
    ACTION_DEFS: ACTION_DEFS,
    APP_ACTIONS: APP_ACTIONS,
    ENDPOINTS: ENDPOINTS,
    MAX_TEXT: MAX_TEXT,
    MAX_SHEET_CELLS: MAX_SHEET_CELLS,
    MAX_SLIDE_CHARS: MAX_SLIDE_CHARS,
    detectApp: detectApp,
    isSuiteUrl: isSuiteUrl,
    resolveBaseUrl: resolveBaseUrl,
    endpointFor: endpointFor,
    isOfficeApp: isOfficeApp,
    actionsFor: actionsFor,
    actionAllowed: actionAllowed,
    actionDefinition: function (id) { return ACTION_DEFS[id] || null; },
    cleanText: cleanText,
    buildHandshake: buildHandshake,
    buildRequest: buildRequest,
    parseResponse: parseResponse,
    sanitizeErrorMessage: sanitizeErrorMessage,
    validateIncoming: validateIncoming
  };
})(globalThis);
