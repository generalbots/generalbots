/*
 * #4233 — quote-bound checkout helpers. Everything shown in the order review
 * comes from the server quote snapshot; the browser only formats amounts and
 * dates and never derives totals from URL parameters.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBCloudQuote = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var HTML_ESCAPES = {
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;"
  };

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return HTML_ESCAPES[ch];
    });
  }

  function translator(opts) {
    if (opts && typeof opts.t === "function") return opts.t;
    if (typeof globalThis !== "undefined" && typeof globalThis.gbT === "function") {
      return globalThis.gbT;
    }
    return function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      if (params && typeof params === "object") {
        Object.keys(params).forEach(function (name) {
          text = text.split("{" + name + "}").join(String(params[name]));
        });
      }
      return text;
    };
  }

  function localeOf(opts) {
    if (opts && opts.locale) return opts.locale;
    try {
      return (
        (globalThis.window &&
          globalThis.window.i18n &&
          typeof globalThis.window.i18n.getLocale === "function" &&
          globalThis.window.i18n.getLocale()) ||
        (typeof localStorage !== "undefined" && localStorage.getItem("gb-locale")) ||
        "en"
      );
    } catch (_) {
      return "en";
    }
  }

  function formatMoney(minor, currency, opts) {
    var code = String(currency || "").trim().toUpperCase();
    if (minor == null || minor === "" || !Number.isSafeInteger(Number(minor))) return "—";
    // Match botbilling::commerce::money, including currencies where CLDR differs.
    var digits;
    if (/^(BIF|CLP|DJF|GNF|ISK|JPY|KMF|KRW|PYG|RWF|UGX|UYI|VND|VUV|XAF|XOF|XPF)$/.test(code)) digits = 0;
    else if (/^(BHD|IQD|JOD|KWD|LYD|OMR|TND)$/.test(code)) digits = 3;
    else if (/^(AED|ARS|AUD|BGN|BRL|CAD|CHF|CNY|COP|CZK|DKK|EGP|EUR|GBP|HKD|HUF|IDR|ILS|INR|KES|MXN|MYR|NGN|NOK|NZD|PEN|PHP|PKR|PLN|QAR|RON|SAR|SEK|SGD|THB|TRY|TWD|USD|ZAR)$/.test(code)) digits = 2;
    else return "—";
    var amount = Number(minor) / Math.pow(10, digits);
    try {
      return new Intl.NumberFormat(localeOf(opts) || "en", {
        style: "currency",
        currency: code, minimumFractionDigits: digits, maximumFractionDigits: digits
      }).format(amount);
    } catch (_) {
      return code + " " + amount.toFixed(digits);
    }
  }

  function formatDate(value, opts) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return "";
    try {
      return new Intl.DateTimeFormat(localeOf(opts) || "en", {
        year: "numeric",
        month: "short",
        day: "numeric"
      }).format(date);
    } catch (_) {
      return date.toISOString().slice(0, 10);
    }
  }

  function periodLabel(period, t) {
    var raw = String(period || "").toLowerCase();
    if (raw === "yearly") return t("cloud-quote-period-yearly", "Yearly");
    if (raw === "one_time" || raw === "one-time") {
      return t("cloud-quote-period-one-time", "One-time");
    }
    return t("cloud-quote-period-monthly", "Monthly");
  }

  /* Only published Products projection rows are trustworthy server offers. */
  function publishedOffers(data) {
    if (!data || data.projection !== "products_published_revisions") return [];
    if (!Array.isArray(data.offers)) return [];
    return data.offers.filter(function (offer) {
      return (
        offer &&
        typeof offer.offer_code === "string" &&
        typeof offer.seller_branch_id === "string" &&
        offer.seller_branch_id.length > 0
      );
    });
  }

  function canonicalPlanId(value) {
    var raw = String(value == null ? "" : value).trim().toLowerCase()
      .replace(/_/g, "-").replace(/\s+/g, "-");
    if (!raw) return "";
    if (raw === "standard" || raw === "shared") return "shared";
    if (raw === "private-cloud" || raw === "privatecloud") return "private-cloud";
    return raw;
  }

  function offerMatchesPlan(offer, planId) {
    if (!offer || !planId) return false;
    var target = canonicalPlanId(planId);
    if (!target) return false;
    return (
      canonicalPlanId(offer.sku) === target ||
      canonicalPlanId(offer.entitlement_plan) === target ||
      canonicalPlanId(offer.offer_code) === target
    );
  }

  // Generic plan links carry no seller or revision. Never choose one by array order.
  function selectPublishedOffer(offers, planId, period) {
    if (!Array.isArray(offers)) return null;
    function term(value) {
      var raw = String(value || "monthly").trim().toLowerCase();
      if (/^(annual|annually|year|yearly)$/.test(raw)) return "yearly";
      return /^(month|monthly)$/.test(raw) ? "monthly" : null;
    }
    var wanted = term(period);
    if (!wanted) return null;
    var matches = offers.filter(function (offer) {
      return offerMatchesPlan(offer, planId) && term(offer.interval || offer.period) === wanted;
    });
    return matches.length === 1 ? matches[0] : null;
  }

  function findPublishedOffer(offers, offerCode, revision, sellerBranchId) {
    if (!Array.isArray(offers) || !offerCode) return null;
    var matches = offers.filter(function (offer) {
      return offer && offer.seller_branch_id &&
        String(offer.offer_code) === String(offerCode) &&
        (sellerBranchId == null || offer.seller_branch_id === sellerBranchId) &&
        (revision == null || Number(offer.revision) === Number(revision));
    });
    return matches.length === 1 ? matches[0] : null;
  }

  function quoteCheckoutUrl(offer) {
    return (
      "/cloud/checkout?offer=" +
      encodeURIComponent(offer.offer_code) +
      "&seller=" +
      encodeURIComponent(offer.seller_branch_id) +
      "&sku=" +
      encodeURIComponent(offer.sku || offer.offer_code) +
      "&period=" +
      encodeURIComponent(String(offer.interval || "monthly").toLowerCase()) +
      "&currency=" +
      encodeURIComponent(String(offer.currency || "usd").toLowerCase()) +
      "&revision=" +
      encodeURIComponent(String(offer.revision))
    );
  }

  function storageKey(quote) {
    return "gb-quote-idempotency:" + quote.quote_id + ":" + quote.quote_revision;
  }

  function ensureIdempotencyKey(storage, quote, randomFn) {
    var key = storageKey(quote);
    var existing = "";
    try {
      existing = (storage && storage.getItem(key)) || "";
    } catch (_) {
      existing = "";
    }
    if (existing) return existing;
    var rand =
      typeof randomFn === "function"
        ? String(randomFn() || "")
        : Math.random().toString(36).slice(2) + Date.now().toString(36);
    var generated = "gbq-" + quote.quote_id + "-r" + quote.quote_revision + "-" + rand;
    try {
      if (storage) storage.setItem(key, generated);
    } catch (_) {
      /* private mode falls back to the in-page key */
    }
    return generated;
  }

  function buildConfirmBody(quote, idempotencyKey) {
    return {
      quote_revision: Number(quote.quote_revision),
      expected_offer_revision: Number(quote.offer_revision),
      idempotency_key: String(idempotencyKey || "")
    };
  }

  function requiresRenewedConsent(previous, next) {
    if (!previous || !next) return false;
    var fields = [
      "offer_id",
      "offer_revision",
      "currency",
      "quantity",
      "period",
      "subtotal_minor",
      "discount_minor",
      "tax_minor",
      "total_minor",
      "due_now_minor",
      "recurring_amount_minor",
      "next_charge_date",
      "trial_days",
      "tax_status",
      "terms_version"
    ];
    for (var i = 0; i < fields.length; i += 1) {
      if (String(previous[fields[i]] == null ? "" : previous[fields[i]]) !==
          String(next[fields[i]] == null ? "" : next[fields[i]])) {
        return true;
      }
    }
    return false;
  }

  function errorText(body) {
    if (!body) return "";
    if (typeof body === "string") {
      try {
        var parsed = JSON.parse(body);
        return errorText(parsed);
      } catch (_) {
        return body;
      }
    }
    return String(body.message || body.error || body.detail || "");
  }

  function classifyConfirmError(status, body) {
    var text = errorText(body);
    var lower = text.toLowerCase();
    var result = {
      code: "checkout_refused",
      messageKey: "cloud-checkout-refused",
      fallback: "Checkout was refused by the server.",
      reloadQuote: false
    };
    if (
      lower.indexOf("settlement profile missing") >= 0 ||
      lower.indexOf("settlement_profile_missing") >= 0 ||
      lower.indexOf("missingsettlementprofile") >= 0
    ) {
      result.code = "settlement_profile_missing";
      result.messageKey = "cloud-checkout-settlement-missing";
      result.fallback =
        "Payment is unavailable because this seller has no verified settlement profile.";
    } else if (
      lower.indexOf("processor price missing") >= 0 ||
      lower.indexOf("processor_price_missing") >= 0 ||
      lower.indexOf("processorprice") >= 0
    ) {
      result.code = "processor_price_missing";
      result.messageKey = "cloud-checkout-processor-price-missing";
      result.fallback =
        "Payment is unavailable because the processor price is missing for this offer.";
    } else if (lower.indexOf("quoteexpired") >= 0 || lower.indexOf("expired") >= 0 && lower.indexOf("quote") >= 0) {
      result.code = "quote_expired";
      result.messageKey = "cloud-quote-expired";
      result.fallback = "This quote has expired. Return to the plans page to request a new one.";
    } else if (
      lower.indexOf("quoterevisionmismatch") >= 0 ||
      lower.indexOf("offerrevisionmismatch") >= 0 ||
      lower.indexOf("offer revision") >= 0
    ) {
      result.code = "quote_revision_changed";
      result.messageKey = "cloud-quote-revision-changed";
      result.fallback =
        "The quote changed before confirmation. Review the new revision and accept it to continue.";
      result.reloadQuote = true;
    } else if (lower.indexOf("termsversionchanged") >= 0 || lower.indexOf("terms changed") >= 0) {
      result.code = "terms_changed";
      result.messageKey = "cloud-checkout-terms-changed";
      result.fallback = "The terms changed. Review the updated quote and accept it to continue.";
      result.reloadQuote = true;
    } else if (lower.indexOf("idempotencykeyreuse") >= 0) {
      result.code = "idempotency_reuse";
      result.messageKey = "cloud-checkout-idempotency-reuse";
      result.fallback =
        "This checkout attempt was already used for a different order. Reload the page to continue.";
    } else if (lower.indexOf("already") >= 0 || lower.indexOf("notreviewable") >= 0) {
      result.code = "already_confirmed";
      result.messageKey = "cloud-quote-already-confirmed";
      result.fallback = "This order was already confirmed.";
      result.reloadQuote = true;
    } else if (lower.indexOf("another account") >= 0 || lower.indexOf("accountmismatch") >= 0 || status === 403) {
      result.code = "forbidden";
      result.messageKey = "cloud-checkout-forbidden";
      result.fallback = "You do not have permission to complete this purchase.";
    } else if (status === 404) {
      result.code = "not_found";
      result.messageKey = "cloud-checkout-not-found";
      result.fallback = "This quote could not be found. Return to the plans page.";
    }
    return result;
  }

  function lineRows(quote, opts) {
    var t = translator(opts);
    var lines = Array.isArray(quote.lines) ? quote.lines : [];
    if (!lines.length) return "";
    return lines
      .map(function (line) {
        return (
          '<li data-quote-line>' +
          "<span>" +
          escapeHtml(line.description || line.code || t("cloud-quote-lines", "Itemized charges")) +
          "</span>" +
          "<span>" +
          escapeHtml(String(line.quantity == null ? 1 : line.quantity)) +
          "</span>" +
          "<span>" +
          escapeHtml(formatMoney(line.amount_minor, quote.currency, opts)) +
          "</span>" +
          "</li>"
        );
      })
      .join("");
  }

  function renderReviewHtml(quote, opts) {
    opts = opts || {};
    var t = translator(opts);
    var statusText = quote.status === "accepted" || quote.status === "consumed"
      ? t("cloud-quote-already-confirmed", "This order was already confirmed.")
      : t("cloud-review-ready", "Review the server-calculated order before payment.");
    var recurring =
      Number(quote.recurring_amount_minor || 0) > 0
        ? formatMoney(quote.recurring_amount_minor, quote.currency, opts) +
          " / " +
          periodLabel(quote.period, t)
        : t("cloud-quote-recurring-none", "None");
    var nextCharge = formatDate(quote.next_charge_date, opts) ||
      t("cloud-quote-recurring-none", "None");
    var taxBasis = String(quote.tax_basis || "").toLowerCase() === "inclusive"
      ? t("cloud-quote-tax-included", "Tax included")
      : t("cloud-quote-tax-excluded", "Tax excluded");
    var trial = Number(quote.trial_days || 0) > 0
      ? '<p class="order-review-trial">' +
        escapeHtml(t("cloud-quote-trial", "{days}-day trial", { days: quote.trial_days })) +
        "</p>"
      : "";
    var consent = opts.requiresConsent
      ? '<label class="order-review-consent" for="quote-consent">' +
        '<input type="checkbox" id="quote-consent"' +
        (opts.consentChecked ? " checked" : "") +
        ">" +
        "<span>" +
        escapeHtml(
          t(
            "cloud-review-consent-label",
            "I accept the updated quote revision and terms."
          )
        ) +
        "</span></label>"
      : "";
    var lines = lineRows(quote, opts);
    return (
      '<section class="order-review" aria-labelledby="order-title"' +
      ' data-quote-id="' +
      escapeHtml(quote.quote_id) +
      '" data-quote-revision="' +
      escapeHtml(String(quote.quote_revision)) +
      '" data-offer-revision="' +
      escapeHtml(String(quote.offer_revision)) +
      '">' +
      '<h2 id="order-title">' +
      escapeHtml(t("cloud-review-order", "Order review")) +
      "</h2>" +
      "<dl>" +
      "<div><dt>" + escapeHtml(t("cloud-sold-by", "Sold by")) + "</dt>" +
      "<dd data-order-seller>" + escapeHtml(quote.seller_name || "") + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-legal-issuer", "Legal issuer")) + "</dt>" +
      "<dd data-order-issuer>" + escapeHtml(quote.legal_issuer || "") + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-offer", "Offer")) + "</dt>" +
      "<dd data-order-offer>" +
      escapeHtml(quote.offer_code || "") +
      " · rev " +
      escapeHtml(String(quote.offer_revision)) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-billing-period", "Billing")) + "</dt>" +
      "<dd data-order-period>" + escapeHtml(periodLabel(quote.period, t)) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-due-now", "Due now")) + "</dt>" +
      "<dd data-order-due-now>" +
      escapeHtml(formatMoney(quote.due_now_minor, quote.currency, opts)) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-recurring", "Recurring")) + "</dt>" +
      "<dd data-order-recurring>" + escapeHtml(recurring) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-next-charge", "Next charge")) + "</dt>" +
      "<dd data-order-next-charge>" + escapeHtml(nextCharge) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-subtotal", "Subtotal")) + "</dt>" +
      "<dd data-order-subtotal>" +
      escapeHtml(formatMoney(quote.subtotal_minor, quote.currency, opts)) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-discount", "Discount")) + "</dt>" +
      "<dd data-order-discount>" +
      escapeHtml(formatMoney(quote.discount_minor, quote.currency, opts)) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-tax", "Tax")) + "</dt>" +
      "<dd data-order-tax>" +
      escapeHtml(formatMoney(quote.tax_minor, quote.currency, opts)) +
      " · " +
      escapeHtml(taxBasis) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-checkout-total", "Total")) + "</dt>" +
      "<dd data-order-total>" +
      escapeHtml(formatMoney(quote.total_minor, quote.currency, opts)) +
      "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-terms-version", "Terms version")) + "</dt>" +
      "<dd data-order-terms>" + escapeHtml(quote.terms_version || "") + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-quote-revision", "Quote revision")) + "</dt>" +
      "<dd data-order-revision>" + escapeHtml(String(quote.quote_revision)) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-valid-until", "Valid until")) + "</dt>" +
      "<dd data-order-valid-until>" + escapeHtml(formatDate(quote.valid_until, opts)) + "</dd></div>" +
      "</dl>" +
      (lines ? '<ul class="order-review-lines" aria-label="' + escapeHtml(t("cloud-quote-lines", "Itemized charges")) + '">' + lines + "</ul>" : "") +
      trial +
      (opts.externalStatus ? "" : '<p class="order-review-state" role="status" aria-live="polite" data-order-state>' +
      escapeHtml(statusText) +
      "</p>") +
      consent +
      "</section>"
    );
  }

  return {
    escapeHtml: escapeHtml,
    formatMoney: formatMoney,
    formatDate: formatDate,
    periodLabel: periodLabel,
    publishedOffers: publishedOffers,
    canonicalPlanId: canonicalPlanId,
    offerMatchesPlan: offerMatchesPlan,
    selectPublishedOffer: selectPublishedOffer,
    findPublishedOffer: findPublishedOffer,
    quoteCheckoutUrl: quoteCheckoutUrl,
    storageKey: storageKey,
    ensureIdempotencyKey: ensureIdempotencyKey,
    buildConfirmBody: buildConfirmBody,
    requiresRenewedConsent: requiresRenewedConsent,
    classifyConfirmError: classifyConfirmError,
    renderReviewHtml: renderReviewHtml
  };
});
