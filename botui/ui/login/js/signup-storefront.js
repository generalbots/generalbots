/*
 * #4227 — Login signup seller directory and published offer picker.
 *
 * Loads the public storefront catalogue from the mounted storefront API,
 * renders explicit seller/offer choices inside the signup offer step and
 * persists the browser-bound selection. A partner link resolves only the
 * named seller; an unavailable offer never silently switches sellers.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSignupStorefront = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var ENDPOINTS = {
    providers: "/api/cloud/storefront/providers",
    offers: "/api/cloud/storefront/offers",
    context: "/api/cloud/storefront/context",
    clear: "/api/cloud/storefront/context/clear"
  };

  function normalizeHandle(raw) {
    if (raw === null || raw === undefined) return null;
    var value = String(raw).trim().toLowerCase();
    if (!value || value.length > 120 || !/^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$/.test(value)) return null;
    return value;
  }

  function normalizeLocale(raw) {
    var value = String(raw == null ? "" : raw).trim().toLowerCase();
    if (!value || !/^[a-z0-9_-]{1,16}$/.test(value)) return "en";
    return value;
  }

  function formatPrice(offer) {
    var cents = Number(offer && offer.price_cents);
    if (!isFinite(cents) || cents < 0) cents = 0;
    var currency = String((offer && offer.currency) || "").trim().toUpperCase();
    var digits;
    if (/^(BIF|CLP|DJF|GNF|ISK|JPY|KMF|KRW|PYG|RWF|UGX|UYI|VND|VUV|XAF|XOF|XPF)$/.test(currency)) digits = 0;
    else if (/^(BHD|IQD|JOD|KWD|LYD|OMR|TND)$/.test(currency)) digits = 3;
    else if (/^(AED|ARS|AUD|BGN|BRL|CAD|CHF|CNY|COP|CZK|DKK|EGP|EUR|GBP|HKD|HUF|IDR|ILS|INR|KES|MXN|MYR|NGN|NOK|NZD|PEN|PHP|PKR|PLN|QAR|RON|SAR|SEK|SGD|THB|TRY|TWD|USD|ZAR)$/.test(currency)) digits = 2;
    if (digits === undefined) return "—";
    var amount = (cents / Math.pow(10, digits)).toFixed(digits);
    var period = String((offer && offer.billing_period) || "monthly");
    return (currency ? currency + " " : "") + amount + "/" + period;
  }

  function offerId(providerHandle, offerHandle) {
    return String(providerHandle || "") + ":" + String(offerHandle || "");
  }

  function publicOfferToChoice(provider, offer) {
    if (!provider || !offer) return null;
    var providerHandle = normalizeHandle(offer.provider_handle || provider.handle);
    var offerHandle = normalizeHandle(offer.offer_handle);
    if (!providerHandle || !offerHandle) return null;
    if (providerHandle !== normalizeHandle(provider.handle)) return null;
    return {
      id: offerId(providerHandle, offerHandle),
      provider: providerHandle,
      seller: String(provider.trading_name || provider.handle || providerHandle),
      offer: offerHandle,
      name: String(offer.display_name || offerHandle),
      price: formatPrice(offer),
      priceCents: Number(offer.price_cents || 0),
      currency: String(offer.currency || "").toUpperCase(),
      billingPeriod: String(offer.billing_period || "monthly"),
      revision: offer.revision === undefined ? null : offer.revision,
      termsUrl: String(provider.seller_terms_url || ""),
      supportChannel: String(provider.support_channel || "")
    };
  }

  function buildProvidersUrl(locale) {
    return ENDPOINTS.providers + "?locale=" + encodeURIComponent(normalizeLocale(locale));
  }

  function buildOffersUrl(provider, offer, locale) {
    var handle = normalizeHandle(provider);
    if (!handle) return null;
    var url = ENDPOINTS.offers + "?provider=" + encodeURIComponent(handle) +
      "&locale=" + encodeURIComponent(normalizeLocale(locale));
    var offerHandle = normalizeHandle(offer);
    if (offerHandle) url += "&offer=" + encodeURIComponent(offerHandle);
    return url;
  }

  function selectionQuery(currentSearch, selection) {
    var params = new URLSearchParams(String(currentSearch || ""));
    var provider = normalizeHandle(selection && selection.provider);
    var offer = normalizeHandle(selection && selection.offer);
    if (provider) params.set("provider", provider);
    else params.delete("provider");
    if (offer) params.set("offer", offer);
    else params.delete("offer");
    var locale = normalizeLocale(selection && selection.locale);
    if (selection && selection.locale) params.set("locale", locale);
    var value = params.toString();
    return value ? "?" + value : "";
  }

  function fetchJson(fetcher, url) {
    return Promise.resolve(fetcher(url, {
      method: "GET",
      credentials: "same-origin",
      headers: { "Accept": "application/json" }
    })).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        if (text) {
          try { data = JSON.parse(text); } catch (_) { data = { message: text }; }
        }
        if (!response.ok) {
          var error = new Error(String(data.message || data.error || ("HTTP " + response.status)));
          error.code = data.error || "request_failed";
          error.status = response.status;
          error.data = data;
          throw error;
        }
        return data;
      });
    });
  }

  function setText(doc, node, text) {
    if (!node) return;
    node.textContent = text == null ? "" : String(text);
  }

  function clearChildren(doc, node) {
    if (!node) return;
    while (node.firstChild) node.removeChild(node.firstChild);
  }

  function make(doc, tag, className, text) {
    var el = doc.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined && text !== null) el.textContent = String(text);
    return el;
  }

  function updateQuery(win, selection) {
    try {
      if (!win || !win.location || !win.history || typeof win.history.replaceState !== "function") return;
      var search = selectionQuery(win.location.search || "", selection);
      var target = win.location.pathname + search + (win.location.hash || "");
      win.history.replaceState(null, "", target);
    } catch (_) { /* URL sync is best-effort; hidden state still carries selection */ }
  }

  function initSignupStorefront(doc, win, options) {
    win = win || (typeof window !== "undefined" ? window : {});
    options = options || {};
    if (!doc || typeof doc.getElementById !== "function") return Promise.resolve(null);
    var mount = doc.getElementById("signup-storefront");
    var sellerSelect = doc.getElementById("signup-seller");
    var offerBox = doc.getElementById("signup-storefront-offers");
    var statusNode = doc.getElementById("signup-storefront-status");
    if (!mount || !sellerSelect || !offerBox) return Promise.resolve(null);
    var fetcher = options.fetch || (win && typeof win.fetch === "function" ? win.fetch.bind(win) : null);
    if (!fetcher) return Promise.resolve(null);

    var params = new URLSearchParams(String(win.location && win.location.search || ""));
    var rawProvider = String(params.get("provider") || "").trim();
    var rawOffer = String(params.get("offer") || "").trim();
    var state = {
      providers: [],
      offers: [],
      requestedProvider: normalizeHandle(rawProvider),
      hasProviderParam: rawProvider !== "",
      hasOfferParam: rawOffer !== "",
      provider: normalizeHandle(rawProvider),
      offer: normalizeHandle(rawOffer),
      locale: normalizeLocale(params.get("locale") || "en"),
      requestId: 0
    };
    var controller = win && win.GBStorefrontContext && typeof win.GBStorefrontContext.createSelectionController === "function"
      ? win.GBStorefrontContext.createSelectionController({
        fetch: fetcher,
        endpoints: { context: ENDPOINTS.context, clear: ENDPOINTS.clear }
      })
      : null;

    function setStatus(message, isError) {
      setText(doc, statusNode, message);
      if (statusNode && statusNode.classList) statusNode.classList.toggle("is-error", !!isError);
    }

    function showMount() {
      mount.hidden = false;
      if (mount.removeAttribute) mount.removeAttribute("hidden");
      if (mount.setAttribute) mount.setAttribute("aria-hidden", "false");
    }

    function providerByHandle(handle) {
      for (var i = 0; i < state.providers.length; i += 1) {
        if (state.providers[i].handle === handle) return state.providers[i];
      }
      return null;
    }

    function rememberSelection(choice) {
      if (!choice) {
        if (win) win.GB_SIGNUP_SELECTION = null;
        return;
      }
      var selection = {
        provider: choice.provider,
        offer: choice.offer,
        seller: choice.seller,
        offerName: choice.name,
        price: choice.price,
        currency: choice.currency,
        amountMinor: choice.priceCents,
        billingPeriod: choice.billingPeriod,
        revision: choice.revision,
        locale: state.locale
      };
      if (win) win.GB_SIGNUP_SELECTION = selection;
      updateQuery(win, selection);
      var review = win && win.__gbSignupReview;
      if (review && typeof review.applyStorefrontSeller === "function") {
        review.applyStorefrontSeller({ provider: choice.provider, seller: choice.seller, offer: choice.offer, offerName: choice.name });
      }
    }

    function choose(providerHandle, offerHandle, offerData) {
      var provider = providerByHandle(providerHandle);
      if (!provider) return null;
      var rawOffer = offerData || state.offers.filter(function (item) {
        return normalizeHandle(item.offer_handle) === offerHandle;
      })[0];
      if (!rawOffer) return null;
      var choice = publicOfferToChoice(provider, rawOffer);
      if (!choice) return null;
      rememberSelection(choice);
      setStatus("Hosted by " + choice.seller + " · " + choice.name + " · " + choice.price, false);
      if (controller && typeof controller.select === "function") {
        var returnTo = win.GBStorefrontContext.sanitizeReturnPath(params.get("return_to"));
        controller.select(choice.provider, choice.offer, { locale: state.locale, returnTo: returnTo }).then(function (result) {
          if (result && result.error) {
            setStatus(String(result.error.message || "The selection could not be saved."), true);
          }
        }, function (error) {
          setStatus(String(error && error.message ? error.message : "The selection could not be saved."), true);
        });
      }
      return choice;
    }

    function renderOffers(provider, offers, requestedOffer) {
      clearChildren(doc, offerBox);
      state.offers = Array.isArray(offers) ? offers : [];
      if (!state.offers.length) {
        offerBox.appendChild(make(doc, "p", "form-help", "No published offers are available from this host right now."));
        rememberSelection(null);
        return;
      }
      var selected = normalizeHandle(requestedOffer);
      var matched = null;
      state.offers.forEach(function (rawOffer) {
        var choice = publicOfferToChoice(provider, rawOffer);
        if (!choice) return;
        var label = make(doc, "label", "signup-storefront-offer");
        var input = make(doc, "input", "signup-storefront-offer-input");
        input.setAttribute("type", "radio");
        input.setAttribute("name", "storefront_offer");
        input.setAttribute("value", choice.offer);
        input.setAttribute("data-provider", choice.provider);
        if (choice.offer === selected) {
          input.checked = true;
          input.setAttribute("checked", "");
          matched = choice;
        }
        input.addEventListener("change", function () {
          if (input.checked) choose(choice.provider, choice.offer, rawOffer);
        });
        label.appendChild(input);
        label.appendChild(make(doc, "span", "signup-storefront-offer-name", choice.name));
        label.appendChild(make(doc, "span", "signup-storefront-offer-price", choice.price));
        offerBox.appendChild(label);
      });
      if (matched) {
        choose(matched.provider, matched.offer, state.offers.filter(function (rawOffer) {
          return normalizeHandle(rawOffer.offer_handle) === matched.offer;
        })[0]);
      } else if (selected) {
        setStatus("That offer is no longer available from " + String(provider.trading_name || provider.handle) + ". Choose another offer.", true);
        rememberSelection(null);
      } else {
        rememberSelection(null);
        setStatus("Choose an offer from " + String(provider.trading_name || provider.handle) + ".", false);
      }
    }

    function loadOffers(providerHandle, requestedOffer, notice) {
      var provider = providerByHandle(providerHandle);
      var url = buildOffersUrl(providerHandle, requestedOffer, state.locale);
      if (!provider || !url) return Promise.resolve(null);
      var requestId = state.requestId + 1;
      state.requestId = requestId;
      setStatus("Loading published offers…", false);
      return fetchJson(fetcher, url).then(function (data) {
        if (requestId !== state.requestId) return null;
        if (data.provider && normalizeHandle(data.provider.handle) !== providerHandle) {
          setStatus("That seller is not available. Choose another seller.", true);
          return null;
        }
        renderOffers(provider, data.offers || [], requestedOffer);
        if (notice) setStatus(notice, true);
        return data;
      }, function (error) {
        if (requestId !== state.requestId) return null;
        // #4227 — an unknown, paused or retired offer must keep the chosen
        // seller and load that seller's current offers so the visitor can
        // choose another offer. Never fall back to a different seller.
        if (requestedOffer && error && (error.code === "offer_unavailable" || error.code === "offer_revision_stale")) {
          var message = String(error.message || "That offer is not available from this seller. Choose another offer.");
          return loadOffers(providerHandle, null, message);
        }
        clearChildren(doc, offerBox);
        rememberSelection(null);
        setStatus(String(error && error.message ? error.message : "The storefront is unavailable."), true);
        return null;
      });
    }

    function renderProviders(providers) {
      clearChildren(doc, sellerSelect);
      if (providers.length > 1) {
        var neutral = make(doc, "option", "", "Choose a host");
        neutral.setAttribute("value", "");
        sellerSelect.appendChild(neutral);
      }
      providers.forEach(function (provider) {
        var option = make(doc, "option", "", String(provider.trading_name || provider.handle));
        option.setAttribute("value", provider.handle);
        sellerSelect.appendChild(option);
      });
      if (state.provider && providerByHandle(state.provider)) {
        sellerSelect.value = state.provider;
      } else if (state.hasProviderParam) {
        // #4227 — a requested seller that is not public must not silently
        // resolve to another (even the only) public seller.
        state.provider = null;
        state.offer = null;
        sellerSelect.value = "";
        clearChildren(doc, offerBox);
        rememberSelection(null);
        setStatus("That seller is not available. Choose another seller.", true);
      } else if (providers.length === 1) {
        state.provider = providers[0].handle;
        sellerSelect.value = state.provider;
      } else {
        state.provider = null;
        sellerSelect.value = "";
      }
    }

    sellerSelect.addEventListener("change", function () {
      var next = normalizeHandle(sellerSelect.value);
      state.provider = next;
      state.offer = null;
      state.requestId += 1;
      if (!next) {
        clearChildren(doc, offerBox);
        rememberSelection(null);
        setStatus("Choose a host to see published offers.", false);
        return;
      }
      loadOffers(next, null);
    });

    return fetchJson(fetcher, buildProvidersUrl(state.locale)).then(function (data) {
      var providers = Array.isArray(data.providers) ? data.providers.filter(function (provider) {
        return provider && normalizeHandle(provider.handle);
      }) : [];
      if (!providers.length) return null;
      state.providers = providers;
      renderProviders(providers);
      showMount();
      if (state.provider) {
        var requested = state.provider === state.requestedProvider ? state.offer : null;
        return loadOffers(state.provider, requested);
      }
      if (!state.hasProviderParam) {
        clearChildren(doc, offerBox);
        setStatus("Choose a host to see published offers.", false);
      }
      return { providers: providers };
    }).catch(function (error) {
      setStatus(String(error && error.message ? error.message : "The seller directory is unavailable."), true);
      return null;
    });
  }

  function autoInit(doc, win) {
    if (!doc || !win) return;
    var run = function () { initSignupStorefront(doc, win); };
    if (doc.readyState === "loading" && typeof doc.addEventListener === "function") {
      doc.addEventListener("DOMContentLoaded", run);
    } else {
      run();
    }
  }

  if (typeof document !== "undefined" && typeof window !== "undefined") {
    autoInit(document, window);
  }

  return {
    ENDPOINTS: ENDPOINTS,
    normalizeHandle: normalizeHandle,
    normalizeLocale: normalizeLocale,
    formatPrice: formatPrice,
    publicOfferToChoice: publicOfferToChoice,
    buildProvidersUrl: buildProvidersUrl,
    buildOffersUrl: buildOffersUrl,
    selectionQuery: selectionQuery,
    initSignupStorefront: initSignupStorefront,
    autoInit: autoInit
  };
});
