(function () {
  "use strict";

  var Q = window.GBCloudQuote;
  var API_BASE = "/api/cloud";
  var state = {
    quote: null,
    previousQuote: null,
    pendingConsent: false,
    consentChecked: false,
    submitting: false,
    requestedOfferRevision: null
  };

  function t(key, fallback, params) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback, params)
      : fallback == null ? key : String(fallback);
  }

  function summaryEl() {
    return document.getElementById("order-summary");
  }

  function submitButton() {
    return (
      document.getElementById("checkout-submit") ||
      document.querySelector("#checkout-form button[type='submit']")
    );
  }

  function statusEl() {
    var el = document.getElementById("checkout-status");
    if (!el) {
      var summary = summaryEl();
      if (!summary) return null;
      el = document.createElement("p");
      el.id = "checkout-status";
      el.className = "order-review-state";
      el.setAttribute("role", "status");
      el.setAttribute("aria-live", "polite");
      summary.parentNode.insertBefore(el, summary.nextSibling);
    }
    return el;
  }

  function setStatus(message, kind) {
    var el = statusEl();
    if (!el) return;
    el.textContent = message || "";
    el.dataset.state = kind || "info";
    el.classList.toggle("order-review-error", kind === "error");
    el.classList.toggle("order-review-success", kind === "success");
  }

  function csrfToken() {
    if (window.GBSecurity && typeof window.GBSecurity.csrfToken === "function") {
      var live = window.GBSecurity.csrfToken();
      if (live) return live;
    }
    try {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (_) {
      return "";
    }
  }

  function authHeaders(extra, method) {
    var headers = Object.assign({ Accept: "application/json" }, extra || {});
    var verb = String(method || "GET").toUpperCase();
    var token = "";
    try {
      token = typeof window.getToken === "function" ? window.getToken() : "";
    } catch (_) {
      token = "";
    }
    if (token) headers.Authorization = "Bearer " + token;
    if (verb !== "GET" && verb !== "HEAD" && verb !== "OPTIONS") {
      var csrf = csrfToken();
      if (csrf) headers["X-CSRF-Token"] = csrf;
    }
    return headers;
  }

  async function requestJson(path, options) {
    var opts = Object.assign({ credentials: "same-origin" }, options || {});
    opts.headers = authHeaders(opts.headers, opts.method || "GET");
    var res = await fetch(API_BASE + path, opts);
    var data = null;
    var text = "";
    try {
      text = await res.text();
      data = text ? JSON.parse(text) : {};
    } catch (_) {
      data = { message: text };
    }
    return { ok: res.ok, status: res.status, data: data };
  }

  function renderQuote() {
    var quote = state.quote;
    var summary = summaryEl();
    var btn = submitButton();
    if (!quote || !summary || !Q) return;

    summary.innerHTML = Q.renderReviewHtml(quote, {
      t: t,
      externalStatus: true,
      requiresConsent: state.pendingConsent,
      consentChecked: state.consentChecked
    });

    var consent = document.getElementById("quote-consent");
    if (consent) {
      consent.addEventListener("change", function () {
        state.consentChecked = !!consent.checked;
        updateButton();
        if (state.consentChecked) {
          setStatus(t("cloud-review-ready", "Review the server-calculated order before payment."), "info");
        } else if (state.pendingConsent) {
          setStatus(
            t("cloud-review-consent-required", "Review and accept the updated quote before paying."),
            "error"
          );
        }
      });
    }
    updateButton();
  }

  function quoteExpired(quote) {
    if (!quote || !quote.valid_until) return false;
    var until = new Date(quote.valid_until).getTime();
    return !isNaN(until) && until < Date.now();
  }

  function quoteClosed(quote) {
    return quote && (quote.status === "accepted" || quote.status === "consumed");
  }

  function updateButton() {
    var btn = submitButton();
    var quote = state.quote;
    if (!btn) return;
    var blocked =
      !quote ||
      state.submitting ||
      quoteExpired(quote) ||
      quoteClosed(quote) ||
      (state.pendingConsent && !state.consentChecked);
    btn.disabled = blocked;
    btn.textContent = state.submitting
      ? t("cloud-checkout-processing", "Processing...")
      : t("cloud-checkout-proceed", "Proceed to Payment →");
  }

  function showFatal(title, description, linkHref, linkLabel) {
    var summary = summaryEl();
    if (!summary) return;
    setStatus("", "info");
    summary.innerHTML =
      "<section class=\"order-review\" role=\"alert\"><h2>" +
      Q.escapeHtml(title) +
      "</h2><p>" +
      Q.escapeHtml(description) +
      "</p><a class=\"btn-primary\" href=\"" +
      Q.escapeHtml(linkHref || "/cloud/plans") +
      "\">" +
      Q.escapeHtml(linkLabel || t("cloud-checkout-back", "Back to Plans")) +
      "</a></section>";
    var btn = submitButton();
    if (btn) btn.disabled = true;
  }

  function applyQuote(quote, options) {
    options = options || {};
    var expires = quoteExpired(quote);
    state.quote = quote;
    if (options.requireConsent) {
      state.pendingConsent = true;
      state.consentChecked = false;
    } else if (!state.pendingConsent) {
      state.consentChecked = false;
    }
    renderQuote();
    try {
      var url = new URL(window.location.href);
      url.searchParams.delete("payload");
      url.searchParams.delete("plan");
      url.searchParams.delete("offer");
      url.searchParams.delete("seller");
      url.searchParams.delete("sku");
      url.searchParams.delete("period");
      url.searchParams.delete("currency");
      url.searchParams.delete("revision");
      url.searchParams.set("quote_id", quote.quote_id);
      window.history.replaceState({}, "", url.pathname + url.search);
    } catch (_) {
      /* history unavailable */
    }
    if (expires) {
      setStatus(
        t("cloud-quote-expired", "This quote has expired. Return to the plans page to request a new one."),
        "error"
      );
    } else if (options.requireConsent) {
      setStatus(
        t(
          "cloud-quote-revision-changed",
          "The quote changed before confirmation. Review the new revision and accept it to continue."
        ),
        "error"
      );
    } else if (quoteClosed(quote)) {
      setStatus(
        t("cloud-quote-already-confirmed", "This order was already confirmed."),
        "success"
      );
    } else if (!quoteClosed(quote)) {
      setStatus(
        t("cloud-review-ready", "Review the server-calculated order before payment."),
        "info"
      );
    }
    updateButton();
  }

  async function createQuoteFromSelection(selection) {
    setStatus(t("cloud-quote-loading", "Loading your server-priced quote…"), "info");
    var btn = submitButton();
    if (btn) btn.disabled = true;
    var result = await requestJson("/quotes", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        seller_branch_id: selection.seller_branch_id,
        sku: selection.sku,
        period: selection.period,
        currency: selection.currency,
        quantity: 1
      })
    });
    if (!result.ok) {
      if (result.status === 401 ||
          (result.status === 403 && result.data && result.data.error === "csrf_validation_failed")) {
        showFatal(
          t("cloud-quote-signed-out", "Sign in to create a quote and continue to payment."),
          t("cloud-checkout-have-account", "Already have an account?"),
          (window.GB_LOGIN_URL || "/login") + "?return=" + encodeURIComponent(window.location.pathname + window.location.search),
          t("cloud-checkout-signin", "Sign in")
        );
        return;
      }
      var detail =
        (result.data && (result.data.message || result.data.error || result.data.detail)) ||
        t("cloud-quote-create-failed", "We could not create a quote for this offer.");
      showFatal(
        t("cloud-quote-unavailable", "This plan is not available for checkout right now."),
        detail,
        "/cloud/plans",
        t("cloud-checkout-back", "Back to Plans")
      );
      updateButton();
      return;
    }
    var quote = result.data.quote || result.data;
    var requireConsent =
      state.requestedOfferRevision != null &&
      Number(quote.offer_revision) !== Number(state.requestedOfferRevision);
    applyQuote(quote, { requireConsent: requireConsent });
  }

  async function loadQuoteById(quoteId) {
    setStatus(t("cloud-quote-loading", "Loading your server-priced quote…"), "info");
    var result = await requestJson("/quotes/" + encodeURIComponent(quoteId), { method: "GET" });
    if (!result.ok) {
      if (result.status === 401) {
        showFatal(
          t("cloud-quote-signed-out", "Sign in to create a quote and continue to payment."),
          t("cloud-checkout-have-account", "Already have an account?"),
          (window.GB_LOGIN_URL || "/login") + "?return=" + encodeURIComponent(window.location.pathname + window.location.search),
          t("cloud-checkout-signin", "Sign in")
        );
        return;
      }
      showFatal(
        t("cloud-quote-unavailable", "This plan is not available for checkout right now."),
        (result.data && (result.data.message || result.data.error)) ||
          t("cloud-checkout-not-found", "This quote could not be found. Return to the plans page."),
        "/cloud/plans",
        t("cloud-checkout-back", "Back to Plans")
      );
      return;
    }
    applyQuote(result.data.quote || result.data);
  }

  async function loadPublishedOffers() {
    try {
      var res = await fetch(API_BASE + "/offers", {
        credentials: "same-origin",
        headers: { Accept: "application/json" }
      });
      if (!res.ok) return [];
      var data = await res.json();
      return Q.publishedOffers(data);
    } catch (_) {
      return [];
    }
  }

  async function bootCheckout() {
    if (!Q) {
      showFatal("Checkout", "The quote module failed to load.", "/cloud/plans");
      return;
    }
    var params = new URLSearchParams(window.location.search);
    var quoteId = params.get("quote_id");
    if (quoteId) {
      await loadQuoteById(quoteId);
      return;
    }

    var offerCode = params.get("offer");
    var seller = params.get("seller");
    if (offerCode && seller) {
      var revision = params.get("revision");
      state.requestedOfferRevision = revision == null || revision === "" ? null : Number(revision);
      await createQuoteFromSelection({
        seller_branch_id: seller,
        sku: params.get("sku") || offerCode,
        period: params.get("period") || "monthly",
        currency: params.get("currency") || "USD"
      });
      return;
    }

    var plan = params.get("plan");
    if (plan) {
      var period = params.get("period") || "monthly";
      var offers = await loadPublishedOffers();
      var offer = Q.selectPublishedOffer(offers, plan, period);
      if (!offer) {
        showFatal(
          t("cloud-quote-unavailable", "This plan is not available for checkout right now."),
          t(
            "cloud-plans-offer-unavailable",
            "Checkout is unavailable for this offer right now."
          ),
          "/cloud/plans",
          t("cloud-checkout-back", "Back to Plans")
        );
        setStatus(t("cloud-quote-unavailable", "This plan is not available for checkout right now."), "error");
        return;
      }
      state.requestedOfferRevision = Number(offer.revision);
      await createQuoteFromSelection({
        seller_branch_id: offer.seller_branch_id,
        sku: offer.sku || offer.offer_code,
        period: String(offer.interval || period).toLowerCase(),
        currency: offer.currency || "USD"
      });
      return;
    }

    showFatal(
      t("cloud-checkout-invalid-title", "Invalid Checkout"),
      t("cloud-quote-invalid", "Open checkout from the plans page so a server quote can be created."),
      "/cloud/plans",
      t("cloud-checkout-back", "Back to Plans")
    );
  }

  async function doCheckout(e) {
    if (e && typeof e.preventDefault === "function") e.preventDefault();
    if (state.submitting) return false;
    var quote = state.quote;
    if (!quote) {
      setStatus(
        t("cloud-quote-invalid", "Open checkout from the plans page so a server quote can be created."),
        "error"
      );
      return false;
    }
    if (quoteExpired(quote)) {
      setStatus(
        t("cloud-quote-expired", "This quote has expired. Return to the plans page to request a new one."),
        "error"
      );
      updateButton();
      return false;
    }
    if (state.pendingConsent && !state.consentChecked) {
      setStatus(
        t("cloud-review-consent-required", "Review and accept the updated quote before paying."),
        "error"
      );
      updateButton();
      return false;
    }

    state.submitting = true;
    updateButton();
    var key = Q.ensureIdempotencyKey(window.sessionStorage, quote);
    var body = Q.buildConfirmBody(quote, key);
    try {
      var result = await requestJson(
        "/quotes/" + encodeURIComponent(quote.quote_id) + "/confirm",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body)
        }
      );
      if (!result.ok) {
        var info = Q.classifyConfirmError(result.status, result.data);
        if (info.reloadQuote) {
          var refreshed = await requestJson(
            "/quotes/" + encodeURIComponent(quote.quote_id),
            { method: "GET" }
          );
          if (refreshed.ok) {
            var next = refreshed.data.quote || refreshed.data;
            var changed = Q.requiresRenewedConsent(quote, next) ||
              Number(next.quote_revision) !== Number(quote.quote_revision);
            state.pendingConsent = changed;
            state.consentChecked = false;
            state.previousQuote = quote;
            state.submitting = false;
            applyQuote(next, { requireConsent: changed });
            setStatus(t(info.messageKey, info.fallback), "error");
            return false;
          }
        }
        state.submitting = false;
        updateButton();
        setStatus(t(info.messageKey, info.fallback), "error");
        return false;
      }
      var data = result.data || {};
      if (data.checkout_url) {
        window.location.href = data.checkout_url;
        return true;
      }
      var wasExisting = data.existing === true || data.status === "existing";
      state.submitting = false;
      state.quote = data.quote || quote;
      state.pendingConsent = false;
      renderQuote();
      var message = wasExisting
        ? t("cloud-quote-already-confirmed", "This order was already confirmed.")
        : t("cloud-quote-invoice-issued", "Your order was confirmed.");
      setStatus(message, "success");
      var btn = submitButton();
      if (btn) btn.disabled = true;
      return true;
    } catch (err) {
      state.submitting = false;
      updateButton();
      setStatus(
        t("cloud-settings-network-error", "Network error:") + " " + (err && err.message ? err.message : ""),
        "error"
      );
      return false;
    }
  }

  window.doCheckout = doCheckout;

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootCheckout);
  } else {
    bootCheckout();
  }
})();
