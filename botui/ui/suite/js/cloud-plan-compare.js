/* #4235 — Standard in-place upgrade comparison and transition UI.
 * Pure helpers are exported for offline tests; DOM wiring is only attached
 * when a browser mount is provided. Opening the panel never starts a trial or
 * charge: only the explicit Upgrade action creates a server quote and posts the
 * authenticated transition.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(root);
  } else {
    root.GBPlanCompare = factory(root);
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  var HTML_ESCAPES = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return HTML_ESCAPES[ch];
    });
  }

  function canonicalPlanId(value) {
    var id = String(value == null ? "" : value).trim().toLowerCase()
      .replace(/_/g, "-").replace(/\s+/g, "-");
    if (!id) return null;
    if (id === "standard" || id === "shared") return "shared";
    if (id === "private-cloud" || id === "privatecloud") return "private-cloud";
    if (id === "free") return "free";
    return id;
  }

  function displayPlanName(planId, plans) {
    var canonical = canonicalPlanId(planId) || String(planId || "");
    var plan = plans && plans[canonical];
    if (plan && (plan.display_name || plan.name)) return plan.display_name || plan.name;
    if (canonical === "shared") return "Standard";
    if (canonical === "free") return "Free";
    if (canonical === "private-cloud") return "Private Cloud";
    return canonical || "Unknown";
  }

  function translator(opts) {
    if (opts && typeof opts.t === "function") return opts.t;
    if (root && typeof root.gbT === "function") {
      return function (key, fallback, params) {
        return root.gbT(key, fallback, params);
      };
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

  function formatMoney(minor, currency, opts) {
    if (minor === null || minor === undefined || minor === "" || isNaN(Number(minor))) {
      return "—";
    }
    var amount = Number(minor) / 100;
    var code = String(currency || "USD").trim().toUpperCase();
    try {
      var locale = (opts && opts.locale) || "en";
      return new Intl.NumberFormat(locale, { style: "currency", currency: code }).format(amount);
    } catch (_) {
      return code + " " + amount.toFixed(2);
    }
  }

  function formatDate(value, opts) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return "";
    try {
      return new Intl.DateTimeFormat((opts && opts.locale) || "en", {
        year: "numeric", month: "short", day: "numeric"
      }).format(date);
    } catch (_) {
      return date.toISOString().slice(0, 10);
    }
  }

  function formatLimitValue(value, opts) {
    var t = translator(opts);
    if (value === null) {
      return { kind: "unlimited", text: t("cloud-plan-review-unlimited", "Unlimited") };
    }
    if (value === undefined || value === "" || isNaN(Number(value))) {
      return { kind: "unknown", text: t("cloud-plan-review-unknown", "Unknown") };
    }
    return { kind: "numeric", text: String(Number(value)) };
  }

  function formatStorageValue(mb, opts) {
    var t = translator(opts);
    if (mb === null) {
      return { kind: "unlimited", text: t("cloud-plan-review-unlimited", "Unlimited") };
    }
    if (mb === undefined || mb === "" || isNaN(Number(mb))) {
      return { kind: "unknown", text: t("cloud-plan-review-unknown", "Unknown") };
    }
    var value = Number(mb);
    if (value >= 1024 * 1024) return { kind: "numeric", text: (value / 1024 / 1024).toFixed(0) + " TB" };
    if (value >= 1024) return { kind: "numeric", text: (value / 1024).toFixed(0) + " GB" };
    return { kind: "numeric", text: value + " MB" };
  }

  function normalizeOfferArray(data) {
    if (Array.isArray(data)) return data;
    if (!data) return [];
    return publishedOffers(data);
  }

  function publishedOffers(data) {
    if (!data || data.projection !== "products_published_revisions") return [];
    if (!Array.isArray(data.offers)) return [];
    return data.offers.filter(function (offer) {
      return offer && typeof offer.offer_code === "string" &&
        typeof offer.seller_branch_id === "string" && offer.seller_branch_id.length > 0;
    });
  }

  function offerMatchesPlan(offer, planId) {
    if (!offer || !planId) return false;
    var target = canonicalPlanId(planId);
    if (!target) return false;
    return [offer.sku, offer.entitlement_plan, offer.offer_code].some(function (value) {
      return canonicalPlanId(value) === target;
    });
  }

  function normalizePeriod(value) {
    var raw = String(value || "monthly").trim().toLowerCase();
    if (raw === "annual" || raw === "annually" || raw === "year" || raw === "yearly") return "yearly";
    return "monthly";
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

  function availablePeriods(offers, planId) {
    return ["monthly", "yearly"].filter(function (period) {
      return !!selectPublishedOffer(offers, planId, period);
    });
  }

  function primarySubscription(services, planId, org) {
    var list = [];
    if (Array.isArray(services)) list = services;
    else if (services && Array.isArray(services.services)) list = services.services;
    if (!list.length) return null;
    var canonical = canonicalPlanId(planId);
    if (!org || !org.plan || ["free", "shared", "private-cloud"].indexOf(canonical) < 0) return null;
    var matching = list.filter(function (item) {
      return item && item.id && (!item.org_id || item.org_id === org.id) &&
        canonicalPlanId(item.plan_id) === canonical;
    });
    // A branch can have unrelated services. Never pick one by list order.
    var active = matching.filter(function (item) {
      return /^(active|trialing)$/i.test(String(item.status || ""));
    });
    return active.length === 1 ? active[0] : null;
  }

  function deriveStatus(input) {
    input = input || {};
    var signedIn = input.signedIn !== false;
    if (!signedIn) return "guest";
    var plan = canonicalPlanId(input.planId || (input.subscription && input.subscription.plan_id)) || "free";
    var subscription = input.subscription || null;
    var nowMs = input.now ? new Date(input.now).getTime() : Date.now();
    if (subscription && /cancelled|canceled/i.test(String(subscription.status || ""))) {
      return "cancelled";
    }
    if (plan === "private-cloud") return "private";
    if (plan === "shared") return "existing_standard";
    if (subscription) {
      var trialEnd = subscription.trial_end ? new Date(subscription.trial_end).getTime() : NaN;
      if (String(subscription.status || "").toLowerCase() === "trialing" &&
          !isNaN(trialEnd) && trialEnd > nowMs) {
        return "in_trial";
      }
      if (subscription.previous_trial_end) return "trial_used";
      if (!isNaN(trialEnd) && trialEnd <= nowMs) return "trial_used";
      if (String(subscription.status || "").toLowerCase() !== "trialing" &&
          /trial/i.test(String(subscription.description || ""))) {
        return "trial_used";
      }
    }
    return "trial_eligible";
  }

  function buildModel(input) {
    input = input || {};
    var plans = input.plans || {};
    var offers = normalizeOfferArray(input.offers);
    var organizations = [];
    if (Array.isArray(input.organizations)) organizations = input.organizations;
    else if (input.organizations && Array.isArray(input.organizations.organizations)) {
      organizations = input.organizations.organizations;
    }
    var services = [];
    if (Array.isArray(input.services)) services = input.services;
    else if (input.services && Array.isArray(input.services.services)) {
      services = input.services.services;
    }
    var signedIn = input.signedIn !== false;
    var org = organizations.length === 1 ? organizations[0] : null;
    var currentPlan = canonicalPlanId(org && org.plan) || "free";
    var subscription = primarySubscription(services, currentPlan, org);
    if (subscription && canonicalPlanId(subscription.plan_id)) {
      currentPlan = canonicalPlanId(subscription.plan_id);
    }
    if (!signedIn) subscription = null;
    var status = deriveStatus({
      signedIn: signedIn,
      planId: currentPlan,
      subscription: subscription,
      now: input.now
    });
    // Retain cancellation history for display, never as a mutation target.
    if (signedIn && org && !subscription && services.length === 1 && services[0] &&
        (!services[0].org_id || services[0].org_id === org.id) &&
        /^(free|shared)$/.test(canonicalPlanId(services[0].plan_id)) &&
        /^(cancelled|canceled)$/i.test(String(services[0].status))) {
      status = "cancelled";
    }
    var periods = availablePeriods(offers, "shared");
    var period = normalizePeriod(input.period);
    var requestedTermListed = offers.some(function (item) {
      return offerMatchesPlan(item, "shared") && normalizePeriod(item.interval || item.period) === period;
    });
    if (!requestedTermListed && periods.length && periods.indexOf(period) < 0) {
      period = periods.indexOf("monthly") >= 0 ? "monthly" : periods[0];
    }
    var offer = selectPublishedOffer(offers, "shared", period);
    var trialDays = offer ? Number(offer.trial_days || 0) : 0;
    var trialEligible = status === "trial_eligible" && offer && trialDays > 0;
    var nowMs = input.now ? new Date(input.now).getTime() : Date.now();
    var trialEnd = trialEligible ? new Date(nowMs + trialDays * 86400000).toISOString() : null;
    var amountMinor = offer ? Number(offer.unit_amount_minor) : null;
    var dueToday = trialEligible ? 0 : amountMinor;
    return {
      plans: plans,
      offers: offers,
      organizations: organizations,
      services: services,
      signedIn: signedIn,
      currentPlan: currentPlan,
      currentPlanName: displayPlanName(currentPlan, plans),
      targetPlan: "shared",
      targetPlanName: displayPlanName("shared", plans),
      subscription: subscription,
      status: status,
      period: period,
      availablePeriods: periods,
      offer: offer,
      trialEligible: !!trialEligible,
      trialDays: trialDays,
      trialEnd: trialEnd,
      amountMinor: amountMinor,
      dueTodayMinor: dueToday,
      currency: offer ? (offer.currency || "usd") : "usd",
      seller: offer ? (offer.seller_name || offer.provider_name || offer.seller_branch_id || "General Bots") : "Unknown",
      taxBasis: offer ? (offer.tax_basis || "unknown") : "unknown",
      paymentRequired: !trialEligible,
      botsCount: org && org.bots_count !== undefined ? Number(org.bots_count) : null
    };
  }

  function statusCopy(status, model, t) {
    switch (status) {
      case "existing_standard":
        return t(
          "cloud-plan-review-no-change",
          "You already have Standard. Your rate, term and renewal stay unchanged."
        );
      case "in_trial":
        return t("cloud-plan-review-in-trial", "You are already in a Standard trial.");
      case "trial_used":
        return t("cloud-plan-review-trial-used", "Trial not available — a trial was already used.");
      case "cancelled":
        return t("cloud-plan-review-cancelled", "Your previous subscription is cancelled.");
      case "private":
        return t("cloud-plan-review-private", "Private Cloud is arranged by quote.");
      case "guest":
        return t("cloud-plan-review-guest", "Sign in to check eligibility and upgrade in place.");
      default:
        if (model.trialEligible) {
          return t(
            "cloud-plan-review-trial-eligible-days",
            "{days}-day free trial eligible (not started until you confirm)",
            { days: model.trialDays }
          );
        }
        return model.offer
          ? t("cloud-quote-recurring-none", "None")
          : t("cloud-plan-review-unknown", "Unknown");
    }
  }

  function comparisonRows(model, opts) {
    var t = translator(opts);
    var free = (model.plans && model.plans.free) || null;
    var shared = (model.plans && model.plans.shared) || null;
    var freeLimits = (free && free.limits) || {};
    var sharedLimits = (shared && shared.limits) || {};
    function row(key, label, current, target) {
      return {
        key: key,
        label: label,
        current: current,
        target: target
      };
    }
    var freeBots = formatLimitValue(freeLimits.bots, opts);
    var sharedBots = formatLimitValue(sharedLimits.bots, opts);
    if (model.botsCount !== null && !isNaN(model.botsCount)) {
      freeBots = { kind: freeBots.kind, text: model.botsCount + " / " + freeBots.text };
    }
    return [
      row("messages", t("cloud-plan-review-messages", "Messages / day"),
        formatLimitValue(freeLimits.messages_per_day, opts),
        formatLimitValue(sharedLimits.messages_per_day, opts)),
      row("storage", t("cloud-plan-review-storage", "Storage"),
        formatStorageValue(freeLimits.storage_mb, opts),
        formatStorageValue(sharedLimits.storage_mb, opts)),
      row("bots", t("cloud-plan-review-bots", "Bots"), freeBots, sharedBots),
      row("users", t("cloud-plan-review-users", "Users"),
        formatLimitValue(freeLimits.users, opts),
        formatLimitValue(sharedLimits.users, opts))
    ];
  }

  function renderCompareHtml(model, opts) {
    opts = opts || {};
    var t = translator(opts);
    var status = model.status || "trial_eligible";
    var offer = model.offer;
    var recurring = offer
      ? formatMoney(model.amountMinor, model.currency, opts) + " / " +
        t(normalizePeriod(model.period) === "yearly" ? "cloud-quote-period-yearly" : "cloud-quote-period-monthly",
          normalizePeriod(model.period) === "yearly" ? "Yearly" : "Monthly")
      : t("cloud-plan-review-unavailable", "Not published for this term");
    var dueToday = offer
      ? formatMoney(model.dueTodayMinor, model.currency, opts)
      : t("cloud-plan-review-unknown", "Unknown");
    var taxes = String(model.taxBasis || "unknown").toLowerCase() === "inclusive"
      ? t("cloud-quote-tax-included", "Tax included")
      : String(model.taxBasis || "unknown").toLowerCase() === "exclusive"
        ? t("cloud-quote-tax-excluded", "Tax excluded")
        : t("cloud-plan-review-unknown", "Unknown");
    var payment = !offer ? t("cloud-plan-review-unknown", "Unknown") : model.paymentRequired
      ? t("cloud-plan-review-payment-required", "Payment method required.")
      : t("cloud-plan-review-no-payment", "No payment required today.");
    var trialEnd = model.trialEnd
      ? formatDate(model.trialEnd, opts)
      : t("cloud-quote-recurring-none", "None");
    var rows = comparisonRows(model, opts).map(function (row) {
      return "<tr data-compare-row=\"" + escapeHtml(row.key) + "\">" +
        "<th scope=\"row\">" + escapeHtml(row.label) + "</th>" +
        "<td data-value-kind=\"" + escapeHtml(row.current.kind) + "\">" + escapeHtml(row.current.text) + "</td>" +
        "<td data-value-kind=\"" + escapeHtml(row.target.kind) + "\">" + escapeHtml(row.target.text) + "</td></tr>";
    }).join("");
    var actionHtml = "";
    if (status === "existing_standard" || status === "in_trial" || status === "private") {
      actionHtml = "";
    } else if (status === "guest") {
      var loginBase = (root && root.GB_LOGIN_URL) || "/login";
      actionHtml = "<a class=\"btn-primary\" href=\"" + escapeHtml(loginBase) +
        "?plan=standard&redirect=" + escapeHtml(encodeURIComponent(
          ((root && root.location && root.location.pathname) || "/plans") + "?plan=standard"
        )) + "\" data-plan-review-signin>" +
        escapeHtml(t("cloud-plan-review-signin", "Sign in to upgrade")) + "</a>";
    } else if (!offer) {
      actionHtml = "<button type=\"button\" class=\"btn-primary\" disabled aria-disabled=\"true\">" +
        escapeHtml(t("cloud-plan-review-unavailable", "Not published for this term")) + "</button>";
    } else if (!model.subscription) {
      actionHtml = "<button type=\"button\" class=\"btn-primary\" disabled aria-disabled=\"true\" data-plan-upgrade-unavailable>" +
        escapeHtml(t("cloud-plan-review-no-subscription", "No matching subscription was found; no plan change was made.")) + "</button>";
    } else if (model.period === "yearly" && model.availablePeriods.indexOf("yearly") < 0) {
      actionHtml = "<button type=\"button\" class=\"btn-primary\" disabled aria-disabled=\"true\">" +
        escapeHtml(t("cloud-plan-review-no-annual", "Annual term is not published")) + "</button>";
    } else {
      actionHtml = "<button type=\"button\" class=\"btn-primary\" data-plan-upgrade>" +
        escapeHtml(t("cloud-plan-review-upgrade", "Upgrade to Standard")) + "</button>";
    }
    var periodNote = model.availablePeriods.length && model.availablePeriods.indexOf("yearly") < 0
      ? "<p class=\"plan-review-note\" data-plan-review-no-annual>" +
        escapeHtml(t("cloud-plan-review-no-annual", "Annual term is not published")) + "</p>"
      : "";

    return "<div class=\"plan-review-backdrop\" data-plan-review-close></div>" +
      "<aside class=\"plan-review-panel\" id=\"plan-review-panel\" role=\"dialog\" aria-modal=\"true\" " +
      "aria-labelledby=\"plan-review-title\" tabindex=\"-1\" data-plan-status=\"" + escapeHtml(status) +
      "\" data-plan-target=\"shared\">" +
      "<header class=\"plan-review-head\">" +
      "<h2 id=\"plan-review-title\">" + escapeHtml(t("cloud-compare-standard", "Compare Standard")) + "</h2>" +
      "<button type=\"button\" class=\"plan-review-close\" data-plan-review-close aria-label=\"" +
      escapeHtml(t("cloud-plan-review-close", "Close plan comparison")) + "\">×</button></header>" +
      "<p class=\"plan-review-current\" data-plan-review-current>" +
      escapeHtml(t("cloud-plan-review-current", "Current plan")) + ": <strong>" +
      escapeHtml(model.currentPlanName) + "</strong></p>" +
      "<p class=\"order-review-state" + (opts.notice && opts.notice.kind === "error" ? " order-review-error" : opts.notice && opts.notice.kind === "success" ? " order-review-success" : "") +
      "\" role=\"status\" aria-live=\"polite\" data-plan-review-status data-plan-review-notice data-state=\"" +
      escapeHtml((opts.notice && opts.notice.kind) || "info") + "\">" +
      escapeHtml((opts.notice && opts.notice.text) || statusCopy(status, model, t)) + "</p>" +
      "<dl class=\"plan-review-details\">" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-provider", "Provider")) + "</dt><dd data-plan-review-seller>" +
      escapeHtml(model.seller) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-sold-by", "Sold by")) + "</dt><dd>" +
      escapeHtml(model.seller) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-taxes", "Taxes")) + "</dt><dd data-plan-review-tax>" +
      escapeHtml(taxes) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-period", "Term")) + "</dt><dd data-plan-review-period>" +
      escapeHtml(t(normalizePeriod(model.period) === "yearly" ? "cloud-quote-period-yearly" : "cloud-quote-period-monthly",
        normalizePeriod(model.period) === "yearly" ? "Yearly" : "Monthly")) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-recurring", "Recurring amount")) + "</dt><dd data-plan-review-recurring>" +
      escapeHtml(recurring) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-due-now", "Due today")) + "</dt><dd data-plan-review-due-today>" +
      escapeHtml(dueToday) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-payment", "Payment requirement")) + "</dt><dd data-plan-review-payment>" +
      escapeHtml(payment) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-trial", "Trial eligibility")) + "</dt><dd data-plan-review-trial>" +
      escapeHtml(statusCopy(status, model, t)) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-trial-end", "Trial end date if started")) + "</dt><dd data-plan-review-trial-end>" +
      escapeHtml(trialEnd) + "</dd></div>" +
      "<div><dt>" + escapeHtml(t("cloud-plan-review-cancel", "How to cancel")) + "</dt><dd data-plan-review-cancel>" +
      escapeHtml(t("cloud-plan-review-cancel-help", "Cancel anytime from Billing before the next renewal.")) + "</dd></div>" +
      "</dl>" +
      "<table class=\"plan-compare-table\"><thead><tr><th scope=\"col\">" +
      escapeHtml(t("cloud-plan-review-feature", "Feature")) + "</th><th scope=\"col\">Free</th><th scope=\"col\">Standard</th>" +
      "</tr></thead><tbody>" + rows + "</tbody></table>" +
      periodNote +
      "<p class=\"order-review-state\" role=\"status\" aria-live=\"polite\" data-upgrade-status></p>" +
      "<div class=\"plan-review-actions\">" +
      actionHtml +
      "<a class=\"btn-secondary\" href=\"/dashboard\" data-plan-review-stay data-i18n=\"cloud-stay-free\">" +
      escapeHtml(t("cloud-stay-free", "Stay on Free")) + "</a>" +
      "<a class=\"plan-review-help\" href=\"/contact\" data-plan-review-help>" +
      escapeHtml(t("cloud-plan-review-help", "Request help")) + "</a>" +
      "</div></aside>";
  }

  function checkoutHandoffUrl(quoteId) {
    var id = typeof quoteId === "string" ? quoteId.trim() : "";
    if (!id) return "";
    return "/cloud/checkout?quote_id=" + encodeURIComponent(id);
  }

  function classifyUpgradeError(status, body) {
    var text = "";
    if (typeof body === "string") text = body;
    else if (body) text = String(body.error || body.message || body.detail || "");
    var lower = text.toLowerCase();
    var result = {
      code: "plan_change_failed",
      status: status || 0,
      message: "We could not change the plan. Your previous plan remains active.",
      reload: false,
      refreshQuote: false,
      checkoutUrl: ""
    };
    if (status === 401) {
      result.code = "sign_in";
      result.message = "Sign in to change your plan. Your previous plan remains active.";
    } else if (status === 403) {
      result.code = "forbidden";
      result.message = "Only a workspace owner can change the plan. Request help or ask an owner.";
    } else if (lower.indexOf("payment") >= 0 && lower.indexOf("declin") >= 0) {
      result.code = "payment_declined";
      result.message = "Payment was declined; the previous plan remains active.";
    } else if (status === 402 || lower.indexOf("payment confirmation is required") >= 0) {
      result.code = "payment_required";
      result.message = "Complete payment for this quote before activating Standard. Your previous plan remains active.";
      result.checkoutUrl = checkoutHandoffUrl(body && typeof body === "object" ? body.quote_id : "");
    } else if (lower.indexOf("idempotency") >= 0) {
      result.code = "idempotency_reused";
      result.message = "This upgrade attempt was already used for another subscription.";
    } else if (lower.indexOf("settlement") >= 0) {
      result.code = "settlement_required";
      result.message = "Payment confirmation is required before Standard can be activated. Your previous plan remains active.";
    } else if (lower.indexOf("trial voucher") >= 0) {
      result.code = "trial_voucher_required";
      result.message = "A recorded trial voucher is required before starting a Standard trial. Your previous plan remains active.";
    } else if (lower.indexOf("expired") >= 0) {
      result.code = "quote_expired";
      result.message = "Quote expired; refresh the quote before retrying.";
      result.refreshQuote = true;
    } else if (lower.indexOf("another tab") >= 0 || lower.indexOf("revision") >= 0 ||
               lower.indexOf("changed") >= 0 || lower.indexOf("conflict") >= 0) {
      result.code = "revision_conflict";
      result.message = "Subscription changed; reload and review the new price. Your previous plan remains active.";
      result.reload = true;
    } else if (lower.indexOf("not found") >= 0 || lower.indexOf("exact subscription_id") >= 0 ||
               lower.indexOf("no matching subscription") >= 0) {
      result.code = "subscription_missing";
      result.message = "No matching subscription was found; no plan change was made.";
    } else if (lower.indexOf("not an upgrade") >= 0 || lower.indexOf("unknown plan") >= 0 ||
               lower.indexOf("not published") >= 0) {
      result.code = "not_eligible";
      result.message = text || result.message;
    } else if (text) {
      result.message = text;
    }
    return result;
  }

  function upgradeKeyStorageKey(subscription, quoteId) {
    return "gb-upgrade-idempotency:" + (subscription.id || subscription.subscription_id) + ":" +
      (subscription.revision || "") + ":" + quoteId;
  }

  function ensureUpgradeKey(storage, subscription, quoteId, randomFn) {
    var key = upgradeKeyStorageKey(subscription, quoteId);
    var existing = "";
    try { existing = (storage && storage.getItem(key)) || ""; } catch (_) { existing = ""; }
    if (existing) return existing;
    var rand = typeof randomFn === "function"
      ? String(randomFn() || "")
      : Math.random().toString(36).slice(2) + Date.now().toString(36);
    var generated = "gbu-" + (subscription.id || subscription.subscription_id) + "-" +
      String(subscription.revision || "rev").replace(/[^A-Za-z0-9]/g, "") + "-" +
      String(quoteId).replace(/[^A-Za-z0-9]/g, "") + "-" + rand;
    try { if (storage) storage.setItem(key, generated); } catch (_) { /* in-page retry */ }
    return generated;
  }

  function buildUpgradePayload(subscription, quote, idempotencyKey, fallback) {
    fallback = fallback || {};
    return {
      plan_id: "standard",
      subscription_id: subscription.id || subscription.subscription_id,
      expected_revision: subscription.revision,
      quote_id: quote.quote_id,
      idempotency_key: String(idempotencyKey || ""),
      term: normalizePeriod(quote.period || fallback.period),
      currency: String(quote.currency || fallback.currency || "usd").toUpperCase()
    };
  }

  function authToken() {
    try {
      if (root && root.GBSecurity && typeof root.GBSecurity.getToken === "function") {
        var secure = root.GBSecurity.getToken();
        if (secure) return secure;
      }
      if (root && root.GBSession && typeof root.GBSession.token === "function") {
        var session = root.GBSession.token();
        if (session) return session;
      }
    } catch (_) { /* fall through */ }
    try { return root.localStorage.getItem("management_token") || ""; } catch (_) { return ""; }
  }

  function csrfToken() {
    try {
      if (root && root.GBSecurity && typeof root.GBSecurity.csrfToken === "function") {
        var live = root.GBSecurity.csrfToken();
        if (live) return live;
      }
    } catch (_) { /* fall through */ }
    try {
      var match = String(root.document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : "";
    } catch (_) {
      return "";
    }
  }

  function authorizedFetch(url, init) {
    var opts = init ? Object.assign({}, init) : {};
    var headers = {};
    var source = opts.headers;
    if (source && typeof source.forEach === "function") {
      source.forEach(function (value, key) { headers[key] = value; });
    } else if (source && typeof source === "object") {
      Object.keys(source).forEach(function (key) { headers[key] = source[key]; });
    }
    var token = authToken();
    if (token && !headers.Authorization && !headers.authorization) {
      headers.Authorization = "Bearer " + token;
    }
    var method = String(opts.method || "GET").toUpperCase();
    if (method !== "GET" && method !== "HEAD" && method !== "OPTIONS") {
      var csrf = csrfToken();
      if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
    }
    opts.headers = headers;
    opts.credentials = opts.credentials || "same-origin";
    return root.fetch(url, opts);
  }

  function defaultRequest(url, init) {
    return authorizedFetch(url, init).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (_) { data = { message: text }; }
        return { ok: response.ok, status: response.status, data: data };
      });
    });
  }

  function performUpgrade(options) {
    options = options || {};
    var model = options.model;
    var subscription = options.subscription || (model && model.subscription);
    var offer = options.offer || (model && model.offer);
    var request = options.request || defaultRequest;
    if (!subscription) {
      return Promise.resolve({
        ok: false,
        stage: "preflight",
        status: 0,
        data: null,
        error: {
          code: "subscription_missing",
          status: 0,
          message: "No matching subscription was found; no plan change was made.",
          reload: false,
          refreshQuote: false
        }
      });
    }
    if (!offer) {
      return Promise.resolve({
        ok: false,
        stage: "preflight",
        status: 0,
        data: null,
        error: {
          code: "not_eligible",
          status: 0,
          message: "This term is not published for the selected provider.",
          reload: false,
          refreshQuote: false
        }
      });
    }
    var quoteBody = {
      seller_branch_id: offer.seller_branch_id,
      sku: offer.sku || offer.offer_code,
      period: normalizePeriod(offer.interval || offer.period || (model && model.period)),
      currency: String(offer.currency || (model && model.currency) || "usd").toLowerCase(),
      quantity: 1
    };
    var quoteEndpoint = options.quoteEndpoint || "/api/cloud/quotes";
    var upgradeEndpoint = options.upgradeEndpoint || "/api/ui/billing/subscription/upgrade";
    return request(quoteEndpoint, {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      body: JSON.stringify(quoteBody)
    }).then(function (quoteResponse) {
      if (!quoteResponse.ok) {
        return {
          ok: false,
          stage: "quote",
          status: quoteResponse.status,
          data: quoteResponse.data,
          error: classifyUpgradeError(quoteResponse.status, quoteResponse.data)
        };
      }
      var quote = quoteResponse.data && (quoteResponse.data.quote || quoteResponse.data);
      if (!quote || !quote.quote_id) {
        return {
          ok: false,
          stage: "quote",
          status: quoteResponse.status,
          data: quoteResponse.data,
          error: classifyUpgradeError(409, { error: "Quote mismatch" })
        };
      }
      var key = ensureUpgradeKey(
        options.storage || null,
        subscription,
        quote.quote_id,
        options.randomFn
      );
      var payload = buildUpgradePayload(subscription, quote, key, {
        period: quoteBody.period,
        currency: quoteBody.currency
      });
      return request(upgradeEndpoint, {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify(payload)
      }).then(function (upgradeResponse) {
        var data = upgradeResponse.data || {};
        if (!upgradeResponse.ok || data.success !== true) {
          var upgradeError = classifyUpgradeError(upgradeResponse.status, data);
          if (upgradeError.code === "payment_required" && !upgradeError.checkoutUrl) {
            upgradeError.checkoutUrl = checkoutHandoffUrl(payload.quote_id);
          }
          return {
            ok: false,
            stage: "upgrade",
            status: upgradeResponse.status,
            data: data,
            payload: payload,
            error: upgradeError
          };
        }
        return {
          ok: true,
          stage: "upgrade",
          status: upgradeResponse.status,
          data: data,
          payload: payload,
          changed: data.changed === true,
          alreadyStandard: data.status === "already_standard" || data.changed === false
        };
      });
    });
  }

  function fetchPanelData(options) {
    options = options || {};
    if (options.plans && options.offers && options.services !== undefined) {
      return Promise.resolve({
        plans: options.plans,
        offers: options.offers,
        organizations: options.organizations || null,
        services: options.services || null,
        signedIn: options.signedIn
      });
    }
    var request = options.request || defaultRequest;
    var plansReq = options.plans
      ? Promise.resolve({ ok: true, status: 200, data: { plans: options.plans } })
      : request("/api/cloud/plans", { headers: { Accept: "application/json" } });
    var offersReq = options.offers
      ? Promise.resolve({ ok: true, status: 200, data: { projection: "products_published_revisions", offers: options.offers } })
      : request("/api/cloud/offers", { headers: { Accept: "application/json" } });
    var orgsReq = options.organizations
      ? Promise.resolve({ ok: true, status: 200, data: options.organizations })
      : request("/api/cloud/organizations", { headers: { Accept: "application/json" } });
    var servicesReq = options.services
      ? Promise.resolve({ ok: true, status: 200, data: options.services })
      : request("/api/cloud/subscriptions", { headers: { Accept: "application/json" } });
    return Promise.all([plansReq, offersReq, orgsReq, servicesReq]).then(function (results) {
      var plansRes = results[0];
      var offersRes = results[1];
      var orgsRes = results[2];
      var servicesRes = results[3];
      var signedIn = servicesRes.ok && orgsRes.ok;
      return {
        plans: (plansRes.data && plansRes.data.plans) || {},
        offers: offersRes.ok ? publishedOffers(offersRes.data) : [],
        organizations: orgsRes.ok ? orgsRes.data : null,
        services: servicesRes.ok ? servicesRes.data : null,
        signedIn: signedIn
      };
    });
  }

  function closePanel(mount) {
    if (!mount) return;
    var state = mount.__gbPlanCompareState;
    if (state) state.closed = true;
    mount.hidden = true;
    mount.innerHTML = "";
    if (state && typeof state.options.onClose === "function") {
      try { state.options.onClose(); } catch (_) { /* best effort */ }
    }
    if (state && state.lastFocus && typeof state.lastFocus.focus === "function") {
      try { state.lastFocus.focus(); } catch (_) { /* best effort */ }
    }
  }

  function setPanelNotice(mount, kind, text, action) {
    var panel = mount.querySelector ? mount.querySelector("[data-plan-review-panel], #plan-review-panel") : null;
    var status = mount.querySelector ? mount.querySelector("[data-upgrade-status]") : null;
    if (status) {
      status.textContent = text || "";
      status.dataset.state = kind || "info";
      status.className = "order-review-state" + (kind === "error" ? " order-review-error" : kind === "success" ? " order-review-success" : "");
      if (action && action.url && root.document) {
        var link = root.document.createElement("a");
        link.className = "btn-primary";
        link.href = action.url;
        link.setAttribute("data-upgrade-checkout", "true");
        link.textContent = action.label || "";
        if (text) status.appendChild(root.document.createTextNode(" "));
        status.appendChild(link);
      }
    }
    if (panel) panel.setAttribute("data-plan-state", kind || "info");
  }

  function bindPanel(mount) {
    if (mount.__gbPlanCompareBound) return;
    mount.__gbPlanCompareBound = true;
    mount.addEventListener("click", function (event) {
      var target = event.target && typeof event.target.closest === "function"
        ? event.target.closest("[data-plan-upgrade], [data-plan-review-close]")
        : null;
      if (!target) return;
      if (target.hasAttribute("data-plan-review-close")) {
        event.preventDefault();
        closePanel(mount);
        return;
      }
      if (target.hasAttribute("data-plan-upgrade")) {
        event.preventDefault();
        var active = mount.__gbPlanCompareState;
        if (active) runUpgradeFromMount(mount, active, target);
      }
    });
    if (!root.__gbPlanCompareEscapeBound && root.document && root.document.addEventListener) {
      root.__gbPlanCompareEscapeBound = true;
      root.document.addEventListener("keydown", function (event) {
        if (event.key !== "Escape") return;
        var active = root.document.querySelector(".plan-review-panel");
        if (!active) return;
        var host = active.closest
          ? (active.closest(".plan-review-host") || active.closest("#plan-review"))
          : null;
        if (host) closePanel(host);
      });
    }
  }

  function runUpgradeFromMount(mount, state, button) {
    if (state.busy) return;
    state.busy = true;
    if (button) {
      button.disabled = true;
      button.setAttribute("aria-busy", "true");
    }
    setPanelNotice(mount, "info", "Creating your server-priced quote…");
    performUpgrade({
      model: state.model,
      subscription: state.model.subscription,
      offer: state.model.offer,
      request: state.options.request,
      storage: state.storage,
      quoteEndpoint: state.options.quoteEndpoint,
      upgradeEndpoint: state.options.upgradeEndpoint,
      randomFn: state.options.randomFn
    }).then(function (result) {
      state.busy = false;
      if (state.closed || mount.__gbPlanCompareState !== state) return;
      if (result.ok) {
        var message = result.alreadyStandard
          ? "Subscription already uses Standard; no charge or trial was created."
          : "Subscription upgraded in place. Your bots and workspace are unchanged.";
        state.model = Object.assign({}, state.model, {
          status: "existing_standard",
          currentPlan: "shared",
          currentPlanName: displayName(state.model.plans, "shared"),
          subscription: Object.assign({}, state.model.subscription || {}, {
            plan_id: "shared",
            status: result.data.subscription_status || (state.model.subscription && state.model.subscription.status) || "active",
            revision: result.data.revision || (state.model.subscription && state.model.subscription.revision)
          })
        });
        state.notice = { kind: "success", text: message };
        renderMount(mount, state);
        return;
      }
      var error = result.error || classifyUpgradeError(result.status, result.data);
      if (error.reload) {
        state.notice = { kind: "error", text: error.message };
        loadIntoMount(mount, state).then(function () {
          if (state.closed || mount.__gbPlanCompareState !== state) return;
          setPanelNotice(mount, "error", error.message);
        });
        return;
      }
      var handoff = error.code === "payment_required"
        ? (error.checkoutUrl || checkoutHandoffUrl(result.payload && result.payload.quote_id))
        : "";
      if (handoff) {
        var t = translator(state.options);
        setPanelNotice(mount, "error", error.message, {
          url: handoff,
          label: t("cloud-plan-review-continue-checkout", "Continue to checkout")
        });
      } else {
        setPanelNotice(mount, "error", error.message);
      }
      if (button) {
        button.disabled = false;
        button.removeAttribute("aria-busy");
      }
    }).catch(function (err) {
      state.busy = false;
      if (state.closed || mount.__gbPlanCompareState !== state) return;
      setPanelNotice(mount, "error", "Network error: " + (err && err.message ? err.message : "request failed"));
      if (button) {
        button.disabled = false;
        button.removeAttribute("aria-busy");
      }
    });
  }

  function displayName(plans, planId) {
    return displayPlanName(planId, plans);
  }

  function renderMount(mount, state) {
    var t = translator(state.options);
    mount.hidden = false;
    mount.innerHTML = renderCompareHtml(state.model, {
      t: t,
      locale: state.locale,
      notice: state.notice
    });
    var panel = mount.querySelector ? mount.querySelector("#plan-review-panel") : null;
    if (panel && typeof panel.focus === "function") {
      try { panel.focus(); } catch (_) { /* best effort */ }
    }
  }

  function loadIntoMount(mount, state) {
    return fetchPanelData(state.options).then(function (data) {
      if (state.closed || mount.__gbPlanCompareState !== state) return null;
      state.data = data;
      state.model = buildModel({
        plans: data.plans,
        offers: data.offers,
        organizations: data.organizations,
        services: data.services,
        signedIn: data.signedIn,
        period: state.options.period || state.period || "monthly",
        now: state.now,
        locale: state.locale
      });
      renderMount(mount, state);
      return state.model;
    });
  }

  function openPanel(options) {
    options = options || {};
    var doc = root.document;
    var mount = options.mount;
    if (!mount && doc) {
      mount = doc.getElementById("plan-review");
      if (!mount) {
        mount = doc.createElement("div");
        mount.id = "plan-review";
        mount.className = "plan-review-host";
        (doc.body || doc.documentElement).appendChild(mount);
      }
    }
    if (!mount) return Promise.resolve(null);
    var previous = mount.__gbPlanCompareState;
    if (previous && previous.busy) return Promise.resolve(previous.model);
    var state = {
      options: options,
      lastFocus: options.trigger || (doc && doc.activeElement) || null,
      period: normalizePeriod(options.period),
      locale: (options.locale) || ((doc && doc.documentElement && doc.documentElement.lang) || "en"),
      storage: options.storage || (root && root.sessionStorage) || null,
      notice: options.notice || null,
      busy: false,
      data: null,
      model: null
    };
    mount.__gbPlanCompareState = state;
    mount.hidden = false;
    mount.innerHTML = "<div class=\"plan-review-panel\" role=\"status\" aria-live=\"polite\">" +
      escapeHtml(translator(options)("cloud-quote-loading", "Loading…")) + "</div>";
    bindPanel(mount);
    return loadIntoMount(mount, state).catch(function (err) {
      if (state.closed || mount.__gbPlanCompareState !== state) return null;
      mount.innerHTML = "<div class=\"plan-review-panel\" role=\"alert\">" +
        escapeHtml("Could not load the plan comparison: " + (err && err.message ? err.message : "error")) + "</div>";
      return null;
    });
  }

  return {
    escapeHtml: escapeHtml,
    canonicalPlanId: canonicalPlanId,
    displayPlanName: displayPlanName,
    publishedOffers: publishedOffers,
    offerMatchesPlan: offerMatchesPlan,
    normalizePeriod: normalizePeriod,
    selectPublishedOffer: selectPublishedOffer,
    availablePeriods: availablePeriods,
    formatMoney: formatMoney,
    formatDate: formatDate,
    formatLimitValue: formatLimitValue,
    formatStorageValue: formatStorageValue,
    deriveStatus: deriveStatus,
    buildModel: buildModel,
    comparisonRows: comparisonRows,
    renderCompareHtml: renderCompareHtml,
    classifyUpgradeError: classifyUpgradeError,
    checkoutHandoffUrl: checkoutHandoffUrl,
    ensureUpgradeKey: ensureUpgradeKey,
    buildUpgradePayload: buildUpgradePayload,
    performUpgrade: performUpgrade,
    fetchPanelData: fetchPanelData,
    openPanel: openPanel,
    closePanel: closePanel
  };
});
