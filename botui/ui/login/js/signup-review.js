/* #4229 — Guided, offline-testable first-time signup review.
 *
 * Progressive enhancement for the existing login-host signup form. It never
 * creates a second auth form, never changes the JSON contract in cloud-auth.js
 * and never stores or copies the password into state/storage/URL. The module
 * can be wired into signup.html by loading it after cloud-auth.js; it also
 * injects its own stylesheet link when the page does not already carry one.
 */
(function (root, factory) {
  var api = factory(root);
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (root) root.GBSignupReview = api;
  if (typeof document !== "undefined" && api && api.autoMount) {
    api.autoMount(document, root);
  }
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : this), function (global) {
  "use strict";

  var STYLESHEET_HREF = "/cloud/css/signup-review.css?v=1";
  var PUBLIC_KEYS = [
    "provider", "offer", "plan", "template", "locale", "embedded",
    "authRequestID", "authRequest", "redirect", "return_to", "ref",
    "campaign", "source", "app"
  ];
  var SUPPORTED_MODES = {
    free: true,
    trial: true,
    paid: true,
    quote: true,
    "private-configurable": true,
    "private-vps": true
  };
  var SUPPORTED_LOCALES = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
  var MAX_BOT_NAME_LEN = 120;
  var MAX_BOT_ADDRESS_LEN = 63;
  var STEP_KEYS = [
    ["signup-review-step-host", "Choose your host and plan"],
    ["signup-review-step-purpose", "What will your bot do?"],
    ["signup-review-step-account", "Create your account"],
    ["signup-review-step-review", "Review and confirm"]
  ];
  var RECOMMENDATION_SPECS = [
    {
      kind: "blank",
      values: ["core/default.gbai", "core/template.gbai"],
      titleKey: "signup-review-rec-blank-title",
      titleFallback: "Blank starter",
      exampleKey: "signup-review-rec-blank-example",
      exampleFallback: "A simple assistant you can teach later"
    },
    {
      kind: "support",
      values: ["sales/helpdesk.gbai", "ai/customer-support-workflow.gbai", "sales/attendance-crm.gbai"],
      titleKey: "signup-review-rec-support-title",
      titleFallback: "Customer support",
      exampleKey: "signup-review-rec-support-example",
      exampleFallback: "Answer common questions and route tickets"
    },
    {
      kind: "sales",
      values: ["sales/sales-pipeline.gbai", "sales/crm.gbai", "sales/sales-deals.gbai"],
      titleKey: "signup-review-rec-sales-title",
      titleFallback: "Sales assistant",
      exampleKey: "signup-review-rec-sales-example",
      exampleFallback: "Qualify leads and track deals"
    },
    {
      kind: "education",
      values: ["education/edu.gbai"],
      titleKey: "signup-review-rec-education-title",
      titleFallback: "Learning assistant",
      exampleKey: "signup-review-rec-education-example",
      exampleFallback: "Answer questions from your course material"
    }
  ];

  function getWin() {
    return (typeof window !== "undefined" && window) || global || {};
  }

  function getLocation(win) {
    try {
      if (win && win.location) return win.location;
    } catch (_) { /* ignore */ }
    return { search: "", pathname: "/signup", origin: "https://login.generalbots.org", hostname: "login.generalbots.org" };
  }

  function normalizeLocale(raw) {
    var value = String(raw == null ? "" : raw).trim().replace(/_/g, "-");
    if (!value) return "en";
    var lower = value.toLowerCase();
    for (var i = 0; i < SUPPORTED_LOCALES.length; i += 1) {
      if (SUPPORTED_LOCALES[i].toLowerCase() === lower) return SUPPORTED_LOCALES[i];
    }
    var base = lower.split("-")[0];
    if (base === "pt") return "pt-BR";
    if (base === "zh") return "zh-CN";
    if (base === "en") return "en";
    for (var j = 0; j < SUPPORTED_LOCALES.length; j += 1) {
      if (SUPPORTED_LOCALES[j].split("-")[0].toLowerCase() === base) return SUPPORTED_LOCALES[j];
    }
    return "en";
  }

  function detectLocale(win) {
    try {
      if (win && win.i18n && typeof win.i18n.getLocale === "function") {
        var fromI18n = win.i18n.getLocale();
        if (fromI18n) return normalizeLocale(fromI18n);
      }
    } catch (_) { /* ignore */ }
    try {
      if (win && win.localStorage) {
        var stored = win.localStorage.getItem("gb-locale");
        if (stored) return normalizeLocale(stored);
      }
    } catch (_) { /* ignore */ }
    try {
      if (win && win.navigator && win.navigator.language) return normalizeLocale(win.navigator.language);
    } catch (_) { /* ignore */ }
    return "en";
  }

  function t(win, key, fallback, params) {
    var value = key;
    try {
      if (win && typeof win.gbT === "function") value = win.gbT(key, fallback, params);
      else if (win && win.i18n && typeof win.i18n.tOr === "function") value = win.i18n.tOr(key, fallback, params);
    } catch (_) { value = key; }
    if (value === null || value === undefined || value === "" || value === key) value = fallback;
    var text = String(value);
    if (params && typeof params === "object") {
      Object.keys(params).forEach(function (name) {
        var replacement = String(params[name]);
        text = text.split("{" + name + "}").join(replacement);
        text = text.split("{$" + name + "}").join(replacement);
      });
    }
    return text;
  }

  function textOf(el) {
    return el && typeof el.textContent === "string" ? el.textContent.replace(/\s+/g, " ").trim() : "";
  }

  function makeEl(doc, tag, className, text) {
    var el = doc.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined && text !== null) el.textContent = String(text);
    return el;
  }

  function setText(el, text) {
    if (!el) return;
    var next = text === undefined || text === null ? "" : String(text);
    if (el.textContent !== next) el.textContent = next;
  }

  function setHidden(el, hidden) {
    if (!el) return;
    if (hidden) {
      el.setAttribute("hidden", "");
      el.hidden = true;
    } else {
      el.removeAttribute("hidden");
      el.hidden = false;
    }
  }

  function setDisabled(el, disabled) {
    if (!el) return;
    var next = !!disabled;
    if (el.disabled !== next) el.disabled = next;
    var hasAttr = typeof el.hasAttribute === "function" ? el.hasAttribute("disabled") : false;
    if (next && !hasAttr) el.setAttribute("disabled", "");
    else if (!next && hasAttr) el.removeAttribute("disabled");
  }

  function closest(el, selector) {
    if (!el) return null;
    if (typeof el.closest === "function") return el.closest(selector);
    var node = el;
    while (node && node.nodeType === 1) {
      if (node.matches && node.matches(selector)) return node;
      node = node.parentElement;
    }
    return null;
  }

  function followingRadioButton(ev, button) {
    if (!ev || !ev.key) return null;
    var parent = button && button.parentElement;
    if (!parent || !parent.querySelectorAll) return null;
    var list = Array.prototype.slice.call(parent.querySelectorAll('[role="radio"]'));
    var index = list.indexOf(button);
    if (index === -1 || list.length < 2) return null;
    if (ev.key === "ArrowRight" || ev.key === "ArrowDown") return list[(index + 1) % list.length];
    if (ev.key === "ArrowLeft" || ev.key === "ArrowUp") return list[(index - 1 + list.length) % list.length];
    if (ev.key === "Home") return list[0];
    if (ev.key === "End") return list[list.length - 1];
    return null;
  }

  function handleRadioKey(ev, button) {
    var next = followingRadioButton(ev, button);
    if (!next) return;
    if (typeof ev.preventDefault === "function") ev.preventDefault();
    if (typeof next.focus === "function") next.focus();
    if (typeof next.click === "function") next.click();
  }

  function ensureStylesheet(doc) {
    if (!doc || !doc.head || !doc.createElement) return;
    var links = doc.querySelectorAll ? doc.querySelectorAll('link[href*="signup-review.css"]') : [];
    if (links && links.length) return;
    var link = doc.createElement("link");
    link.setAttribute("rel", "stylesheet");
    link.setAttribute("href", STYLESHEET_HREF);
    doc.head.appendChild(link);
  }

  /* ── Name policy (mirrors botcloud bot_create/name.rs) ─────────────── */
  function normalizeBotAddress(raw) {
    var lowered = String(raw == null ? "" : raw).trim().toLowerCase();
    var out = "";
    for (var i = 0; i < lowered.length; i += 1) {
      var ch = lowered.charAt(i);
      if ((ch >= "a" && ch <= "z") || (ch >= "0" && ch <= "9") || ch === "_" || ch === ".") {
        out += ch;
      } else if (ch === " " || ch === "-") {
        if (!out || out.charAt(out.length - 1) === "-") continue;
        out += "-";
      }
    }
    while (out.charAt(out.length - 1) === "-") out = out.slice(0, -1);
    return out;
  }

  function deriveBotAddress(raw, email) {
    var trimmed = String(raw == null ? "" : raw).trim();
    var candidate = trimmed || String(email == null ? "" : email).split("@")[0].toLowerCase();
    return normalizeBotAddress(candidate);
  }

  function codePointLength(value) {
    var text = String(value == null ? "" : value);
    if (typeof Array.from === "function") return Array.from(text).length;
    return text.length;
  }

  function isBotAddressTooLong(raw, address) {
    return codePointLength(String(raw == null ? "" : raw).trim()) > MAX_BOT_NAME_LEN ||
      codePointLength(address || "") > MAX_BOT_ADDRESS_LEN;
  }

  /* ── Public query preservation ─────────────────────────────────────── */
  function publicReturnPath(value) {
    if (!value || value.charAt(0) !== "/" || value.charAt(1) === "/") return "";
    if (/[\u0000-\u001f\u007f\\]/.test(value)) return "";
    var base;
    var target;
    try {
      base = new URL("https://cloud.invalid/");
      target = new URL(value, base);
    } catch (_) { return ""; }
    if (target.origin !== base.origin) return "";
    if (target.pathname.charAt(0) !== "/" || target.pathname.charAt(1) === "/") return "";
    var out = new URLSearchParams();
    var seen = {};
    target.searchParams.forEach(function (field, key) {
      if (seen[key]) return;
      var allowed = false;
      if (/^(provider|offer|plan|template|locale|embedded|ref|campaign|source)$/.test(key)) {
        allowed = !!field && field.length <= 512 &&
          !/[\u0000-\u001f\u007f\\]/.test(field);
      } else if (key === "new" && target.pathname === "/dashboard") {
        allowed = field === "bot";
      } else if (/^(app|project|bot|run_id|vibe)$/.test(key) && target.pathname === "/suite/desktop.html") {
        allowed = !!field && field.length <= 160 && /^[A-Za-z0-9._:-]+$/.test(field);
      }
      if (allowed) {
        seen[key] = true;
        out.set(key, field);
      }
    });
    var query = out.toString();
    return target.pathname + (query ? "?" + query : "");
  }

  function sanitizePublicQuery(search) {
    var source;
    try { source = new URLSearchParams(String(search || "")); } catch (_) { return ""; }
    var out = new URLSearchParams();
    PUBLIC_KEYS.forEach(function (key) {
      if (!source.has(key)) return;
      var value = source.get(key) || "";
      if (!value || value.length > 512) return;
      if (/[\u0000-\u001f\u007f\\]/.test(value)) return;
      if (key === "redirect" || key === "return_to") {
        if (value.charAt(0) !== "/" || value.charAt(1) === "/") return;
        value = publicReturnPath(value);
        if (!value) return;
      }
      out.set(key, value);
    });
    return out.toString();
  }

  function preservePublicQuery(href, search) {
    var base = String(href || "/");
    var query = sanitizePublicQuery(search);
    if (!query) return base;
    var hashIndex = base.indexOf("#");
    var hash = hashIndex === -1 ? "" : base.slice(hashIndex);
    var beforeHash = hashIndex === -1 ? base : base.slice(0, hashIndex);
    var cut = beforeHash.indexOf("?");
    var path = cut === -1 ? beforeHash : beforeHash.slice(0, cut);
    var params = new URLSearchParams(cut === -1 ? "" : beforeHash.slice(cut + 1));
    new URLSearchParams(query).forEach(function (value, key) {
      params.set(key, value);
    });
    return path + "?" + params.toString() + hash;
  }

  /* ── Offers ────────────────────────────────────────────────────────── */
  function normalizePlanId(plan) {
    var value = String(plan == null ? "" : plan).trim().toLowerCase();
    if (value === "standard") return "shared";
    if (value === "private" || value === "private-server") return "private-cloud";
    return value;
  }

  function normalizeMode(raw, plan) {
    var mode = String(raw == null ? "" : raw).trim().toLowerCase();
    if (!mode) return null;
    if (mode === "quote-only" || mode === "request-quote" || mode === "get-quote") mode = "quote";
    if (mode === "free-trial" || mode === "start-trial") mode = "trial";
    if (mode === "order" || mode === "checkout" || mode === "standard" || mode === "subscription") mode = "paid";
    if (mode === "private-config" || mode === "configurable" || mode === "configure" || mode === "private" || mode === "private-cloud") mode = "private-configurable";
    if (mode === "vps" || mode === "private-server" || mode === "private-cloud-vps") mode = "private-vps";
    if (SUPPORTED_MODES[mode]) return mode;
    return null;
  }

  /* #4653 — public signup never self-starts a Standard trial. Trials require
   * a verified identity plus a trial voucher or paid checkout (#4650). */
  function publicSignupMode(plan, mode) {
    if (normalizePlanId(plan) === "shared" && mode === "trial") return "paid";
    return mode;
  }

  function parsePriceAndPeriod(priceText) {
    var text = String(priceText == null ? "" : priceText).trim();
    var match = /^(.*?)(\s*\/\s*[A-Za-z]+)$/.exec(text);
    if (match) return { price: match[1].trim(), period: match[2].trim() };
    return { price: text, period: "" };
  }

  function includedList(offer) {
    if (!offer) return [];
    var value = offer.included;
    if (Array.isArray(value)) return value.map(function (item) { return String(item); }).filter(Boolean);
    if (value === undefined || value === null || value === "") return [];
    return [String(value)];
  }

  function includedText(offer) {
    return includedList(offer).join(", ");
  }

  function trialTermFromText(text) {
    var match = /\d+\s*[- ]?\s*days?[^,.;]*trial/i.exec(String(text || ""));
    if (match) return match[0].trim();
    return "";
  }

  function trialLengthFromOffer(offer, win) {
    if (!offer) return "";
    if (offer.trialLabel) return String(offer.trialLabel);
    if (offer.trialDays !== null && offer.trialDays !== undefined && offer.trialDays !== "" && !isNaN(Number(offer.trialDays))) {
      return t(win, "signup-review-trial-length", "{count}-day", { count: offer.trialDays });
    }
    var haystack = String(offer.trialEndRule || "") + " " + includedText(offer);
    var match = /(\d+)\s*[- ]?\s*(?:day|days|día|días|dia|dias|tag|tage|jour|jours|giorno|giorni|日|일|день|дня|дней)/i.exec(haystack);
    return match ? match[0].trim() : "";
  }

  function actionKind(offer) {
    if (!offer) return "free";
    var plan = normalizePlanId(offer.plan);
    var explicit = publicSignupMode(plan, normalizeMode(offer.mode, offer.plan));
    if (explicit) return explicit;
    if (plan === "free") return "free";
    if (plan === "shared") return "paid";
    if (plan === "private-cloud") return "quote";
    return "paid";
  }

  function actionPresentation(offer, opts) {
    opts = opts || {};
    var win = opts.win || getWin();
    var kind = actionKind(offer);
    var trial = trialLengthFromOffer(offer, win);
    var cta;
    var busy;
    var help;
    var consequence;
    if (kind === "free") {
      cta = t(win, "signup-review-cta-free", "Create free account");
      busy = t(win, "signup-review-busy-free", "Creating your free account…");
      help = t(win, "signup-review-help-free", "No billing details are needed for Free.");
      consequence = t(win, "signup-review-consequence-free", "Account created now; nothing to pay.");
    } else if (kind === "trial") {
      cta = trial
        ? t(win, "signup-review-cta-trial", "Start {trial} trial", { trial: trial })
        : t(win, "signup-review-cta-trial-generic", "Start trial");
      busy = t(win, "signup-review-busy-trial", "Starting your trial…");
      help = t(win, "signup-review-help-trial", "The trial starts after your account is created; the trial end rule above applies before any renewal.");
      consequence = t(win, "signup-review-consequence-trial", "Starts the specified trial; renewal follows the trial end rule shown above.");
    } else if (kind === "paid") {
      cta = t(win, "signup-review-cta-paid", "Review paid order");
      busy = t(win, "signup-review-busy-paid", "Preparing your paid order…");
      var standardTrialBlocked = !!(offer && (offer.trialRequiresCheckout ||
        (normalizePlanId(offer.plan) === "shared" && normalizeMode(offer.mode, offer.plan) === "trial")));
      if (standardTrialBlocked) {
        help = t(win, "signup-review-help-standard-trial", "Standard trials are not self-service: they need a verified identity plus a trial voucher or paid checkout.");
        consequence = help;
      } else {
        help = t(win, "signup-review-help-paid", "You will review the paid order before any charge is taken.");
        consequence = t(win, "signup-review-consequence-paid", "Paid order review before payment; no charge is taken yet.");
      }
    } else if (kind === "quote") {
      cta = t(win, "signup-review-cta-quote", "Request a quote");
      busy = t(win, "signup-review-busy-quote", "Requesting your quote…");
      help = t(win, "signup-review-help-quote", "This requests a quote only. No payment is taken and no server is purchased or provisioned now.");
      consequence = t(win, "signup-review-consequence-quote", "Quote request only; no immediate purchase or VPS provisioning.");
    } else if (kind === "private-configurable") {
      cta = t(win, "signup-review-cta-private-config", "Continue to configure Private Cloud");
      busy = t(win, "signup-review-busy-private-config", "Saving your configuration…");
      help = t(win, "signup-review-help-private-config", "Next you will configure Private Cloud and confirm the price before any purchase.");
      consequence = t(win, "signup-review-consequence-private-config", "Configuration next; no charge or provisioning until you confirm.");
    } else {
      cta = t(win, "signup-review-cta-private-vps", "Continue to VPS configuration");
      busy = t(win, "signup-review-busy-private-vps", "Saving your VPS configuration…");
      help = t(win, "signup-review-help-private-vps", "After creating your account you will configure and purchase a VPS. No VPS is provisioned now.");
      consequence = t(win, "signup-review-consequence-private-vps", "VPS configuration and purchase happen after account creation; no charge now.");
    }
    return {
      kind: kind,
      cta: cta,
      busy: busy,
      retry: t(win, "signup-review-retry", "Try again: {action}", { action: cta }),
      help: help,
      consequence: consequence,
      summary: consequence
    };
  }

  function resolveOfferFields(offer, win) {
    win = win || getWin();
    var kind = actionKind(offer);
    var price = offer && offer.price ? String(offer.price) : "";
    var period = offer && offer.period ? String(offer.period) : "";
    var due = offer && offer.amountDueNow ? String(offer.amountDueNow) : "";
    if (!due) {
      if (kind === "free") due = t(win, "signup-review-nothing-due", "Nothing due now");
      else if (kind === "paid") {
        if (price) due = price + (period && period.charAt(0) === "/" ? period : (period ? " " + period : ""));
        else due = t(win, "signup-review-paid-due", "Due when you confirm the paid order");
      } else due = t(win, "signup-review-no-payment-now", "No payment now");
    }
    var renewal = offer && offer.renewalBasis ? String(offer.renewalBasis) : "";
    if (!renewal) {
      if (kind === "free") renewal = t(win, "signup-review-renewal-free", "Free plan — no renewal charge");
      else if (kind === "trial") renewal = t(win, "signup-review-renewal-trial", "Renews at the plan price after the trial unless cancelled");
      else if (kind === "paid") renewal = t(win, "signup-review-renewal-paid", "Renews at the price shown each billing period");
      else if (kind === "quote") renewal = t(win, "signup-review-renewal-quote", "No subscription until you approve a quote");
      else if (kind === "private-configurable") renewal = t(win, "signup-review-renewal-config", "Price and billing are confirmed after configuration");
      else renewal = t(win, "signup-review-renewal-vps", "VPS purchase and renewal are confirmed during configuration");
    }
    var trialEnd = offer && offer.trialEndRule ? String(offer.trialEndRule) : "";
    if (kind === "trial" && !trialEnd) {
      trialEnd = t(win, "signup-review-trial-end-default", "Trial ends according to the terms shown before you start");
    }
    var included = includedList(offer);
    if (!included.length) included = [t(win, "signup-review-included-none", "Details confirmed before you continue")];
    return {
      seller: (offer && offer.seller) || (win && win.GB_SIGNUP_SELLER) || "General Bots",
      tier: (offer && offer.tier) || (offer && offer.plan) || "",
      price: price || t(win, "signup-review-not-stated", "Not stated"),
      period: period || t(win, "signup-review-not-stated", "Not stated"),
      trialEndRule: trialEnd,
      amountDueNow: due,
      renewalBasis: renewal,
      included: included,
      availability: (offer && offer.availability) || "available"
    };
  }

  function readConfig(win) {
    win = win || {};
    var reviewConfig = (win && win.GB_SIGNUP_REVIEW_CONFIG) || {};
    var offers = reviewConfig.offers;
    if (!offers && win && win.GB_SIGNUP_OFFERS) offers = win.GB_SIGNUP_OFFERS;
    if (offers && !Array.isArray(offers) && Array.isArray(offers.offers)) offers = offers.offers;
    var takenNames = reviewConfig.takenNames || reviewConfig.taken_names || (win && win.GB_SIGNUP_TAKEN_NAMES) || [];
    if (!Array.isArray(takenNames)) takenNames = [];
    var recommendations = reviewConfig.recommendations || (win && win.GB_SIGNUP_RECOMMENDATIONS) || null;
    if (recommendations && !Array.isArray(recommendations) && Array.isArray(recommendations.recommendations)) {
      recommendations = recommendations.recommendations;
    }
    return {
      offers: Array.isArray(offers) ? offers : null,
      seller: reviewConfig.seller || (win && win.GB_SIGNUP_SELLER) || "",
      takenNames: takenNames,
      privateConfigurable: !!(reviewConfig.privateConfigurable || reviewConfig.private_configurable),
      recommendations: Array.isArray(recommendations) ? recommendations : null,
      nameAvailability: typeof reviewConfig.nameAvailability === "function" ? reviewConfig.nameAvailability : null
    };
  }

  function derivePlanBases(doc, win, config) {
    config = config || readConfig(win);
    var bases = {};
    var radios = doc.querySelectorAll ? doc.querySelectorAll('input[name="plan"]') : [];
    Array.prototype.forEach.call(radios, function (input) {
      var plan = normalizePlanId(input.value);
      if (!plan || bases[plan]) return;
      var card = closest(input, ".plan-option");
      var name = textOf(card && card.querySelector(".plan-option-name")) || plan;
      var priceRaw = textOf(card && card.querySelector(".plan-option-price"));
      var desc = textOf(card && card.querySelector(".plan-option-desc"));
      var parsed = parsePriceAndPeriod(priceRaw);
      bases[plan] = {
        plan: plan,
        seller: config.seller || (win && win.GB_SIGNUP_SELLER) || "General Bots",
        tier: name,
        price: parsed.price,
        period: parsed.period,
        included: desc ? [desc] : [],
        trialTerms: trialTermFromText(desc) || (/trial/i.test(desc) ? desc : ""),
        availability: "available"
      };
    });
    return bases;
  }

  function normalizeOffer(raw, index, defaults) {
    if (!raw || typeof raw !== "object") return null;
    defaults = defaults || {};
    var fallback = defaults.fallback || {};
    var plan = normalizePlanId(raw.plan || raw.plan_id || raw.planId || fallback.plan || "");
    if (!plan) return null;
    var explicit = raw.mode !== undefined && raw.mode !== null && raw.mode !== ""
      ? raw.mode
      : (raw.action !== undefined && raw.action !== null && raw.action !== "" ? raw.action : "");
    var mode;
    if (explicit) {
      mode = normalizeMode(explicit, plan);
      if (!mode) return null;
    } else if (plan === "free") {
      mode = "free";
    } else if (plan === "shared") {
      mode = (raw.trialDays !== undefined && raw.trialDays !== null && raw.trialDays !== "") ||
        (raw.trial_days !== undefined && raw.trial_days !== null && raw.trial_days !== "") ||
        raw.trial || raw.trialEndRule || raw.trial_end_rule ? "trial" : "paid";
    } else if (plan === "private-cloud") {
      mode = (raw.privateConfigurable || raw.private_configurable || raw.configurable || raw.vps || raw.purchase)
        ? "private-configurable" : "quote";
    } else {
      return null;
    }
    var trialRequiresCheckout = plan === "shared" &&
      (mode === "trial" || raw.trialRequiresCheckout === true || raw.trial_requires_checkout === true);
    if (trialRequiresCheckout) mode = "paid";
    var rawPrice = raw.price || raw.price_display || raw.priceDisplay || "";
    var price = rawPrice !== "" ? String(rawPrice) : (fallback.price || "");
    var period = raw.period || raw.billing_period || raw.billingPeriod || fallback.period || "";
    if (price && !period && rawPrice !== "") {
      var parsed = parsePriceAndPeriod(price);
      if (parsed.period) {
        price = parsed.price;
        period = parsed.period;
      }
    }
    var trialDays = raw.trialDays !== undefined ? raw.trialDays : raw.trial_days;
    if (trialDays === undefined || trialDays === null) trialDays = null;
    var trialLabel = raw.trialLabel || raw.trial_label || "";
    var trialEndRule = raw.trialEndRule || raw.trial_end_rule || raw.trial_end || "";
    if (mode !== "trial") {
      trialDays = null;
      trialLabel = "";
      trialEndRule = "";
    }
    var includedRaw = raw.included !== undefined ? raw.included
      : (raw.includes !== undefined ? raw.includes
        : (raw.features !== undefined ? raw.features
          : (raw.description !== undefined ? raw.description : fallback.included)));
    var included;
    if (Array.isArray(includedRaw)) included = includedRaw.map(function (item) { return String(item); }).filter(Boolean);
    else if (includedRaw === undefined || includedRaw === null || includedRaw === "") included = [];
    else included = [String(includedRaw)];
    var availability = "available";
    if (raw.capacity === false || raw.at_capacity || raw.atCapacity || raw.full) availability = "capacity";
    else if (raw.available === false || String(raw.availability || raw.status || "").toLowerCase() === "unavailable" ||
      String(raw.availability || raw.status || "").toLowerCase() === "sold_out" ||
      String(raw.availability || raw.status || "").toLowerCase() === "disabled") availability = "unavailable";
    else if (String(raw.availability || raw.status || "").toLowerCase() === "capacity" ||
      String(raw.availability || raw.status || "").toLowerCase() === "full" ||
      String(raw.availability || raw.status || "").toLowerCase() === "at_capacity") availability = "capacity";
    var id = String(raw.id || raw.handle || raw.offer || (plan + "-" + mode + (index ? "-" + index : "")));
    var provider = String(raw.provider || raw.provider_slug || raw.providerSlug || raw.seller_slug || "");
    return {
      id: id,
      handle: raw.handle || id,
      plan: plan,
      mode: mode,
      trialRequiresCheckout: trialRequiresCheckout,
      seller: String(raw.seller || raw.seller_name || raw.sellerName || defaults.seller || fallback.seller || "General Bots"),
      provider: provider,
      tier: String(raw.tier || raw.name || raw.display_name || fallback.tier || plan),
      price: price,
      period: period,
      trialDays: trialDays,
      trialLabel: trialLabel,
      trialEndRule: trialEndRule,
      amountDueNow: raw.amountDueNow || raw.amount_due_now || "",
      renewalBasis: raw.renewalBasis || raw.renewal_basis || "",
      included: included,
      availability: availability
    };
  }

  function deriveOffersFromDom(doc, win, bases, config) {
    config = config || readConfig(win);
    bases = bases || derivePlanBases(doc, win, config);
    var offers = [];
    function add(raw) {
      var offer = normalizeOffer(raw, offers.length, { seller: config.seller, fallback: bases[normalizePlanId(raw.plan)] || {} });
      if (offer) offers.push(offer);
    }
    if (bases.free) add({ id: "free", plan: "free", mode: "free" });
    if (bases.shared) {
      var shared = bases.shared;
      if (shared.trialTerms) {
        add({ id: "shared-paid", plan: "shared", mode: "paid", trialRequiresCheckout: true });
      } else {
        add({ id: "shared-paid", plan: "shared", mode: "paid" });
      }
    }
    if (bases["private-cloud"]) {
      add({ id: "private-cloud-quote", plan: "private-cloud", mode: "quote" });
      if (config.privateConfigurable) add({ id: "private-cloud-configurable", plan: "private-cloud", mode: "private-configurable" });
    }
    return offers;
  }

  function buildOffers(doc, win, config) {
    win = win || getWin();
    config = config || readConfig(win);
    var bases = derivePlanBases(doc, win, config);
    var offers = [];
    if (config.offers) {
      config.offers.forEach(function (raw, index) {
        var plan = normalizePlanId(raw && (raw.plan || raw.plan_id || raw.planId));
        var fallback = bases[plan] || {};
        var normalized = normalizeOffer(raw, index, { seller: config.seller || fallback.seller || "", fallback: fallback });
        if (normalized) offers.push(normalized);
      });
    }
    if (!offers.length) offers = deriveOffersFromDom(doc, win, bases, config);
    return offers;
  }

  /* ── Validation helpers shared with the offline test ───────────────── */
  function validEmail(value) {
    return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(String(value || "").trim());
  }

  function validateAccount(doc) {
    var nameInput = doc.getElementById("signup-name");
    var emailInput = doc.getElementById("signup-email");
    var passwordInput = doc.getElementById("signup-password");
    if (nameInput && !String(nameInput.value || "").trim()) {
      return {
        key: "signup-review-error-name",
        fallback: "Enter your name.",
        target: "signup-name",
        step: 2
      };
    }
    if (emailInput && !validEmail(emailInput.value)) {
      return {
        key: "signup-review-error-email",
        fallback: "Enter a valid email address.",
        target: "signup-email",
        step: 2
      };
    }
    if (passwordInput && String(passwordInput.value || "").length < 8) {
      return {
        key: "signup-review-error-password",
        fallback: "Use a password with at least 8 characters.",
        target: "signup-password",
        step: 2
      };
    }
    return null;
  }

  function isValidElement(el) {
    return !!(el && el.nodeType === 1);
  }

  function autoMount(doc, win) {
    win = win || getWin();
    if (!doc || !doc.getElementById) return null;
    if (!doc.getElementById("signup-form")) return null;
    if (win && win.__gbSignupReview && win.__gbSignupReview.form === doc.getElementById("signup-form")) {
      return win.__gbSignupReview;
    }
    var boot = function () {
      if (win && win.__gbSignupReview) return win.__gbSignupReview;
      var controller = mount(doc, win);
      if (controller && win) win.__gbSignupReview = controller;
      return controller;
    };
    if (doc.readyState === "loading" && typeof doc.addEventListener === "function") {
      doc.addEventListener("DOMContentLoaded", boot);
      return null;
    }
    return boot();
  }

  function mount(doc, win, options) {
    win = win || getWin();
    options = options || {};
    if (!doc || !doc.getElementById) return null;
    var existing = doc.getElementById("signup-form");
    if (!existing) return null;
    if (win && win.__gbSignupReview && win.__gbSignupReview.form === existing) return win.__gbSignupReview;

    var form = existing;
    var btn = doc.getElementById("signup-btn");
    var nameInput = doc.getElementById("signup-name");
    var botInput = doc.getElementById("signup-botname");
    var emailInput = doc.getElementById("signup-email");
    var passwordInput = doc.getElementById("signup-password");
    var templateSelect = doc.getElementById("bot-template");
    var planChooser = doc.getElementById("plan-chooser");
    var privateInfo = doc.getElementById("private-server-info");
    if (!nameInput || !botInput || !emailInput || !passwordInput) return null;

    ensureStylesheet(doc);
    form.setAttribute("novalidate", "");
    if (doc.body && doc.body.classList) doc.body.classList.add("signup-review-page");
    var card = closest(form, ".card");
    if (card && card.classList) card.classList.add("signup-review-card");

    var config = readConfig(win);
    var location = getLocation(win);
    var queryParams;
    try { queryParams = new URLSearchParams(String(location.search || "")); }
    catch (_) { queryParams = new URLSearchParams(""); }

    var state = {
      step: 0,
      offers: buildOffers(doc, win, config),
      offerId: null,
      plan: "free",
      preselected: false,
      offerEditing: true,
      missingOffer: false,
      template: "",
      templateQuery: "",
      locale: normalizeLocale(queryParams.get("locale") || detectLocale(win)),
      busy: false,
      retry: false,
      error: null,
      takenNames: config.takenNames.map(function (item) { return normalizeBotAddress(String(item)); }).filter(Boolean),
      config: config
    };

    /* Initial template from ?template=, else the select's selected/first option. */
    function optionValues() {
      if (!templateSelect || !templateSelect.querySelectorAll) return [];
      var out = [];
      Array.prototype.forEach.call(templateSelect.querySelectorAll("option"), function (option) {
        if (option.value) out.push(option.value);
      });
      return out;
    }
    function initialSelectValue() {
      if (!templateSelect) return "";
      var values = optionValues();
      if (templateSelect.value && values.indexOf(templateSelect.value) !== -1) return templateSelect.value;
      var selected = templateSelect.querySelectorAll ? templateSelect.querySelectorAll("option[selected]") : [];
      if (selected && selected.length && selected[0].value) return selected[0].value;
      return values.length ? values[0] : "";
    }
    var queryTemplate = queryParams.get("template") || "";
    if (queryTemplate && optionValues().indexOf(queryTemplate) !== -1) state.template = queryTemplate;
    else state.template = initialSelectValue();

    function findOffer(id) {
      for (var i = 0; i < state.offers.length; i += 1) {
        if (state.offers[i].id === id || state.offers[i].handle === id) return state.offers[i];
      }
      return null;
    }
    function firstOfferForPlan(plan) {
      var normalized = normalizePlanId(plan);
      for (var i = 0; i < state.offers.length; i += 1) {
        if (state.offers[i].plan === normalized) return state.offers[i];
      }
      return null;
    }
    function currentOffer() {
      var found = state.offerId ? findOffer(state.offerId) : null;
      if (found) return found;
      var byPlan = firstOfferForPlan(state.plan);
      if (byPlan) return byPlan;
      return state.offers.length ? state.offers[0] : null;
    }

    /* Initial offer from ?offer= / ?plan= / provider, else the checked radio. */
    var queryOffer = queryParams.get("offer") || "";
    var queryPlan = queryParams.get("plan") || "";
    var queryProvider = queryParams.get("provider") || "";
    var checkedInput = null;
    Array.prototype.forEach.call(doc.querySelectorAll('input[name="plan"]'), function (input) {
      if (input.checked && !checkedInput) checkedInput = input;
    });
    var selectedByQuery = null;
    if (queryOffer) {
      selectedByQuery = findOffer(queryOffer);
      // #4227 — a seller-scoped storefront offer is resolved by the mounted
      // signup-storefront directory; it must not be reported unavailable by
      // the legacy General Bots plan list before that catalogue loads.
      if (!selectedByQuery && !queryProvider) state.missingOffer = true;
    }
    if (!selectedByQuery && queryPlan) {
      selectedByQuery = firstOfferForPlan(queryPlan);
      if (!selectedByQuery && normalizePlanId(queryPlan)) state.missingOffer = true;
    }
    if (!selectedByQuery && queryProvider) {
      for (var p = 0; p < state.offers.length; p += 1) {
        if (state.offers[p].provider === queryProvider) {
          selectedByQuery = state.offers[p];
          break;
        }
      }
    }
    if (!selectedByQuery && checkedInput) selectedByQuery = firstOfferForPlan(checkedInput.value);
    if (!selectedByQuery && state.offers.length) selectedByQuery = state.offers[0];
    if (selectedByQuery) {
      state.offerId = selectedByQuery.id;
      state.plan = selectedByQuery.plan;
    } else {
      state.plan = normalizePlanId(checkedInput && checkedInput.value) || "free";
    }
    state.preselected = !!selectedByQuery || (!!queryPlan && !queryProvider && !queryOffer);
    state.offerEditing = !state.preselected;
    if (state.missingOffer) {
      state.offerId = null;
    }

    /* ── Build wizard DOM by moving, never recreating, the auth fields ── */
    var wizard = makeEl(doc, "div", "signup-review");
    wizard.setAttribute("data-signup-review", "");
    form.insertBefore(wizard, form.firstChild || null);

    var progress = makeEl(doc, "ol", "signup-review-steps");
    progress.setAttribute("aria-label", t(win, "signup-review-progress-label", "Signup steps"));
    wizard.appendChild(progress);
    var progressItems = STEP_KEYS.map(function (pair, index) {
      var li = makeEl(doc, "li", "signup-review-step-item");
      var label = makeEl(doc, "span", "signup-review-step-label", "");
      li.appendChild(label);
      progress.appendChild(li);
      return { el: li, label: label, index: index };
    });

    var errorSummary = makeEl(doc, "div", "signup-review-errors");
    errorSummary.id = "signup-review-error-summary";
    errorSummary.setAttribute("role", "alert");
    errorSummary.setAttribute("aria-live", "assertive");
    errorSummary.setAttribute("tabindex", "-1");
    setHidden(errorSummary, true);
    wizard.appendChild(errorSummary);

    function makeStep(index, sectionId) {
      var section = makeEl(doc, "section", "signup-review-step");
      section.id = sectionId;
      section.setAttribute("data-step", String(index));
      if (section.classList) section.classList.add("is-hidden");
      setHidden(section, true);
      var heading = makeEl(doc, "h2", "signup-review-heading", "");
      heading.id = sectionId + "-heading";
      heading.setAttribute("tabindex", "-1");
      section.setAttribute("aria-labelledby", heading.id);
      section.appendChild(heading);
      wizard.appendChild(section);
      return { section: section, heading: heading, index: index };
    }
    var step0 = makeStep(0, "signup-review-step-host");
    var step1 = makeStep(1, "signup-review-step-purpose");
    var step2 = makeStep(2, "signup-review-step-account");
    var step3 = makeStep(3, "signup-review-step-review");

    /* Step 0 — host/offer */
    var offerSummary = makeEl(doc, "div", "signup-offer-summary-wrap");
    offerSummary.id = "signup-offer-summary";
    step0.section.appendChild(offerSummary);
    var offerGrid = makeEl(doc, "div", "signup-offer-grid");
    offerGrid.id = "signup-offer-grid";
    if (planChooser) offerGrid.appendChild(planChooser);
    step0.section.appendChild(offerGrid);
    var offerErrorHelp = makeEl(doc, "p", "form-help signup-offer-help");
    setText(offerErrorHelp, t(win, "signup-review-offer-help", "Seller, price, trial rules and renewal terms are shown with each option."));
    step0.section.appendChild(offerErrorHelp);
    var step0Actions = makeEl(doc, "div", "signup-review-actions");
    var step0Next = makeEl(doc, "button", "btn signup-review-next");
    step0Next.setAttribute("type", "button");
    step0Actions.appendChild(step0Next);
    step0.section.appendChild(step0Actions);

    /* Step 1 — bot purpose + template chooser */
    var botGroup = closest(botInput, ".form-group");
    var purposeBotWrap = makeEl(doc, "div", "signup-review-bot-fields");
    if (botGroup) {
      var oldBotRow = botGroup.parentElement;
      purposeBotWrap.appendChild(botGroup);
      if (oldBotRow && oldBotRow.classList && oldBotRow.classList.contains("form-row") &&
        oldBotRow.children && oldBotRow.children.length === 0) oldBotRow.remove();
    } else {
      purposeBotWrap.appendChild(botInput);
    }
    var botNameHelp = makeEl(doc, "p", "form-help");
    botNameHelp.id = "signup-bot-name-help";
    botNameHelp.textContent = t(win, "signup-review-bot-name-help", "This is the name people see.");
    var botGroupParent = botGroup || purposeBotWrap;
    botGroupParent.appendChild(botNameHelp);
    var botAddress = makeEl(doc, "div", "signup-bot-address");
    botAddress.id = "signup-bot-address";
    var botAddressLabel = makeEl(doc, "span", "signup-review-field-label");
    botAddressLabel.textContent = t(win, "signup-review-address-label", "Bot address");
    var botAddressValue = makeEl(doc, "output", "signup-bot-address-value", "—");
    botAddressValue.id = "signup-bot-address-value";
    botAddressValue.setAttribute("for", "signup-botname");
    var botAddressStatus = makeEl(doc, "p", "form-help signup-bot-address-status");
    botAddressStatus.id = "signup-bot-address-status";
    botAddressStatus.setAttribute("role", "status");
    botAddressStatus.setAttribute("aria-live", "polite");
    botAddress.appendChild(botAddressLabel);
    botAddress.appendChild(botAddressValue);
    botAddress.appendChild(botAddressStatus);
    purposeBotWrap.appendChild(botAddress);
    step1.section.appendChild(purposeBotWrap);

    var optionsSection = makeEl(doc, "section", "signup-options");
    optionsSection.setAttribute("aria-labelledby", step1.heading.id);
    var recommendedHeading = makeEl(doc, "h3", "signup-review-subheading", "");
    recommendedHeading.id = "signup-review-recommended-heading";
    optionsSection.appendChild(recommendedHeading);
    var recommendations = makeEl(doc, "div", "signup-template-grid");
    recommendations.id = "signup-template-recommendations";
    recommendations.setAttribute("role", "radiogroup");
    recommendations.setAttribute("aria-labelledby", recommendedHeading.id);
    optionsSection.appendChild(recommendations);
    var allLabel = makeEl(doc, "label", "signup-review-field-label");
    allLabel.setAttribute("for", "find-template");
    optionsSection.appendChild(allLabel);
    var searchInput = makeEl(doc, "input", "form-input signup-template-search");
    searchInput.id = "find-template";
    searchInput.setAttribute("type", "search");
    searchInput.setAttribute("name", "q");
    searchInput.setAttribute("autocomplete", "off");
    searchInput.setAttribute("aria-controls", "template-results");
    optionsSection.appendChild(searchInput);
    var templateCount = makeEl(doc, "p", "signup-template-count");
    templateCount.id = "template-count";
    templateCount.setAttribute("role", "status");
    templateCount.setAttribute("aria-live", "polite");
    optionsSection.appendChild(templateCount);
    var templateResults = makeEl(doc, "div", "signup-template-grid");
    templateResults.id = "template-results";
    templateResults.setAttribute("role", "radiogroup");
    templateResults.setAttribute("aria-labelledby", "signup-review-all-templates-heading");
    var allResultsHeading = makeEl(doc, "h3", "signup-review-subheading", "");
    allResultsHeading.id = "signup-review-all-templates-heading";
    optionsSection.appendChild(allResultsHeading);
    optionsSection.appendChild(templateResults);
    step1.section.appendChild(optionsSection);

    var nativeTemplateGroup = templateSelect ? closest(templateSelect, ".form-group") : null;
    if (nativeTemplateGroup) {
      step1.section.appendChild(nativeTemplateGroup);
      nativeTemplateGroup.classList.add("signup-review-native-template");
      setHidden(nativeTemplateGroup, true);
    }
    var step1Actions = makeEl(doc, "div", "signup-review-actions");
    var step1Back = makeEl(doc, "button", "btn-secondary signup-review-back");
    step1Back.setAttribute("type", "button");
    var step1Next = makeEl(doc, "button", "btn signup-review-next");
    step1Next.setAttribute("type", "button");
    step1Actions.appendChild(step1Back);
    step1Actions.appendChild(step1Next);
    step1.section.appendChild(step1Actions);

    /* Step 2 — account (existing fields moved intact; password never rerendered) */
    var freeNoBilling = makeEl(doc, "p", "signup-review-note");
    freeNoBilling.id = "signup-free-no-billing";
    step2.section.appendChild(freeNoBilling);
    var accountFields = makeEl(doc, "div", "signup-review-account-fields");
    var nameGroup = closest(nameInput, ".form-group");
    var emailGroup = closest(emailInput, ".form-group");
    var passwordGroup = closest(passwordInput, ".form-group");
    [nameGroup, emailGroup, passwordGroup].forEach(function (group) {
      if (!group) return;
      var row = group.parentElement;
      accountFields.appendChild(group);
      if (row && row.classList && row.classList.contains("form-row") && row.children && row.children.length === 0) row.remove();
    });
    if (!nameGroup) accountFields.appendChild(nameInput);
    if (!emailGroup) accountFields.appendChild(emailInput);
    if (!passwordGroup) accountFields.appendChild(passwordInput);

    var emailHelp = makeEl(doc, "p", "form-help");
    emailHelp.id = "signup-email-help";
    emailHelp.textContent = t(win, "signup-review-email-help", "We will send account and verification messages here.");
    if (emailGroup) emailGroup.appendChild(emailHelp);
    else accountFields.appendChild(emailHelp);
    if (!emailInput.getAttribute("autocomplete")) emailInput.setAttribute("autocomplete", "email");
    if (!emailInput.getAttribute("inputmode")) emailInput.setAttribute("inputmode", "email");
    if (!emailInput.getAttribute("autocapitalize")) emailInput.setAttribute("autocapitalize", "none");
    if (!emailInput.getAttribute("spellcheck")) emailInput.setAttribute("spellcheck", "false");
    if (!nameInput.getAttribute("autocomplete")) nameInput.setAttribute("autocomplete", "name");
    emailInput.setAttribute("aria-describedby", "signup-email-help");

    var passwordHelp = makeEl(doc, "p", "form-help");
    passwordHelp.id = "signup-password-help";
    passwordHelp.textContent = t(win, "signup-review-password-help", "Use at least 8 characters.");
    var passwordWrap;
    var passwordToggle;
    if (passwordGroup) {
      passwordWrap = makeEl(doc, "div", "signup-password-wrap");
      passwordGroup.insertBefore(passwordWrap, passwordInput);
      passwordGroup.removeChild(passwordInput);
      passwordWrap.appendChild(passwordInput);
      passwordToggle = makeEl(doc, "button", "signup-password-toggle");
      passwordToggle.id = "signup-password-toggle";
      passwordToggle.setAttribute("type", "button");
      passwordToggle.setAttribute("aria-controls", "signup-password");
      passwordToggle.setAttribute("aria-pressed", "false");
      passwordWrap.appendChild(passwordToggle);
      passwordGroup.appendChild(passwordHelp);
    } else {
      accountFields.appendChild(passwordHelp);
    }
    passwordInput.setAttribute("autocomplete", "new-password");
    passwordInput.setAttribute("aria-describedby", "signup-password-help");
    if (!passwordGroup) accountFields.appendChild(passwordInput);

    step2.section.appendChild(accountFields);
    var step2Actions = makeEl(doc, "div", "signup-review-actions");
    var step2Back = makeEl(doc, "button", "btn-secondary signup-review-back");
    step2Back.setAttribute("type", "button");
    var step2Next = makeEl(doc, "button", "btn signup-review-next");
    step2Next.setAttribute("type", "button");
    step2Actions.appendChild(step2Back);
    step2Actions.appendChild(step2Next);
    step2.section.appendChild(step2Actions);

    /* Step 3 — review */
    var reviewSummary = makeEl(doc, "div", "signup-review-summary");
    reviewSummary.id = "signup-review-summary";
    step3.section.appendChild(reviewSummary);
    var step3Actions = makeEl(doc, "div", "signup-review-actions");
    var step3Back = makeEl(doc, "button", "btn-secondary signup-review-back");
    step3Back.setAttribute("type", "button");
    step3Actions.appendChild(step3Back);
    if (!isValidElement(btn)) {
      btn = makeEl(doc, "button", "btn signup-review-submit");
      btn.id = "signup-btn";
      btn.setAttribute("type", "submit");
    }
    btn.classList.add("signup-review-submit");
    step3Actions.appendChild(btn);
    step3.section.appendChild(step3Actions);

    /* Hide the legacy mixed quote/purchase VPS notice; the review owns wording. */
    if (privateInfo) {
      wizard.appendChild(privateInfo);
      setHidden(privateInfo, true);
      privateInfo.style.display = "none";
    }

    /* Keep the existing-account link on the same offer/query. */
    var altLink = doc.querySelector(".alt a[href]");
    var accountHref = altLink && altLink.getAttribute("href");
    function renderAccountLink() {
      if (!altLink) return;
      altLink.setAttribute("href", preservePublicQuery(accountHref, location.search || ""));
    }

    /* ── Template helpers ─────────────────────────────────────────────── */
    function templateOptions() {
      var out = [];
      var seen = {};
      if (!templateSelect || !templateSelect.querySelectorAll) return out;
      Array.prototype.forEach.call(templateSelect.querySelectorAll("option"), function (option) {
        if (!option.value || seen[option.value]) return;
        seen[option.value] = true;
        var group = option.parentNode && option.parentNode.tagName === "OPTGROUP"
          ? (option.parentNode.getAttribute("label") || "") : "";
        out.push({ value: option.value, label: textOf(option), group: group });
      });
      return out;
    }
    function syncNativeTemplate(id) {
      if (!templateSelect) return;
      templateSelect.value = id;
      Array.prototype.forEach.call(templateSelect.querySelectorAll("option"), function (option) {
        var on = option.value === id;
        option.selected = on;
        if (on) option.setAttribute("selected", "");
        else option.removeAttribute("selected");
      });
    }
    function templateLabel(value) {
      var options = templateOptions();
      for (var i = 0; i < options.length; i += 1) {
        if (options[i].value === value) return options[i].label;
      }
      return value || "";
    }
    function recommendationCards() {
      var options = templateOptions();
      var lookup = {};
      options.forEach(function (option) { lookup[option.value] = option; });
      var cards = [];
      if (state.config.recommendations && state.config.recommendations.length) {
        state.config.recommendations.forEach(function (item) {
          if (!item) return;
          var value = String(item.value || item.template || item.id || "");
          if (!value) return;
          cards.push({
            value: value,
            title: item.titleKey ? t(win, item.titleKey, item.titleFallback || item.title || value) : (item.title || templateLabel(value) || value),
            example: item.exampleKey ? t(win, item.exampleKey, item.exampleFallback || item.example || "") : (item.example || "")
          });
        });
        if (cards.length) return cards;
      }
      var used = {};
      RECOMMENDATION_SPECS.forEach(function (spec) {
        var found = null;
        for (var i = 0; i < spec.values.length; i += 1) {
          if (lookup[spec.values[i]] && !used[spec.values[i]]) {
            found = spec.values[i];
            break;
          }
        }
        if (!found && spec.kind === "blank" && options.length) {
          var firstValue = options[0].value;
          if (!used[firstValue]) found = firstValue;
        }
        if (!found || used[found]) return;
        used[found] = true;
        cards.push({
          value: found,
          title: t(win, spec.titleKey, spec.titleFallback),
          example: t(win, spec.exampleKey, spec.exampleFallback),
          label: templateLabel(found)
        });
      });
      return cards;
    }
    function focusRadioByData(container, attr, value) {
      if (!container || !container.querySelectorAll) return;
      var buttons = container.querySelectorAll('[role="radio"]');
      for (var i = 0; i < buttons.length; i += 1) {
        if (buttons[i].getAttribute(attr) !== value) continue;
        try { if (typeof buttons[i].focus === "function") buttons[i].focus(); } catch (_) { /* ignore */ }
        return;
      }
    }
    function makeTemplateButton(rec, extraClass) {
      var button = makeEl(doc, "button", "signup-template-card" + (extraClass ? " " + extraClass : ""));
      button.setAttribute("type", "button");
      button.setAttribute("role", "radio");
      button.setAttribute("data-template", rec.value);
      button.setAttribute("aria-checked", rec.value === state.template ? "true" : "false");
      button.appendChild(makeEl(doc, "span", "signup-template-title", rec.title));
      if (rec.example) button.appendChild(makeEl(doc, "span", "signup-template-example", rec.example));
      if (rec.label && rec.label !== rec.title) button.appendChild(makeEl(doc, "span", "signup-template-original", rec.label));
      button.addEventListener("click", function () {
        var container = button.parentElement;
        chooseTemplate(rec.value);
        focusRadioByData(container, "data-template", rec.value);
      });
      button.addEventListener("keydown", function (ev) {
        handleRadioKey(ev, button);
      });
      return button;
    }
    function renderRecommendations() {
      recommendations.textContent = "";
      recommendationCards().forEach(function (rec) {
        recommendations.appendChild(makeTemplateButton(rec, "signup-template-rec"));
      });
    }
    function renderAllTemplates() {
      var options = templateOptions();
      var query = String(state.templateQuery || "").trim().toLowerCase();
      var filtered = options.filter(function (option) {
        if (!query) return true;
        return option.label.toLowerCase().indexOf(query) !== -1 ||
          option.value.toLowerCase().indexOf(query) !== -1 ||
          option.group.toLowerCase().indexOf(query) !== -1;
      });
      templateResults.textContent = "";
      filtered.forEach(function (option) {
        var button = makeTemplateButton({
          value: option.value,
          title: option.label || option.value,
          example: option.group ? option.group : ""
        }, "signup-template-all");
        templateResults.appendChild(button);
      });
      if (!filtered.length) {
        templateResults.appendChild(makeEl(doc, "p", "signup-template-none", t(win, "signup-review-template-none", "No templates match your search.")));
      }
      setText(templateCount, t(win, "signup-review-template-count", "{count} templates", { count: filtered.length }));
    }
    function chooseTemplate(id) {
      if (!id) return false;
      var values = optionValues();
      if (values.length && values.indexOf(id) === -1) return false;
      state.template = id;
      syncNativeTemplate(id);
      clearErrors();
      renderRecommendations();
      renderAllTemplates();
      renderReviewSummary();
      renderActionLabel();
      return true;
    }

    /* ── Offer helpers ────────────────────────────────────────────────── */
    function chosenOfferVariant(plan) {
      var current = currentOffer();
      if (current && current.plan === plan) return current;
      var variants = state.offers.filter(function (offer) { return offer.plan === plan; });
      if (!variants.length) return null;
      for (var i = 0; i < variants.length; i += 1) {
        if (variants[i].availability === "available") return variants[i];
      }
      return variants[0];
    }
    function appendRow(parent, label, value, className) {
      var row = makeEl(doc, "div", "signup-offer-row" + (className ? " " + className : ""));
      row.appendChild(makeEl(doc, "span", "signup-offer-label", label));
      var valueEl = makeEl(doc, "span", "signup-offer-value");
      if (Array.isArray(value)) {
        var list = makeEl(doc, "ul", "signup-offer-included");
        value.forEach(function (item) { list.appendChild(makeEl(doc, "li", "", item)); });
        valueEl.appendChild(list);
      } else {
        valueEl.textContent = value === undefined || value === null ? "" : String(value);
      }
      row.appendChild(valueEl);
      parent.appendChild(row);
      return row;
    }
    function appendOfferFields(parent, offer) {
      if (!offer) return;
      var fields = resolveOfferFields(offer, win);
      appendRow(parent, t(win, "signup-review-seller", "Seller"), fields.seller);
      appendRow(parent, t(win, "signup-review-tier", "Plan"), fields.tier);
      appendRow(parent, t(win, "signup-review-price", "Price"), fields.price);
      appendRow(parent, t(win, "signup-review-period", "Billing period"), fields.period);
      if (fields.trialEndRule) appendRow(parent, t(win, "signup-review-trial-end", "Trial end rule"), fields.trialEndRule);
      appendRow(parent, t(win, "signup-review-due-now", "Amount due now"), fields.amountDueNow);
      appendRow(parent, t(win, "signup-review-renewal", "Renewal basis"), fields.renewalBasis);
      appendRow(parent, t(win, "signup-review-included", "What's included"), fields.included);
      if (fields.availability === "capacity") {
        appendRow(parent, t(win, "signup-review-offer-availability", "Availability"), t(win, "signup-review-offer-capacity", "Temporarily at capacity"), "is-unavailable");
      } else if (fields.availability === "unavailable") {
        appendRow(parent, t(win, "signup-review-offer-availability", "Availability"), t(win, "signup-review-offer-unavailable", "Unavailable"), "is-unavailable");
      }
    }
    function syncPlanRadios() {
      var radios = doc.querySelectorAll('input[name="plan"]');
      Array.prototype.forEach.call(radios, function (input) {
        var plan = normalizePlanId(input.value);
        input.checked = plan === state.plan;
        var label = closest(input, ".plan-option");
        if (label && label.classList) {
          label.classList.toggle("selected", plan === state.plan);
          if (plan === state.plan) label.setAttribute("aria-current", "true");
          else label.removeAttribute("aria-current");
        }
      });
    }
    function renderOfferCards() {
      var labels = doc.querySelectorAll(".plan-option");
      Array.prototype.forEach.call(labels, function (label) {
        var input = label.querySelector('input[name="plan"]');
        if (!input) return;
        var plan = normalizePlanId(input.value);
        var variants = state.offers.filter(function (offer) { return offer.plan === plan; });
        if (!variants.length) {
          setHidden(label, true);
          setDisabled(input, true);
          return;
        }
        setHidden(label, false);
        setDisabled(input, false);
        var detail = label.querySelector(".signup-offer-detail");
        if (!detail) {
          detail = makeEl(doc, "div", "signup-offer-detail");
          detail.id = "signup-offer-detail-" + plan.replace(/[^a-z0-9-]/gi, "-");
          label.appendChild(detail);
          input.setAttribute("aria-describedby", detail.id);
        }
        detail.textContent = "";
        var displayOffer = chosenOfferVariant(plan) || variants[0];
        appendOfferFields(detail, displayOffer);
        if (displayOffer.availability !== "available") label.classList.add("is-unavailable");
        else label.classList.remove("is-unavailable");

        var modes = label.querySelector(".signup-offer-modes");
        if (variants.length > 1) {
          if (!modes) {
            modes = makeEl(doc, "div", "signup-offer-modes");
            modes.setAttribute("role", "radiogroup");
            label.appendChild(modes);
          }
          modes.textContent = "";
          modes.setAttribute("aria-label", t(win, "signup-review-mode-label", "Offer option"));
          variants.forEach(function (variant) {
            var modeButton = makeEl(doc, "button", "signup-offer-mode");
            modeButton.setAttribute("type", "button");
            modeButton.setAttribute("role", "radio");
            modeButton.setAttribute("data-offer-id", variant.id);
            modeButton.setAttribute("aria-checked", currentOffer() && currentOffer().id === variant.id ? "true" : "false");
            var presentation = actionPresentation(variant, { win: win });
            modeButton.textContent = presentation.cta;
            modeButton.addEventListener("click", function (ev) {
              if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
              if (ev && typeof ev.stopPropagation === "function") ev.stopPropagation();
              selectOffer(variant.id);
              focusRadioByData(label.querySelector(".signup-offer-modes"), "data-offer-id", variant.id);
            });
            modeButton.addEventListener("keydown", function (ev) {
              handleRadioKey(ev, modeButton);
            });
            modes.appendChild(modeButton);
          });
        } else if (modes) {
          modes.textContent = "";
          modes.remove();
        }
      });
      syncPlanRadios();
      var info = doc.getElementById("private-server-info");
      if (info) {
        setHidden(info, true);
        info.style.display = "none";
      }
    }
    function makeChangeButton(action, ariaLabelKey, ariaFallback) {
      var button = makeEl(doc, "button", "btn-secondary signup-change");
      button.setAttribute("type", "button");
      button.textContent = t(win, "signup-review-change", "Change");
      button.setAttribute("aria-label", t(win, ariaLabelKey, ariaFallback));
      button.addEventListener("click", action);
      return button;
    }
    function renderOfferSummary() {
      offerSummary.textContent = "";
      var showSummary = state.preselected && !state.offerEditing;
      setHidden(offerSummary, !showSummary);
      setHidden(offerGrid, showSummary);
      setHidden(offerErrorHelp, showSummary);
      if (!showSummary) return;
      var box = makeEl(doc, "div", "signup-offer-summary");
      var offer = state.missingOffer ? null : currentOffer();
      if (!offer) {
        appendRow(box, t(win, "signup-review-offer-availability", "Availability"), t(win, "signup-review-offer-unavailable", "Unavailable"), "is-unavailable");
      } else {
        appendOfferFields(box, offer);
      }
      var footer = makeEl(doc, "div", "signup-offer-summary-actions");
      footer.appendChild(makeChangeButton(function () {
        state.offerEditing = true;
        state.step = 0;
        clearErrors();
        renderAll();
        focusStepHeading(0);
      }, "signup-review-change-offer", "Change offer"));
      box.appendChild(footer);
      offerSummary.appendChild(box);
    }
    function selectOffer(id) {
      var offer = findOffer(id);
      if (!offer) return false;
      state.offerId = offer.id;
      state.plan = offer.plan;
      state.missingOffer = false;
      clearErrors();
      renderOfferCards();
      renderOfferSummary();
      renderFreeNoBilling();
      renderReviewSummary();
      renderActionLabel();
      return true;
    }

    /* ── Bot address / account / review render ────────────────────────── */
    function isTakenAddress(address) {
      return state.takenNames.indexOf(address) !== -1;
    }
    function renderBotAddress() {
      var raw = botInput.value || "";
      var address = normalizeBotAddress(raw);
      setText(botAddressValue, address || "—");
      var message;
      var isError = false;
      if (!String(raw).trim()) {
        message = t(win, "signup-review-address-empty", "Enter a bot name to see its address.");
      } else if (!address) {
        message = t(win, "signup-review-address-invalid", "Use at least one letter or digit in the bot name.");
        isError = true;
      } else if (isBotAddressTooLong(raw, address)) {
        message = t(win, "signup-review-address-too-long", "Use 63 characters or fewer in the bot name.");
        isError = true;
      } else if (isTakenAddress(address)) {
        message = t(win, "signup-review-address-taken", "That address is already taken. Try another name.");
        isError = true;
      } else {
        message = t(win, "signup-review-address-provisional", "Address preview: {address}. Availability is confirmed when you create the account.", { address: address });
      }
      setText(botAddressStatus, message);
      if (botAddress.classList) botAddress.classList.toggle("is-error", isError);
      botInput.setAttribute("aria-describedby", "signup-bot-name-help signup-bot-address-status");
    }
    function renderFreeNoBilling() {
      var offer = currentOffer();
      var isFree = offer && actionKind(offer) === "free";
      setHidden(freeNoBilling, !isFree);
      freeNoBilling.textContent = t(win, "signup-review-free-no-billing", "Free needs no billing details.");
    }
    function renderReviewSummary() {
      reviewSummary.textContent = "";
      var offer = state.missingOffer ? null : currentOffer();
      var presentation = actionPresentation(offer, { win: win });

      function addReviewSection(titleKey, titleFallback, changeKey, changeFallback, changeAction) {
        var section = makeEl(doc, "section", "signup-review-summary-section");
        var header = makeEl(doc, "div", "signup-review-summary-header");
        var heading = makeEl(doc, "h3", "signup-review-subheading", t(win, titleKey, titleFallback));
        header.appendChild(heading);
        header.appendChild(makeChangeButton(changeAction, changeKey, changeFallback));
        section.appendChild(header);
        reviewSummary.appendChild(section);
        return section;
      }

      var offerSection = addReviewSection("signup-review-summary-host", "Host and offer",
        "signup-review-change-offer", "Change offer", function () {
          state.offerEditing = true;
          state.step = 0;
          clearErrors();
          renderAll();
          focusStepHeading(0);
        });
      if (!offer) {
        appendRow(offerSection, t(win, "signup-review-offer-availability", "Availability"), t(win, "signup-review-offer-unavailable", "Unavailable"), "is-unavailable");
      } else {
        appendOfferFields(offerSection, offer);
      }

      var botSection = addReviewSection("signup-review-summary-bot", "Bot and template",
        "signup-review-edit-bot", "Change bot", function () {
          state.step = 1;
          clearErrors();
          renderAll();
          focusStepHeading(1);
        });
      var botRaw = botInput.value || "";
      var botAddressValueText = normalizeBotAddress(botRaw);
      appendRow(botSection, t(win, "signup-label-bot-name", "Bot Name"), String(botRaw).trim() || "—");
      appendRow(botSection, t(win, "signup-review-address-label", "Bot address"), botAddressValueText || "—");
      appendRow(botSection, t(win, "signup-label-template", "Bot Template"), templateLabel(state.template) || "—");

      var accountSection = addReviewSection("signup-review-summary-account", "Account",
        "signup-review-edit-account", "Change account", function () {
          state.step = 2;
          clearErrors();
          renderAll();
          focusStepHeading(2);
        });
      appendRow(accountSection, t(win, "signup-label-name", "Name"), String(nameInput.value || "").trim() || "—");
      appendRow(accountSection, t(win, "signup-label-email", "Email"), String(emailInput.value || "").trim() || "—");
      appendRow(accountSection, t(win, "signup-label-password", "Password"), t(win, "signup-review-password-hidden", "Password is entered and will be sent securely with the account request."));

      var intentSection = addReviewSection("signup-review-summary-intent", "Charge or quote intent",
        "signup-review-change-offer", "Change offer", function () {
          state.offerEditing = true;
          state.step = 0;
          clearErrors();
          renderAll();
          focusStepHeading(0);
        });
      appendRow(intentSection, t(win, "signup-review-summary-next", "Next step"), presentation.cta);
      appendRow(intentSection, t(win, "signup-review-summary-consequence", "What happens"), presentation.consequence);
      var help = makeEl(doc, "p", "signup-review-intent-help", presentation.help);
      intentSection.appendChild(help);
    }
    function renderActionLabel() {
      if (!btn) return null;
      var offer = state.missingOffer ? null : currentOffer();
      var presentation = actionPresentation(offer, { win: win });
      var hasServerError = false;
      var serverError = doc.getElementById("signup-error");
      if (serverError && textOf(serverError) && serverError.style.display !== "none") hasServerError = true;
      var busy = state.busy || (btn.classList && btn.classList.contains("is-busy"));
      var label = busy ? presentation.busy : ((state.retry || hasServerError) ? presentation.retry : presentation.cta);
      setText(btn, label);
      btn.setAttribute("data-action-kind", presentation.kind);
      setDisabled(btn, state.step !== 3 || busy);
      return presentation;
    }

    /* ── Error summary ────────────────────────────────────────────────── */
    function invalidInputs() {
      return [nameInput, botInput, emailInput, passwordInput];
    }
    function clearErrors() {
      state.error = null;
      errorSummary.textContent = "";
      setHidden(errorSummary, true);
      invalidInputs().forEach(function (input) {
        if (input) input.removeAttribute("aria-invalid");
      });
    }
    function resolveErrorTarget(target) {
      if (target === "offer" || target === "signup-offer") {
        if (!state.offerEditing) {
          var change = doc.querySelector("#signup-offer-summary .signup-change");
          if (change) return change;
        }
        var offer = currentOffer();
        var radios = doc.querySelectorAll('input[name="plan"]');
        for (var i = 0; i < radios.length; i += 1) {
          if (offer && normalizePlanId(radios[i].value) === offer.plan) return radios[i];
        }
        return radios[0] || null;
      }
      return doc.getElementById(target);
    }
    function focusErrorTarget(target) {
      var el = resolveErrorTarget(target);
      if (!el) return;
      try { if (typeof el.focus === "function") el.focus(); } catch (_) { /* ignore */ }
      try { if (typeof el.scrollIntoView === "function") el.scrollIntoView({ block: "center" }); } catch (_) { /* ignore */ }
    }
    function renderErrors() {
      errorSummary.textContent = "";
      invalidInputs().forEach(function (input) {
        if (input) input.removeAttribute("aria-invalid");
      });
      if (!state.error) {
        setHidden(errorSummary, true);
        return;
      }
      var error = state.error;
      var message = t(win, error.key, error.fallback, error.params);
      var title = makeEl(doc, "p", "signup-review-errors-title", t(win, "signup-review-error-summary-title", "Check the highlighted fields"));
      var list = makeEl(doc, "ul", "signup-review-error-list");
      var item = makeEl(doc, "li", "");
      var link = makeEl(doc, "a", "signup-review-error-link", message);
      var targetId = error.target === "offer" || error.target === "signup-offer"
        ? (state.offerEditing ? "signup-offer-grid" : "signup-offer-summary")
        : error.target;
      link.setAttribute("href", "#" + targetId);
      link.addEventListener("click", function (ev) {
        if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
        focusErrorTarget(error.target);
      });
      item.appendChild(link);
      list.appendChild(item);
      errorSummary.appendChild(title);
      errorSummary.appendChild(list);
      setHidden(errorSummary, false);
      if (error.target && error.target !== "offer" && error.target !== "signup-offer") {
        var input = doc.getElementById(error.target);
        if (input) input.setAttribute("aria-invalid", "true");
      }
    }
    function showError(error) {
      state.error = {
        key: error.key,
        fallback: error.fallback,
        params: error.params || null,
        target: error.target || (error.targetId || "offer")
      };
      if (error.step !== undefined) state.step = error.step;
      renderAll();
      focusErrorTarget(state.error.target);
    }

    /* ── Validation / navigation ──────────────────────────────────────── */
    function validateOfferStep() {
      if (state.missingOffer) {
        return {
          key: "signup-review-error-offer-unavailable",
          fallback: "This offer is no longer available. Choose another plan.",
          target: "offer",
          step: 0
        };
      }
      var offer = currentOffer();
      if (!offer) {
        return {
          key: "signup-review-error-offer-unavailable",
          fallback: "This offer is no longer available. Choose another plan.",
          target: "offer",
          step: 0
        };
      }
      if (offer.trialRequiresCheckout) {
        return {
          key: "signup-review-error-standard-trial",
          fallback: "Standard trials require a trial voucher or paid checkout. Choose Free, or continue through checkout.",
          target: "offer",
          step: 0
        };
      }
      if (offer.availability === "capacity") {
        return {
          key: "signup-review-error-capacity",
          fallback: "This plan is temporarily at capacity. Try again later or choose another plan.",
          target: "offer",
          step: 0
        };
      }
      if (offer.availability !== "available") {
        return {
          key: "signup-review-error-offer-unavailable",
          fallback: "This offer is no longer available. Choose another plan.",
          target: "offer",
          step: 0
        };
      }
      return null;
    }
    function validatePurposeStep() {
      var raw = String(botInput.value || "").trim();
      var address = normalizeBotAddress(raw);
      if (!raw || !address) {
        return {
          key: raw ? "signup-review-address-invalid" : "signup-review-error-bot-name",
          fallback: raw ? "Use at least one letter or digit in the bot name." : "Enter a bot name.",
          target: "signup-botname",
          step: 1
        };
      }
      if (isBotAddressTooLong(raw, address)) {
        return {
          key: "signup-review-address-too-long",
          fallback: "Use 63 characters or fewer in the bot name.",
          target: "signup-botname",
          step: 1
        };
      }
      if (isTakenAddress(address)) {
        return {
          key: "signup-review-address-taken",
          fallback: "That address is already taken. Try another name.",
          target: "signup-botname",
          step: 1
        };
      }
      if (!state.template) {
        return {
          key: "signup-review-error-template",
          fallback: "Choose a starter template.",
          target: "find-template",
          step: 1
        };
      }
      return null;
    }
    function firstValidationError() {
      return validateOfferStep() || validatePurposeStep() || (function () {
        var accountError = validateAccount(doc);
        if (!accountError) return null;
        accountError.target = accountError.target || "signup-email";
        return accountError;
      })();
    }
    function nextStep() {
      var error = null;
      if (state.step === 0) error = validateOfferStep();
      else if (state.step === 1) error = validatePurposeStep();
      else if (state.step === 2) error = validateAccount(doc);
      if (error) {
        showError(error);
        return false;
      }
      if (state.step < 3) {
        state.step += 1;
        clearErrors();
        renderAll();
        focusStepHeading(state.step);
      }
      return true;
    }
    function backStep() {
      if (state.step <= 0) return;
      state.step -= 1;
      clearErrors();
      renderAll();
      focusStepHeading(state.step);
    }
    function focusStepHeading(index) {
      var refs = [step0, step1, step2, step3];
      var ref = refs[index];
      if (ref && ref.heading && typeof ref.heading.focus === "function") {
        try { ref.heading.focus(); } catch (_) { /* ignore */ }
      }
    }

    /* ── Server error / busy sync (no second submit handler) ──────────── */
    function improveServerError() {
      var serverError = doc.getElementById("signup-error");
      if (!serverError || serverError.style.display === "none") return;
      var raw = textOf(serverError);
      if (!raw) return;
      var replacement = null;
      if (/server_at_capacity/i.test(raw)) {
        replacement = t(win, "signup-review-error-capacity", "This plan is temporarily at capacity. Try again later or choose another plan.");
      } else if (/trial_requires_checkout/i.test(raw)) {
        replacement = t(win, "signup-review-error-standard-trial", "Standard trials require a trial voucher or paid checkout. Choose Free, or continue through checkout.");
      } else if (/invalid_bot_name/i.test(raw)) {
        replacement = t(win, "signup-review-address-invalid", "Use at least one letter or digit in the bot name.");
      } else if (/provider_unavailable/i.test(raw)) {
        replacement = t(win, "signup-review-error-offer-unavailable", "This offer is no longer available. Choose another plan.");
      }
      if (replacement && replacement !== raw) {
        serverError.textContent = replacement;
        serverError.style.display = "block";
      }
    }
    function syncFromDom() {
      if (btn) {
        var busy = btn.classList.contains("is-busy") || btn.getAttribute("aria-busy") === "true";
        state.busy = busy;
      }
      improveServerError();
      var serverError = doc.getElementById("signup-error");
      var hasError = !!(serverError && textOf(serverError) && serverError.style.display !== "none");
      state.retry = hasError && !state.busy;
      renderActionLabel();
    }

    /* ── Render orchestration ─────────────────────────────────────────── */
    var stepRefs = [step0, step1, step2, step3];
    var allNextButtons = [step0Next, step1Next, step2Next];
    var allBackButtons = [step1Back, step2Back, step3Back];
    function renderProgress() {
      progress.setAttribute("aria-label", t(win, "signup-review-progress-label", "Signup steps"));
      progressItems.forEach(function (item, index) {
        setText(item.label, t(win, STEP_KEYS[index][0], STEP_KEYS[index][1]));
        item.el.classList.toggle("is-current", index === state.step);
        item.el.classList.toggle("is-done", index < state.step);
        if (index === state.step) item.el.setAttribute("aria-current", "step");
        else item.el.removeAttribute("aria-current");
      });
    }
    function renderStepHeadings() {
      stepRefs.forEach(function (ref, index) {
        setText(ref.heading, t(win, STEP_KEYS[index][0], STEP_KEYS[index][1]));
      });
      allNextButtons.forEach(function (button) {
        setText(button, t(win, "signup-review-continue", "Continue"));
      });
      allBackButtons.forEach(function (button) {
        setText(button, t(win, "signup-review-back", "Back"));
      });
    }
    function renderPurposeChrome() {
      setText(botNameHelp, t(win, "signup-review-bot-name-help", "This is the name people see."));
      setText(botAddressLabel, t(win, "signup-review-address-label", "Bot address"));
      setText(emailHelp, t(win, "signup-review-email-help", "We will send account and verification messages here."));
      setText(passwordHelp, t(win, "signup-review-password-help", "Use at least 8 characters."));
      setText(recommendedHeading, t(win, "signup-review-recommended", "Recommended"));
      setText(allLabel, t(win, "signup-review-all-templates", "All templates"));
      setText(allResultsHeading, t(win, "signup-review-all-templates", "All templates"));
      searchInput.setAttribute("aria-label", t(win, "signup-review-search-templates", "Search all templates"));
      if (searchInput.value !== state.templateQuery) searchInput.value = state.templateQuery;
      if (passwordToggle) {
        var showing = passwordInput.type === "text";
        var label = showing
          ? t(win, "signup-review-hide-password", "Hide password")
          : t(win, "signup-review-show-password", "Show password");
        setText(passwordToggle, label);
        passwordToggle.setAttribute("aria-label", label);
        passwordToggle.setAttribute("aria-pressed", showing ? "true" : "false");
      }
    }
    function renderStepVisibility() {
      stepRefs.forEach(function (ref, index) {
        var active = index === state.step;
        ref.section.classList.toggle("is-active", active);
        ref.section.classList.toggle("is-hidden", !active);
        setHidden(ref.section, !active);
        ref.heading.setAttribute("tabindex", "-1");
      });
    }
    function renderAll() {
      renderProgress();
      renderStepHeadings();
      renderPurposeChrome();
      renderOfferCards();
      renderOfferSummary();
      renderBotAddress();
      renderFreeNoBilling();
      renderRecommendations();
      renderAllTemplates();
      renderReviewSummary();
      renderStepVisibility();
      renderActionLabel();
      renderErrors();
      renderAccountLink();
    }

    /* ── Events ───────────────────────────────────────────────────────── */
    var radios = doc.querySelectorAll('input[name="plan"]');
    Array.prototype.forEach.call(radios, function (input) {
      input.addEventListener("change", function () {
        var plan = normalizePlanId(input.value);
        var variant = chosenOfferVariant(plan);
        if (variant) selectOffer(variant.id);
      });
      var label = closest(input, ".plan-option");
      if (label) {
        label.addEventListener("click", function (ev) {
          var target = ev && ev.target;
          while (target && target !== label) {
            if (target.nodeType === 1 && target.classList && target.classList.contains("signup-offer-mode")) return;
            target = target.parentElement;
          }
          var plan = normalizePlanId(input.value);
          var variant = chosenOfferVariant(plan);
          if (variant) selectOffer(variant.id);
        });
      }
    });

    botInput.addEventListener("input", function () {
      renderBotAddress();
      if (state.error && state.error.target === "signup-botname") clearErrors();
      renderActionLabel();
    });
    botInput.addEventListener("change", function () {
      renderBotAddress();
    });
    nameInput.addEventListener("input", function () {
      if (state.error && state.error.target === "signup-name") clearErrors();
      renderActionLabel();
    });
    emailInput.addEventListener("input", function () {
      if (state.error && state.error.target === "signup-email") clearErrors();
      renderActionLabel();
    });
    passwordInput.addEventListener("input", function () {
      /* Never copy the password into module state, storage or URLs. */
      if (state.error && state.error.target === "signup-password") clearErrors();
      renderActionLabel();
    });
    if (passwordToggle) {
      passwordToggle.addEventListener("click", function () {
        passwordInput.type = passwordInput.type === "text" ? "password" : "text";
        renderPurposeChrome();
      });
    }
    searchInput.addEventListener("input", function () {
      state.templateQuery = searchInput.value || "";
      renderAllTemplates();
    });
    searchInput.addEventListener("search", function () {
      state.templateQuery = searchInput.value || "";
      renderAllTemplates();
    });
    step0Next.addEventListener("click", nextStep);
    step1Next.addEventListener("click", nextStep);
    step2Next.addEventListener("click", nextStep);
    step1Back.addEventListener("click", backStep);
    step2Back.addEventListener("click", backStep);
    step3Back.addEventListener("click", backStep);

    /* Enter should advance the wizard, never submit before review. */
    form.addEventListener("keydown", function (ev) {
      if (!ev || ev.key !== "Enter") return;
      var target = ev.target;
      var tag = target && target.tagName ? String(target.tagName).toLowerCase() : "";
      if (tag === "button" || tag === "textarea" || tag === "a") return;
      if (state.step < 3) {
        if (typeof ev.preventDefault === "function") ev.preventDefault();
        if (target === searchInput) return;
        nextStep();
        return;
      }
      if (state.busy || (btn && btn.disabled)) {
        if (typeof ev.preventDefault === "function") ev.preventDefault();
        return;
      }
      var error = firstValidationError();
      if (error) {
        if (typeof ev.preventDefault === "function") ev.preventDefault();
        showError(error);
      }
    });

    /* The form keeps its single inline onsubmit handler. The click guard only
     * stops a premature/invalid submit and paints the shared busy label. */
    if (btn) {
      btn.addEventListener("click", function (ev) {
        if (state.step !== 3 || state.busy) {
          if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
          return;
        }
        var error = firstValidationError();
        if (error) {
          if (ev && typeof ev.preventDefault === "function") ev.preventDefault();
          showError(error);
          return;
        }
        /* Do not disable the submit button here: disabling a submit button
         * during click can cancel the form's default submission before the
         * existing inline handler runs. cloud-auth marks the button busy. */
        state.retry = false;
      });
    }

    if (typeof MutationObserver === "function" && btn) {
      var observer = new MutationObserver(function () {
        syncFromDom();
      });
      try {
        observer.observe(btn, {
          attributes: true,
          attributeFilter: ["class", "disabled", "aria-busy"],
          childList: true,
          characterData: true,
          subtree: true
        });
        var serverErrorEl = doc.getElementById("signup-error");
        if (serverErrorEl) {
          observer.observe(serverErrorEl, { attributes: true, attributeFilter: ["style"], childList: true, characterData: true, subtree: true });
        }
      } catch (_) { /* ignore */ }
    }
    if (win && typeof win.addEventListener === "function") {
      win.addEventListener("localeChanged", function (ev) {
        state.locale = normalizeLocale((ev && ev.detail && ev.detail.locale) || detectLocale(win));
        renderAll();
      });
      win.addEventListener("pageshow", function () {
        state.busy = false;
        state.retry = false;
        if (btn) {
          btn.classList.remove("is-busy");
          btn.removeAttribute("aria-busy");
        }
        renderActionLabel();
      });
    }

    /* Apply query template/offer to the existing controls without re-creating fields. */
    syncNativeTemplate(state.template);
    syncPlanRadios();
    renderAll();

    var controller = {
      form: form,
      getState: function () {
        var offer = state.missingOffer ? null : currentOffer();
        return {
          step: state.step,
          offerId: offer ? offer.id : null,
          offer: offer ? {
            id: offer.id,
            plan: offer.plan,
            mode: offer.mode,
            seller: offer.seller,
            tier: offer.tier,
            price: offer.price,
            period: offer.period,
            trialEndRule: offer.trialEndRule,
            trialRequiresCheckout: !!offer.trialRequiresCheckout,
            availability: offer.availability
          } : null,
          offers: state.offers.map(function (item) {
            return {
              id: item.id, plan: item.plan, mode: item.mode, seller: item.seller,
              tier: item.tier, price: item.price, period: item.period,
              trialRequiresCheckout: !!item.trialRequiresCheckout,
              availability: item.availability
            };
          }),
          plan: state.plan,
          preselected: state.preselected,
          offerEditing: state.offerEditing,
          template: state.template,
          templateQuery: state.templateQuery,
          botName: String(botInput.value || ""),
          botAddress: normalizeBotAddress(botInput.value || ""),
          name: String(nameInput.value || ""),
          email: String(emailInput.value || ""),
          busy: state.busy,
          retry: state.retry,
          locale: state.locale,
          error: state.error ? { key: state.error.key, target: state.error.target } : null,
          presentation: actionPresentation(offer, { win: win })
        };
      },
      next: nextStep,
      back: backStep,
      goToStep: function (step) {
        var n = Number(step);
        if (isNaN(n) || n < 0 || n > 3) return;
        state.step = Math.floor(n);
        clearErrors();
        renderAll();
        focusStepHeading(state.step);
      },
      chooseOffer: function (id) {
        var ok = selectOffer(id);
        if (ok) renderAll();
        return ok;
      },
      chooseTemplate: function (id) {
        return chooseTemplate(id);
      },
      setLocale: function (locale) {
        state.locale = normalizeLocale(locale);
        renderAll();
      },
      syncFromDom: syncFromDom,
      applyStorefrontSeller: function (info) {
        if (!info || !info.seller) return;
        var sellerName = String(info.seller);
        state.offers.forEach(function (offer) { offer.seller = sellerName; });
        if (state.config) state.config.seller = sellerName;
        if (win) win.GB_SIGNUP_SELLER = sellerName;
        renderAll();
      },
      currentPresentation: function () {
        return actionPresentation(currentOffer(), { win: win });
      },
      clearErrors: clearErrors
    };
    if (win) win.__gbSignupReview = controller;
    return controller;
  }

  return {
    autoMount: autoMount,
    mount: mount,
    normalizeBotAddress: normalizeBotAddress,
    deriveBotAddress: deriveBotAddress,
    normalizeLocale: normalizeLocale,
    normalizePlanId: normalizePlanId,
    normalizeMode: normalizeMode,
    publicSignupMode: publicSignupMode,
    normalizeOffer: normalizeOffer,
    buildOffers: buildOffers,
    deriveOffersFromDom: deriveOffersFromDom,
    actionKind: actionKind,
    actionPresentation: actionPresentation,
    resolveOfferFields: resolveOfferFields,
    validateAccount: validateAccount,
    sanitizePublicQuery: sanitizePublicQuery,
    publicReturnPath: publicReturnPath,
    preservePublicQuery: preservePublicQuery,
    MAX_BOT_ADDRESS_LEN: MAX_BOT_ADDRESS_LEN,
    STYLESHEET_HREF: STYLESHEET_HREF
  };
});
