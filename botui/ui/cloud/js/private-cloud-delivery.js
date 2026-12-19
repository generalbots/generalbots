"use strict";
// Standalone Private Cloud delivery helpers (#4236). Cloud HTML/JS files are
// being edited by other lanes, so this module is intentionally not wired into
// pages yet. It returns i18n keys instead of user-facing copy.

(function (root) {
  function effectivePrice(offer) {
    var price = offer && offer.price;
    var minimum = offer && offer.minimum_configuration;
    if (
      price &&
      price.kind === "starting_at" &&
      minimum &&
      price.amount_cents === minimum.monthly_cents &&
      String(price.currency || "").toUpperCase() === String(minimum.currency || "").toUpperCase()
    ) {
      return {
        kind: "starting_at",
        amount_cents: price.amount_cents,
        currency: price.currency
      };
    }
    return { kind: "request_pricing" };
  }

  function modeEnabled(offer, purchase, deployment) {
    return Boolean(
      offer &&
        Array.isArray(offer.enabled_modes) &&
        offer.enabled_modes.some(function (mode) {
          return mode && mode.purchase === purchase && mode.deployment === deployment;
        })
    );
  }

  function regionAllowed(offer, region) {
    var wanted = String(region || "").trim().toLowerCase();
    return Boolean(
      wanted &&
        offer &&
        Array.isArray(offer.allowed_regions) &&
        offer.allowed_regions.some(function (allowed) {
          return String(allowed || "").trim().toLowerCase() === wanted;
        })
    );
  }

  function isValidEmail(email) {
    var value = String(email || "").trim();
    var at = value.indexOf("@");
    if (at <= 0 || at !== value.lastIndexOf("@") || /\s/.test(value)) return false;
    var domain = value.slice(at + 1);
    return domain.indexOf(".") > 0 && !domain.endsWith(".");
  }

  function buildQuoteRequest(input, offers) {
    var source = input || {};
    var offer = null;
    if (Array.isArray(offers)) {
      for (var i = 0; i < offers.length; i += 1) {
        if (String(offers[i].id).toLowerCase() === String(source.offer_id || "").trim().toLowerCase()) {
          offer = offers[i];
          break;
        }
      }
    }
    var errors = [];
    if (!offer) errors.push("unknown_offer");
    if (offer && !modeEnabled(offer, "request_quote", source.deployment_mode)) {
      errors.push("mode_not_enabled");
    }
    if (offer && !regionAllowed(offer, source.region)) errors.push("region_not_approved");
    if (!String(source.contact_name || "").trim()) errors.push("contact_name_required");
    if (!isValidEmail(source.contact_email)) errors.push("contact_email_invalid");
    if (source.contact_consent !== true) errors.push("contact_consent_required");
    if (errors.length) return { ok: false, errors: errors };
    return {
      ok: true,
      payload: {
        offer_id: offer.id,
        deployment_mode: source.deployment_mode,
        contact_name: String(source.contact_name).trim(),
        contact_email: String(source.contact_email).trim(),
        company: String(source.company || "").trim() || null,
        region: String(source.region).trim(),
        capacity: String(source.capacity || "").trim() || null,
        data_residency: String(source.data_residency || "").trim() || null,
        network_requirements: String(source.network_requirements || "").trim() || null,
        notes: String(source.notes || "").trim() || null,
        contact_consent: true,
        idempotency_key: String(source.idempotency_key || "").trim() || null
      }
    };
  }

  var api = {
    effectivePrice: effectivePrice,
    modeEnabled: modeEnabled,
    regionAllowed: regionAllowed,
    buildQuoteRequest: buildQuoteRequest
  };
  if (root) root.GBPrivateCloudDelivery = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : null);
