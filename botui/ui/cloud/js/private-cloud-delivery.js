"use strict";
// Private Cloud delivery helpers (#4236). Buying (quote request or fixed
// order) is modelled separately from deployment (provider-managed or
// customer-managed). Pure helpers are shared by signup, plans and the
// dedicated /private-cloud page and exported for offline tests.

(function (root, factory) {
  "use strict";
  var api = factory(root);
  if (root && typeof root === "object") root.GBPrivateCloudDelivery = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  function translator(opts) {
    if (opts && typeof opts.t === "function") return opts.t;
    if (root && typeof root.gbT === "function") {
      return function (key, fallback, params) { return root.gbT(key, fallback, params); };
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
      return { kind: "starting_at", amount_cents: price.amount_cents, currency: price.currency };
    }
    return { kind: "request_pricing" };
  }

  function priceText(offer, opts) {
    var price = effectivePrice(offer);
    if (price.kind === "starting_at") {
      var amount = (Number(price.amount_cents) / 100).toFixed(2);
      return translator(opts)(
        "cloud-private-cloud-from-price",
        "From {currency} {amount}",
        { currency: String(price.currency || "").toUpperCase(), amount: amount }
      );
    }
    return translator(opts)("cloud-private-cloud-request-pricing", "Request pricing");
  }

  function enabledModes(offer) {
    if (!offer || !Array.isArray(offer.enabled_modes)) return [];
    return offer.enabled_modes.filter(function (mode) {
      return mode && (mode.purchase === "request_quote" || mode.purchase === "fixed_order") &&
        (mode.deployment === "provider_managed" || mode.deployment === "customer_managed");
    });
  }

  function modeEnabled(offer, purchase, deployment) {
    return enabledModes(offer).some(function (mode) {
      return mode.purchase === purchase && mode.deployment === deployment;
    });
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

  function offersFromPlans(data) {
    if (Array.isArray(data)) return data;
    if (data && Array.isArray(data.private_cloud_offers)) return data.private_cloud_offers;
    return [];
  }

  // Supports both findOffer(offers, offerId) and the mode lookup
  // findOffer(offers, purchase, deployment).
  function findOffer(offers, keyOrPurchase, deployment) {
    if (!Array.isArray(offers)) return null;
    if (deployment !== undefined) {
      for (var i = 0; i < offers.length; i += 1) {
        if (modeEnabled(offers[i], keyOrPurchase, deployment)) return offers[i];
      }
      return null;
    }
    var wanted = String(keyOrPurchase == null ? "" : keyOrPurchase).trim().toLowerCase();
    if (!wanted) return null;
    for (var j = 0; j < offers.length; j += 1) {
      if (String(offers[j] && offers[j].id || "").trim().toLowerCase() === wanted) return offers[j];
    }
    return null;
  }

  function requiredText(value, name, errors) {
    var text = String(value == null ? "" : value).trim();
    if (!text) errors.push(name + "_required");
    return text;
  }

  function buildQuoteRequest(input, offers) {
    var source = input || {};
    var offer = findOffer(offers, source.offer_id);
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

  function buildConfiguredOrder(input, offers) {
    var source = input || {};
    var offer = findOffer(offers, source.offer_id);
    var errors = [];
    if (!offer) errors.push("unknown_offer");
    if (offer && !modeEnabled(offer, "fixed_order", source.deployment_mode)) {
      errors.push("mode_not_enabled");
    }
    if (offer && !regionAllowed(offer, source.region)) errors.push("region_not_approved");
    var sku = requiredText(source.sku, "sku", errors);
    if (offer && sku && !(offer.supported_skus || []).some(function (allowed) {
      return String(allowed || "").trim().toLowerCase() === sku.toLowerCase();
    })) {
      errors.push("sku_not_supported");
    }
    var price = Number(source.quoted_price_cents);
    if (!Number.isFinite(price) || price < 0) errors.push("price_invalid");
    var operatingParty = requiredText(source.operating_party, "operating_party", errors);
    var options = Array.isArray(source.options) ? source.options.map(function (item) { return String(item).trim(); }).filter(Boolean) : [];
    for (var i = 0; i < options.length; i += 1) {
      if (!(offer && (offer.supported_options || []).some(function (allowed) {
        return String(allowed || "").trim().toLowerCase() === options[i].toLowerCase();
      }))) errors.push("option_not_supported");
    }
    var readiness = source.customer_managed_readiness || null;
    if (source.deployment_mode === "customer_managed") {
      if (!readiness || typeof readiness !== "object") {
        errors.push("customer_readiness_required");
      } else {
        ["region_ok", "network_ok", "capacity_ok", "ownership_ok"].forEach(function (field) {
          if (readiness[field] !== true) errors.push("customer_readiness_" + field);
        });
      }
    }
    if (errors.length) return { ok: false, errors: errors };
    var payload = {
      offer_id: offer.id,
      purchase_mode: "fixed_order",
      deployment_mode: source.deployment_mode,
      sku: sku,
      region: String(source.region).trim(),
      operating_party: operatingParty,
      quoted_price_cents: Math.round(price),
      currency: String(source.currency || "USD").trim().toUpperCase(),
      options: options
    };
    if (source.deployment_mode === "customer_managed") payload.customer_managed_readiness = readiness;
    if (String(source.quote_request_id || "").trim()) payload.quote_request_id = String(source.quote_request_id).trim();
    if (String(source.workspace_id || "").trim()) payload.workspace_id = String(source.workspace_id).trim();
    return { ok: true, payload: payload };
  }

  function deploymentReadiness(deployment) {
    var value = deployment || {};
    var config = value.config && typeof value.config === "object" ? value.config : {};
    var missing = Array.isArray(config.missing_prerequisites) ? config.missing_prerequisites.slice() : [];
    var status = String(value.status || "requested");
    var infrastructureReady = value.infrastructure_ready === true;
    var workspaceReady = value.workspace_ready === true;
    return {
      status: status,
      needsAttention: status === "needs_attention" || missing.length > 0,
      infrastructureReady: infrastructureReady,
      workspaceReady: workspaceReady,
      missingPrerequisites: missing,
      ready: status === "ready" && infrastructureReady && workspaceReady,
      nextStepKey: status === "needs_attention" || missing.length > 0
        ? "cloud-private-cloud-next-attention"
        : status === "ready"
          ? "cloud-private-cloud-next-ready"
          : status === "approved"
            ? "cloud-private-cloud-next-approved"
            : "cloud-private-cloud-next-pending"
    };
  }

  function quoteEndpoint(orgId) {
    return "/api/cloud/organizations/" + encodeURIComponent(orgId) + "/private-cloud/quote-requests";
  }

  function deploymentsEndpoint(orgId) {
    return "/api/cloud/organizations/" + encodeURIComponent(orgId) + "/private-cloud/deployments";
  }

  function deploymentEndpoint(orgId, deploymentId) {
    return deploymentsEndpoint(orgId) + "/" + encodeURIComponent(deploymentId);
  }

  function transitionEndpoint(orgId, deploymentId) {
    return deploymentEndpoint(orgId, deploymentId) + "/transition";
  }

  function deploymentActions(deployment) {
    if (typeof deployment === "string" || deployment == null) {
      return deploymentActions({
        status: deployment || "requested",
        deployment_mode: "provider_managed",
        ownership: "provider_dedicated"
      }).map(function (item) { return item.action; });
    }
    var row = deployment || {};
    var status = String(row.status || "requested");
    var mode = String(row.deployment_mode || "").toLowerCase();
    var ownership = String(row.ownership || "").toLowerCase();
    if (status === "cleaned_up") return [];
    var actions = [];
    function add(action, labelKey, fallback, flags) {
      actions.push(Object.assign({ action: action, labelKey: labelKey, fallback: fallback }, flags || {}));
    }
    if (status === "requested") {
      add("approve", "cloud-private-cloud-action-approve", "Approve deployment");
    } else if (status === "approved") {
      if (mode === "provider_managed") {
        add("begin_provisioning", "cloud-private-cloud-action-begin-provisioning", "Start provisioning", { requiresPayment: true });
      }
      add("begin_validation", "cloud-private-cloud-action-begin-validation", "Start validation");
      add("needs_attention", "cloud-private-cloud-action-needs-attention", "Flag needs attention");
    } else if (status === "provisioning") {
      add("begin_validation", "cloud-private-cloud-action-begin-validation", "Start validation");
      add("needs_attention", "cloud-private-cloud-action-needs-attention", "Flag needs attention");
    } else if (status === "validating") {
      add("complete_validation", "cloud-private-cloud-action-complete-validation", "Complete validation", { requiresValidation: true });
      add("needs_attention", "cloud-private-cloud-action-needs-attention", "Flag needs attention");
    } else if (status === "needs_attention") {
      if (mode === "provider_managed") {
        add("resume_provisioning", "cloud-private-cloud-action-resume-provisioning", "Retry provisioning", { requiresPayment: true });
      }
      add("resume_validation", "cloud-private-cloud-action-resume-validation", "Resume validation");
    } else if (status === "ready") {
      add("needs_attention", "cloud-private-cloud-action-needs-attention", "Flag needs attention");
    }
    if (ownership !== "customer_infrastructure" && mode !== "customer_managed") {
      add("cleanup", "cloud-private-cloud-action-cleanup", "Clean up deployment", { requiresCleanup: true });
    }
    return actions;
  }

  function buildTransitionPayload(action, input) {
    var source = input || {};
    var aliases = {
      retry_provisioning: "resume_provisioning",
      retry_validation: "resume_validation",
      start_provisioning: "begin_provisioning",
      start_validation: "begin_validation",
      validate: "complete_validation"
    };
    var raw = String(action || "").trim().toLowerCase();
    raw = aliases[raw] || raw;
    var errors = [];
    if (!raw) errors.push("action_required");
    var payload = { action: raw };
    var note = String(source.note || "").trim();
    if (note) payload.note = note;
    if (String(source.actor || "").trim()) payload.actor = String(source.actor).trim();
    if (raw === "begin_provisioning" || raw === "resume_provisioning") {
      payload.payment_received = source.payment_received === true;
      if (!payload.payment_received) errors.push("payment_required");
    }
    if (raw === "complete_validation") {
      var checks = source.validation && typeof source.validation === "object" ? source.validation : source;
      payload.validation = {
        health_ok: checks.health_ok === true,
        ownership_ok: checks.ownership_ok === true,
        routing_ok: checks.routing_ok === true
      };
      if (!payload.validation.health_ok || !payload.validation.ownership_ok || !payload.validation.routing_ok) {
        errors.push("validation_required");
      }
    }
    if (raw === "cleanup") {
      payload.owned_by_seller = source.owned_by_seller === true;
      payload.unused = source.unused === true;
      payload.approval_granted = source.approval_granted === true;
      if (!payload.owned_by_seller || !payload.unused || !payload.approval_granted) {
        errors.push("cleanup_required");
      }
    }
    if (errors.length) return { ok: false, errors: errors };
    return { ok: true, payload: payload };
  }

  function ensureQuoteKey(storage, input, randomFn) {
    var source = input || {};
    var seed = "gb-pc-quote:" + [source.offer_id || "", source.deployment_mode || "", source.region || "",
      source.contact_email || "", source.contact_name || ""].join("|");
    var existing = "";
    try { existing = (storage && storage.getItem(seed)) || ""; } catch (_) { existing = ""; }
    if (existing) return existing;
    var rand = typeof randomFn === "function"
      ? String(randomFn() || "")
      : Math.random().toString(36).slice(2) + Date.now().toString(36);
    var key = "gbpc-" + String(source.offer_id || "offer") + "-" + rand;
    try { if (storage) storage.setItem(seed, key); } catch (_) { /* in-page retry */ }
    return key;
  }

  function quoteStatusKey(status) {
    var map = {
      submitted: "cloud-pc-status-submitted",
      in_review: "cloud-pc-status-in-review",
      quoted: "cloud-pc-status-quoted",
      closed: "cloud-pc-status-closed",
      withdrawn: "cloud-pc-status-withdrawn"
    };
    return map[status] || "cloud-pc-status-unknown";
  }

  function deploymentStatusKey(state) {
    var map = {
      requested: "cloud-pc-deployment-status-requested",
      approved: "cloud-pc-deployment-status-approved",
      provisioning: "cloud-pc-deployment-status-provisioning",
      validating: "cloud-pc-deployment-status-validating",
      ready: "cloud-pc-deployment-status-ready",
      needs_attention: "cloud-pc-deployment-status-needs-attention",
      cleaned_up: "cloud-pc-deployment-status-cleaned-up"
    };
    return map[state] || "cloud-pc-status-unknown";
  }

  var ACTIONS_BY_STATE = {
    requested: ["approve", "cleanup"],
    approved: ["begin_provisioning", "begin_validation", "needs_attention", "cleanup"],
    provisioning: ["begin_validation", "needs_attention", "cleanup"],
    validating: ["complete_validation", "needs_attention", "cleanup"],
    ready: ["needs_attention", "cleanup"],
    needs_attention: ["resume_provisioning", "resume_validation", "cleanup"],
    cleaned_up: []
  };

  function actionLabelKey(action) {
    var map = {
      approve: "cloud-pc-action-approve",
      begin_provisioning: "cloud-pc-action-begin-provisioning",
      begin_validation: "cloud-pc-action-begin-validation",
      complete_validation: "cloud-pc-action-complete-validation",
      needs_attention: "cloud-pc-action-needs-attention",
      resume_provisioning: "cloud-pc-action-resume-provisioning",
      resume_validation: "cloud-pc-action-resume-validation",
      cleanup: "cloud-pc-action-cleanup",
      start_review: "cloud-pc-action-start-review",
      mark_quoted: "cloud-pc-action-mark-quoted",
      close: "cloud-pc-action-close",
      withdraw: "cloud-pc-action-withdraw"
    };
    return map[action] || "cloud-pc-action-unknown";
  }

  function idempotencyKey(storage, randomFn) {
    var key = "gb-pc-quote-idempotency";
    var existing = "";
    try { existing = (storage && storage.getItem(key)) || ""; } catch (_) { existing = ""; }
    if (existing) return existing;
    var rand = typeof randomFn === "function"
      ? String(randomFn() || "")
      : Math.random().toString(36).slice(2) + Date.now().toString(36);
    var generated = "gbu-pcq-" + rand;
    try { if (storage) storage.setItem(key, generated); } catch (_) { /* in-memory */ }
    return generated;
  }

  function buildDeploymentRequest(input) {
    var source = input || {};
    var errors = [];
    var purchase = String(source.purchase_mode || "").trim().toLowerCase();
    var deployment = String(source.deployment_mode || "").trim().toLowerCase();
    if (purchase !== "fixed_order") errors.push("fixed_order_required");
    if (deployment !== "provider_managed" && deployment !== "customer_managed") {
      errors.push("deployment_mode_invalid");
    }
    if (!String(source.offer_id || "").trim()) errors.push("offer_required");
    if (!String(source.sku || "").trim()) errors.push("sku_required");
    if (!String(source.region || "").trim()) errors.push("region_required");
    if (!String(source.operating_party || "").trim()) errors.push("operating_party_required");
    var price = Number(source.quoted_price_cents);
    if (!Number.isSafeInteger(price) || price < 0) errors.push("price_invalid");
    if (errors.length) return { ok: false, errors: errors };
    var payload = {
      offer_id: String(source.offer_id).trim(),
      purchase_mode: "fixed_order",
      deployment_mode: deployment,
      sku: String(source.sku).trim(),
      region: String(source.region).trim(),
      operating_party: String(source.operating_party).trim(),
      quoted_price_cents: price,
      currency: String(source.currency || "USD").trim().toUpperCase(),
      options: Array.isArray(source.options) ? source.options : [],
      quote_request_id: String(source.quote_request_id || "").trim() || null,
      workspace_id: String(source.workspace_id || "").trim() || null
    };
    if (deployment === "customer_managed") {
      payload.customer_managed_readiness = {
        prerequisites_checked: source.prerequisites_checked === true,
        missing_prerequisites: Array.isArray(source.missing_prerequisites)
          ? source.missing_prerequisites
          : [],
        notes: String(source.readiness_notes || "").trim() || null
      };
    }
    return { ok: true, payload: payload };
  }

  return {
    effectivePrice: effectivePrice,
    priceText: priceText,
    enabledModes: enabledModes,
    modeEnabled: modeEnabled,
    regionAllowed: regionAllowed,
    isValidEmail: isValidEmail,
    offersFromPlans: offersFromPlans,
    findOffer: findOffer,
    buildQuoteRequest: buildQuoteRequest,
    buildConfiguredOrder: buildConfiguredOrder,
    deploymentReadiness: deploymentReadiness,
    quoteEndpoint: quoteEndpoint,
    deploymentsEndpoint: deploymentsEndpoint,
    ensureQuoteKey: ensureQuoteKey,
    quoteStatusKey: quoteStatusKey,
    deploymentStatusKey: deploymentStatusKey,
    deploymentActions: deploymentActions,
    actionLabelKey: actionLabelKey,
    idempotencyKey: idempotencyKey,
    buildDeploymentRequest: buildDeploymentRequest,
    deploymentEndpoint: deploymentEndpoint,
    transitionEndpoint: transitionEndpoint,
    buildTransitionPayload: buildTransitionPayload
  };
});
