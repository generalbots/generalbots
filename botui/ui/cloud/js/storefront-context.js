/*
 * #4227 — Storefront seller/offer context helper for the cloud and login UI.
 *
 * This module is intentionally side-effect free at load time: pages can load
 * it from the login/cloud bundle, and the offline regression can require() it
 * directly in Node. It validates public handles and handoff paths, maps the
 * server's typed selection errors to accessible UI actions, and serializes
 * seller switches so a late response from an earlier seller can never replace
 * the current selection.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBStorefrontContext = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var HANDLE_RE = /^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$/;
  var LOCALE_RE = /^[a-z0-9_-]{1,16}$/;
  var PUBLIC_QUERY_KEYS = [
    "provider", "offer", "plan", "template", "locale", "embedded",
    "authRequestID", "authRequest"
  ];
  var APPROVED_PATHS = [
    "/signup", "/login", "/cloud/signup", "/cloud/login",
    "/cloud/store", "/cloud/offers", "/cloud/plans", "/store"
  ];
  var ERROR_ACTIONS = {
    missing_context: "restart_selection",
    invalid_context: "restart_selection",
    expired_context: "restart_selection",
    flow_mismatch: "restart_selection",
    provider_conflict: "correct_provider",
    provider_unavailable: "choose_provider",
    offer_unavailable: "choose_another_offer",
    offer_revision_stale: "review_offer",
    selection_mismatch: "review_selection",
    choice_required: "choose_provider",
    invalid_input: "review_form",
    unsupported_origin: "stay_on_login",
    handoff_rejected: "stay_on_login",
    network_error: "retry",
    internal_error: "retry",
    unknown_error: "retry"
  };

  function makeError(code, message, extra) {
    var error = new Error(message || "Storefront selection error");
    error.code = code || "invalid_input";
    if (extra && typeof extra === "object") {
      Object.keys(extra).forEach(function (key) {
        error[key] = extra[key];
      });
    }
    return error;
  }

  function normalizeHandle(raw) {
    if (raw === null || raw === undefined) return null;
    var value = String(raw).trim().toLowerCase();
    if (!value || value.length > 120 || !HANDLE_RE.test(value)) return null;
    return value;
  }

  function normalizeLocale(raw) {
    if (raw === null || raw === undefined || String(raw).trim() === "") return "en";
    var value = String(raw).trim().toLowerCase();
    if (!LOCALE_RE.test(value)) return null;
    return value;
  }

  function parseSelectionFromQuery(search) {
    var params;
    try {
      if (!search) return { provider: null, offer: null, locale: "en" };
      if (typeof search === "string") {
        var query = search.charAt(0) === "?" ? search.slice(1) : search;
        if (query.indexOf("?") !== -1) query = query.slice(query.indexOf("?") + 1);
        params = new URLSearchParams(query);
      } else if (typeof URLSearchParams !== "undefined" && search instanceof URLSearchParams) {
        params = search;
      } else if (typeof search === "object") {
        params = new URLSearchParams();
        Object.keys(search).forEach(function (key) {
          if (search[key] !== null && search[key] !== undefined) {
            params.append(key, String(search[key]));
          }
        });
      } else {
        return { provider: null, offer: null, locale: "en" };
      }
    } catch (_error) {
      return { provider: null, offer: null, locale: "en" };
    }
    // Only public seller/offer handles and locale survive. Email, token,
    // password, price, promotion and redirect parameters are ignored here so
    // marketing links can never inject identity or auth state into the page.
    return {
      provider: normalizeHandle(params.get("provider")),
      offer: normalizeHandle(params.get("offer")),
      locale: normalizeLocale(params.get("locale")) || "en"
    };
  }

  function normalizeOrigin(raw) {
    var parsed;
    try {
      parsed = new URL(String(raw || "").trim());
    } catch (_error) {
      throw makeError("unsupported_origin", "The origin is not a valid URL origin.");
    }
    if (parsed.username || parsed.password) {
      throw makeError("unsupported_origin", "Origins cannot include user info.");
    }
    if (parsed.search || parsed.hash) {
      throw makeError("unsupported_origin", "Origins cannot include a query or fragment.");
    }
    if (parsed.pathname && parsed.pathname !== "/") {
      throw makeError("unsupported_origin", "Origins cannot include a path.");
    }
    var localHost = parsed.hostname === "localhost" ||
      parsed.hostname === "127.0.0.1" ||
      parsed.hostname === "[::1]" ||
      parsed.hostname === "::1";
    if (parsed.protocol !== "https:" && !(parsed.protocol === "http:" && localHost)) {
      throw makeError("unsupported_origin", "Only HTTPS origins are accepted (HTTP is limited to local development).");
    }
    return parsed.origin;
  }

  function validatePublicQueryValue(key, value) {
    if (typeof value !== "string" || !value || value.length > 512) return false;
    if (/[\u0000-\u001f\u007f-\u009f\\@]/.test(value)) return false;
    if (key === "provider" || key === "offer" || key === "plan" || key === "locale") {
      return value.length <= 80 && /^[a-z0-9._-]+$/i.test(value);
    }
    if (key === "template" || key === "authRequestID" || key === "authRequest") {
      return value.length <= 160 && /^[a-z0-9._/-]+$/i.test(value);
    }
    if (key === "embedded") return value === "1" || value === "true";
    return false;
  }

  function sanitizeReturnPath(raw) {
    if (typeof raw !== "string") return null;
    var value = raw.trim();
    if (!value || value.length > 512) return null;
    if (value.charAt(0) !== "/" || value.indexOf("//") === 0) return null;
    if (/[\u0000-\u0020\u007f-\u009f\\#]/.test(value) || /\s/.test(value)) return null;
    var queryIndex = value.indexOf("?");
    var path = queryIndex === -1 ? value : value.slice(0, queryIndex);
    var rawQuery = queryIndex === -1 ? "" : value.slice(queryIndex + 1);
    if (path.indexOf("..") !== -1 || path.indexOf("//") !== -1) return null;
    if (path.indexOf("%") !== -1) return null;
    var allowed = APPROVED_PATHS.some(function (base) {
      return path === base || path.indexOf(base + "/") === 0;
    });
    if (!allowed) return null;
    var output = new URLSearchParams();
    var seen = {};
    if (rawQuery) {
      var input = new URLSearchParams(rawQuery);
      input.forEach(function (paramValue, key) {
        if (PUBLIC_QUERY_KEYS.indexOf(key) === -1) return;
        if (Object.prototype.hasOwnProperty.call(seen, key)) return;
        if (!validatePublicQueryValue(key, paramValue)) return;
        seen[key] = true;
        output.append(key, paramValue);
      });
    }
    var query = output.toString();
    return query ? path + "?" + query : path;
  }

  function buildSignupLink(loginOrigin, selection) {
    var origin = normalizeOrigin(loginOrigin);
    var data = selection || {};
    var provider = normalizeHandle(data.provider);
    if (!provider) {
      throw makeError("invalid_input", "A valid public seller handle is required.");
    }
    var url = new URL("/signup", origin);
    url.searchParams.set("provider", provider);
    if (data.offer !== null && data.offer !== undefined && String(data.offer).trim() !== "") {
      var offer = normalizeHandle(data.offer);
      if (!offer) {
        throw makeError("invalid_input", "A valid public offer handle is required.");
      }
      url.searchParams.set("offer", offer);
    }
    if (data.locale !== null && data.locale !== undefined && String(data.locale).trim() !== "") {
      var locale = normalizeLocale(data.locale);
      if (!locale) {
        throw makeError("invalid_input", "The locale is invalid.");
      }
      url.searchParams.set("locale", locale);
    }
    return url.toString();
  }

  function buildHandoffUrl(currentOrigin, loginOrigin, requestedPath) {
    var current = normalizeOrigin(currentOrigin);
    var login = normalizeOrigin(loginOrigin);
    var safePath = sanitizeReturnPath(requestedPath);
    if (!safePath) {
      throw makeError("handoff_rejected", "Only approved relative signup or login destinations can be used.");
    }
    var sameOrigin = current === login;
    return {
      url: login + safePath,
      sameOrigin: sameOrigin,
      relationship: sameOrigin ? "same_origin" : "trusted_login_origin"
    };
  }

  function describeSelectionError(raw) {
    var source = raw && typeof raw === "object" ? raw : {};
    var code = source.error || source.code || "unknown_error";
    if (typeof code !== "string" || !Object.prototype.hasOwnProperty.call(ERROR_ACTIONS, code)) {
      code = "unknown_error";
    }
    return {
      code: code,
      action: ERROR_ACTIONS[code],
      message: source.message ? String(source.message) : "The selection could not be completed.",
      providerHandle: source.provider_handle || null,
      requestedProviderHandle: source.requested_provider_handle || null,
      offerHandle: source.offer_handle || null,
      currentRevision: source.current_revision === undefined ? null : source.current_revision,
      chooseAnotherOffer: Boolean(source.choose_another_offer) || code === "offer_unavailable",
      correctionRequired: Boolean(source.correction_required) || code === "provider_conflict",
      requiresReview: Boolean(source.requires_review) || code === "provider_conflict" || code === "offer_revision_stale" || code === "selection_mismatch",
      recoverable: code !== "internal_error"
    };
  }

  function emptyState() {
    return {
      provider: null,
      offer: null,
      offerRevision: null,
      locale: "en",
      term: "monthly",
      currency: "",
      priceBasis: "",
      approvedDestination: null,
      promotion: null,
      requiresReview: false,
      loading: false,
      error: null,
      generation: 0,
      staleIgnored: 0
    };
  }

  function createSelectionController(options) {
    var opts = options || {};
    var fetchImpl = opts.fetch || (typeof fetch === "function" ? fetch.bind(globalThis) : null);
    var endpoints = Object.assign({
      context: "/api/cloud/storefront/context",
      clear: "/api/cloud/storefront/context/clear"
    }, opts.endpoints || {});
    var state = emptyState();
    var onState = typeof opts.onState === "function" ? opts.onState : null;

    function notify() {
      if (onState) {
        try { onState(snapshot()); } catch (_error) { /* observer errors must not break selection */ }
      }
    }

    function snapshot() {
      return Object.assign({}, state, {
        error: state.error ? Object.assign({}, state.error) : null
      });
    }

    function clearSellerScopedState() {
      state.offer = null;
      state.offerRevision = null;
      state.currency = "";
      state.priceBasis = "";
      state.promotion = null;
      state.approvedDestination = null;
    }

    function applySelection(selection, body, providerChanged) {
      var sel = selection || {};
      state.provider = normalizeHandle(sel.provider_handle) || state.provider;
      state.offer = normalizeHandle(sel.offer_handle);
      state.offerRevision = sel.offer_revision === undefined ? null : sel.offer_revision;
      state.locale = normalizeLocale(sel.locale) || state.locale || "en";
      state.term = (sel.term === "monthly" || sel.term === "yearly" || sel.term === "one_time")
        ? sel.term
        : (state.term || "monthly");
      state.currency = typeof sel.currency === "string" && /^[A-Za-z]{3}$/.test(sel.currency)
        ? sel.currency.toUpperCase()
        : "";
      state.priceBasis = typeof sel.price_basis === "string" && sel.price_basis.length <= 64
        ? sel.price_basis
        : "";
      state.approvedDestination = typeof sel.approved_destination === "string"
        ? sanitizeReturnPath(sel.approved_destination)
        : null;
      if (body && body.transition && body.transition.cleared_promotion) {
        state.promotion = null;
      }
      if (providerChanged) {
        state.promotion = null;
      }
      var transitionReview = Boolean(body && body.transition && body.transition.requires_review);
      state.requiresReview = Boolean(sel.requires_review) || transitionReview || providerChanged;
      state.error = null;
      state.loading = false;
    }

    function applyError(raw, providerChanged) {
      var described = describeSelectionError(raw);
      state.error = described;
      state.loading = false;
      if (described.action === "restart_selection") {
        clearSellerScopedState();
        state.requiresReview = true;
      } else if (described.action === "correct_provider") {
        clearSellerScopedState();
        state.requiresReview = true;
      } else if (described.action === "choose_provider") {
        clearSellerScopedState();
        state.provider = null;
        state.requiresReview = true;
      } else if (described.chooseAnotherOffer) {
        // Preserve the chosen seller; only the unavailable offer/price is
        // cleared so the person can pick another offer from the same hoster.
        state.offer = null;
        state.offerRevision = null;
        state.currency = "";
        state.priceBasis = "";
        state.promotion = null;
        state.approvedDestination = null;
        state.requiresReview = true;
      } else if (described.requiresReview || providerChanged) {
        state.requiresReview = true;
      }
      return described;
    }

    function select(provider, offer, callOptions) {
      var call = callOptions || {};
      var nextProvider = normalizeHandle(provider);
      var generation = state.generation + 1;
      state.generation = generation;
      if (!nextProvider) {
        var invalid = describeSelectionError({
          error: "invalid_input",
          message: "A valid public seller handle is required."
        });
        state.loading = false;
        state.error = invalid;
        notify();
        return Promise.resolve({ ignored: false, requestId: generation, error: invalid });
      }
      var nextOffer = null;
      if (offer !== null && offer !== undefined && String(offer).trim() !== "") {
        nextOffer = normalizeHandle(offer);
        if (!nextOffer) {
          var invalidOffer = describeSelectionError({
            error: "invalid_input",
            message: "A valid public offer handle is required."
          });
          state.loading = false;
          state.error = invalidOffer;
          notify();
          return Promise.resolve({ ignored: false, requestId: generation, error: invalidOffer });
        }
      }
      var providerChanged = Boolean(state.provider && state.provider !== nextProvider);
      if (providerChanged) {
        // A seller switch clears price, promotion and offer together before the
        // network call; nothing from the previous seller can leak into the new
        // panel while it loads.
        clearSellerScopedState();
        state.requiresReview = true;
        state.promotion = null;
      }
      state.provider = nextProvider;
      state.loading = true;
      state.error = null;
      notify();

      if (!fetchImpl) {
        var noFetch = applyError({ error: "network_error", message: "Fetch is unavailable." }, providerChanged);
        notify();
        return Promise.resolve({ ignored: false, requestId: generation, error: noFetch });
      }

      var payload = {
        provider: nextProvider,
        offer: nextOffer,
        locale: call.locale || state.locale || "en",
        term: call.term || state.term || "monthly"
      };
      if (call.returnTo) payload.return_to = call.returnTo;

      var fetchPromise;
      try {
        fetchPromise = Promise.resolve(fetchImpl(endpoints.context, {
          method: "POST",
          credentials: "same-origin",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        }));
      } catch (error) {
        var thrown = applyError({
          error: "network_error",
          message: error && error.message ? error.message : "Network request failed."
        }, providerChanged);
        notify();
        return Promise.resolve({ ignored: false, requestId: generation, error: thrown });
      }
      return fetchPromise
        .then(function (response) {
          return response.json().catch(function () { return {}; }).then(function (body) {
            return { response: response, body: body };
          });
        })
        .then(function (result) {
          if (generation !== state.generation) {
            state.staleIgnored += 1;
            notify();
            return { ignored: true, requestId: generation, generation: state.generation };
          }
          if (!result.response.ok) {
            var described = applyError(result.body || {}, providerChanged);
            notify();
            return {
              ignored: false,
              requestId: generation,
              status: result.response.status,
              error: described
            };
          }
          var body = result.body || {};
          var selection = body.selection || body;
          var returnedProvider = normalizeHandle(selection.provider_handle);
          var returnedOfferRaw = selection.offer_handle;
          var returnedOffer = normalizeHandle(returnedOfferRaw);
          var invalidOffer = returnedOfferRaw !== null &&
            returnedOfferRaw !== undefined &&
            String(returnedOfferRaw) !== "" &&
            !returnedOffer;
          if (invalidOffer || !returnedProvider || returnedProvider !== nextProvider || returnedOffer !== nextOffer) {
            clearSellerScopedState();
            var mismatch = applyError({
              error: "selection_mismatch",
              message: "The storefront selection did not match the selected seller and offer.",
              provider_handle: returnedProvider || state.provider,
              requested_provider_handle: nextProvider,
              requires_review: true
            }, true);
            notify();
            return {
              ignored: false,
              requestId: generation,
              status: result.response.status,
              error: mismatch
            };
          }
          applySelection(selection, body, providerChanged);
          notify();
          return {
            ignored: false,
            requestId: generation,
            status: result.response.status,
            selection: {
              provider_handle: state.provider,
              offer_handle: state.offer,
              offer_revision: state.offerRevision,
              locale: state.locale,
              term: state.term,
              currency: state.currency,
              price_basis: state.priceBasis,
              approved_destination: state.approvedDestination,
              requires_review: state.requiresReview
            }
          };
        })
        .catch(function (error) {
          if (generation !== state.generation) {
            state.staleIgnored += 1;
            notify();
            return { ignored: true, requestId: generation, generation: state.generation };
          }
          var described = applyError({
            error: "network_error",
            message: error && error.message ? error.message : "Network request failed."
          }, providerChanged);
          notify();
          return { ignored: false, requestId: generation, error: described };
        });
    }

    function clear() {
      state.generation += 1;
      state.loading = false;
      state.provider = null;
      state.offer = null;
      state.offerRevision = null;
      state.currency = "";
      state.priceBasis = "";
      state.promotion = null;
      state.approvedDestination = null;
      state.requiresReview = false;
      state.error = null;
      notify();
      if (!fetchImpl) return Promise.resolve({ status: "cleared" });
      return Promise.resolve()
        .then(function () {
          return fetchImpl(endpoints.clear, {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json" },
            body: "{}"
          });
        })
        .then(function (response) {
          return response.json().catch(function () { return {}; });
        })
        .then(function (body) {
          return { status: "cleared", body: body };
        })
        .catch(function () {
          // Local state is already cleared; the server cookie will expire on
          // its own if the network is unavailable.
          return { status: "cleared", offline: true };
        });
    }

    function acknowledgeReview() {
      state.requiresReview = false;
      notify();
    }

    function invalidate() {
      state.generation += 1;
      state.loading = false;
      notify();
    }

    return {
      select: select,
      clear: clear,
      acknowledgeReview: acknowledgeReview,
      invalidate: invalidate,
      state: snapshot
    };
  }

  return {
    APPROVED_PATHS: APPROVED_PATHS,
    PUBLIC_QUERY_KEYS: PUBLIC_QUERY_KEYS,
    ERROR_ACTIONS: ERROR_ACTIONS,
    normalizeHandle: normalizeHandle,
    normalizeLocale: normalizeLocale,
    normalizeOrigin: normalizeOrigin,
    parseSelectionFromQuery: parseSelectionFromQuery,
    sanitizeReturnPath: sanitizeReturnPath,
    buildSignupLink: buildSignupLink,
    buildHandoffUrl: buildHandoffUrl,
    describeSelectionError: describeSelectionError,
    createSelectionController: createSelectionController
  };
});
