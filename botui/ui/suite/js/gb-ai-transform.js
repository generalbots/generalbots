/*
 * #4159 — gbAiTransform: the single client bus behind every field action.
 *
 * UI surfaces (field wizard, selection brush, slash commands, clipboard
 * bridge, context menu, ghosts) are thin adapters over this bus. It owns the
 * request shape and calls the catalog for action/semantic filtering, policy,
 * redaction and local fallbacks. Field text is data: it is never parsed as an
 * instruction, and model output is always sanitized to plain text / GFM.
 *
 * Endpoint: POST /api/ai/transform (the Docs /api/docs/ai route stays a thin
 * server-side alias). Non-streaming is the v1 default; onDelta is a flag.
 */
(function (window) {
  "use strict";

  var ENDPOINT = "/api/ai/transform";
  var MAX_INPUT = 8000;
  var state = { active: 0 };

  function catalog() { return window.GBAiCatalog; }

  function t(key, fallback, params) {
    var text = "";
    try {
      text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    text = text && text !== key ? text : fallback;
    if (params) {
      Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
    }
    return text;
  }

  function maxChars() { return MAX_INPUT; }

  function footer(info) {
    var data = info || {};
    if (data.status === "blocked" || data.blocked === true) return t("field-wizard-footer-blocked", "blocked by policy");
    if (data.policy === "local-only") {
      return t("field-wizard-footer-local", "local · {model}", { model: data.model || "local" });
    }
    var base = t("field-wizard-footer-provider", "{provider} · {model}", {
      provider: data.provider || "GB",
      model: data.model || "model",
    });
    if (data.redactions && data.redactions.length) {
      base += " · " + t("field-wizard-footer-redactions", "{count} redactions", { count: data.redactions.length });
    } else if (data.policy === "redacted") {
      base += " · " + t("field-wizard-footer-pii", "PII hidden");
    }
    return base;
  }

  function blocked(reason, extra) {
    var out = { status: "blocked", reason: reason, blocked: true };
    if (extra) Object.keys(extra).forEach(function (key) { out[key] = extra[key]; });
    return out;
  }

  function failed(code, extra) {
    var out = { status: "error", code: code };
    if (extra) Object.keys(extra).forEach(function (key) { out[key] = extra[key]; });
    return out;
  }

  function serverError(code) {
    var key = code === "network" ? "field-wizard-status-no-model" : "field-wizard-status-server";
    return t(key, code === "network" ? "No model reachable" : "The transform failed");
  }

  /*
   * transform() — one call, one result. Nothing is fetched when the field is
   * excluded, the semantic does not allow the action, the policy is local and
   * the action has no local implementation, or the text is empty.
   */
  function transform(options) {
    var opts = options || {};
    var cat = catalog();
    if (!cat) return Promise.resolve(failed("catalog-missing"));
    var el = opts.field && opts.field.element;
    var semantic = opts.semantics || cat.semanticsOf(el);
    var action = cat.actionById(opts.action);
    if (!action) return Promise.resolve(failed("unknown-action"));
    var allowed = (cat.SEMANTICS[semantic] || cat.SEMANTICS.unknown).indexOf(action.id) >= 0;
    if (semantic === "secret") return Promise.resolve(blocked("secret", { reasonKey: "field-wizard-status-semantics" }));
    if (semantic === "identifier") return Promise.resolve(blocked("identifier", { reasonKey: "field-wizard-status-semantics" }));
    if (cat.isExcluded(el)) return Promise.resolve(blocked("excluded", { reasonKey: "field-wizard-status-semantics" }));
    if (!allowed) return Promise.resolve(blocked("semantics", { reasonKey: "field-wizard-status-semantics" }));
    if (action.id === "format" && ["currency", "date", "number"].indexOf(semantic) < 0) {
      return Promise.resolve(blocked("semantics", { reasonKey: "field-wizard-status-semantics" }));
    }
    var text = String(opts.text == null ? "" : opts.text);
    var tools = window.GBAiTools;
    var bounds = opts.scope && opts.scope.kind ? { kind: opts.scope.kind, start: opts.scope.start, end: opts.scope.end } : (function () {
      var info = tools ? tools.scope(text, opts.start, opts.end) : null;
      return info ? { kind: info.kind, start: info.start, end: info.end } : { kind: "field", start: 0, end: text.length };
    })();
    var payloadText = bounds.kind === "selection" ? text.slice(bounds.start, bounds.end) : text;
    if (!payloadText.trim()) return Promise.resolve(blocked("empty", { reasonKey: "field-wizard-empty" }));
    if (payloadText.length > MAX_INPUT) {
      return Promise.resolve(blocked("too-long", { count: payloadText.length, max: MAX_INPUT, reasonKey: "field-wizard-too-long" }));
    }
    var policy = cat.resolvePolicy(el, opts);
    var locale = opts.locale || (el && (el.lang || (el.ownerDocument && el.ownerDocument.documentElement && el.ownerDocument.documentElement.lang))) || "en";
    var params = opts.params || {};
    if (policy.scope === "local-only") {
      var localOnly = cat.localTransform(action.id, payloadText, {
        semantics: semantic, locale: locale, target: params.target, tone: params.tone,
      });
      if (localOnly == null) {
        return Promise.resolve(blocked("policy", {
          policy: policy.scope, reasonKey: "field-wizard-status-policy",
          statusText: t("field-wizard-status-policy", "Policy blocks cloud"),
        }));
      }
      return Promise.resolve({
        status: "ok", text: cat.sanitize(localOnly), model: "local", provider: "local",
        usage: null, redactions: [], policy: policy.scope, local: true,
      });
    }
    var outgoing = payloadText;
    var redactions = [];
    if (policy.scope === "redacted") {
      var masked = cat.redact(payloadText);
      outgoing = masked.text;
      redactions = masked.redactions;
    }
    var payload = {
      app: (opts.field && opts.field.app) || "suite",
      action: action.id,
      instruction: params.instruction || "",
      target_lang: params.target || "",
      tone: params.tone || "",
      format: "text",
      text: outgoing,
      scope: bounds.kind,
      field_kind: semantic,
      semantics: semantic,
      locale: locale,
      policy: policy.scope,
    };
    var fetchFn = opts.fetch || window.fetch;
    if (typeof fetchFn !== "function") {
      var fallback = cat.localTransform(action.id, payloadText, { semantics: semantic, locale: locale });
      if (fallback != null) {
        return Promise.resolve({
          status: "ok", text: cat.sanitize(fallback), model: "local", provider: "local",
          usage: null, redactions: redactions, policy: policy.scope, local: true,
        });
      }
      return Promise.resolve(failed("network", { message: serverError("network") }));
    }
    if (opts.signal && opts.signal.aborted) return Promise.resolve(failed("aborted"));
    state.active += 1;
    return Promise.resolve(fetchFn(ENDPOINT, {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json", "X-GB-AI-Policy": policy.scope },
      body: JSON.stringify(payload),
      signal: opts.signal,
    })).then(function (response) {
      if (response && response.ok === false) {
        var status = Number(response.status || 0);
        var code = status === 429 ? "rate-limit" : (status >= 500 || status === 0 ? "network" : "server");
        throw new Error(code);
      }
      return response && typeof response.json === "function" ? response.json() : response;
    }).then(function (body) {
      state.active = Math.max(0, state.active - 1);
      var data = body || {};
      var out = {
        status: "ok",
        text: cat.sanitize(data.text != null ? data.text : data.result),
        model: data.model || "model",
        provider: data.provider || "GB",
        usage: data.usage || null,
        redactions: Array.isArray(data.redactions) ? data.redactions : redactions,
        policy: data.policy || policy.scope,
        local: false,
      };
      if (typeof opts.onDelta === "function" && out.text) opts.onDelta(out.text);
      return out;
    }, function (error) {
      state.active = Math.max(0, state.active - 1);
      var code = error && error.message === "aborted" ? "aborted" : "network";
      if (opts.signal && opts.signal.aborted) code = "aborted";
      var fallback = cat.localTransform(action.id, payloadText, { semantics: semantic, locale: locale });
      if (fallback != null && code !== "aborted") {
        return {
          status: "ok", text: cat.sanitize(fallback), model: "local", provider: "local",
          usage: null, redactions: redactions, policy: policy.scope, local: true, degraded: true,
        };
      }
      return failed(code, { message: serverError(code) });
    });
  }

  function isBusy() { return state.active > 0; }

  window.GB = window.GB || {};
  window.GB.ai = window.GB.ai || {};
  window.GB.ai.ENDPOINT = ENDPOINT;
  window.GB.ai.ACTIONS = (catalog() || {}).ACTIONS || [];
  window.GB.ai.SEMANTICS = (catalog() || {}).SEMANTICS || {};
  window.GB.ai.actionsFor = function (el) { return catalog() ? catalog().actionsFor(el) : []; };
  window.GB.ai.allowedActions = function (semantic) { return catalog() ? catalog().allowedActions(semantic) : []; };
  window.GB.ai.semanticsOf = function (el) { return catalog() ? catalog().semanticsOf(el) : "prose"; };
  window.GB.ai.isExcluded = function (el) { return catalog() ? catalog().isExcluded(el) : false; };
  window.GB.ai.resolvePolicy = function (el, options) { return catalog() ? catalog().resolvePolicy(el, options) : { scope: "redacted" }; };
  window.GB.ai.redact = function (text) { return catalog() ? catalog().redact(text) : { text: String(text || ""), redactions: [] }; };
  window.GB.ai.sanitize = function (text) { return catalog() ? catalog().sanitize(text) : String(text || ""); };
  window.GB.ai.localTransform = function (action, text, params) { return catalog() ? catalog().localTransform(action, text, params) : null; };
  window.GB.ai.localSupports = function (action, semantic) { return catalog() ? catalog().localSupports(action, semantic) : false; };
  window.GB.ai.transform = transform;
  window.GB.ai.footer = footer;
  window.GB.ai.isBusy = isBusy;
  window.GB.ai.maxChars = maxChars;
})(window);
