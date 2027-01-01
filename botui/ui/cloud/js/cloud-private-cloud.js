"use strict";
/* #4236 — Cloud Private Cloud delivery controller.
 * Wires the standalone GBPrivateCloudDelivery helpers into Signup, Plans, Home
 * and the dedicated /private-cloud page. All copy uses gbT keys; the browser
 * never invents prices or bypasses the server quote/deployment state machine.
 */
(function (root, factory) {
  var api = factory(root);
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (root && typeof root === "object") root.GBPrivateCloud = api;
  if (!root || !root.document || typeof root.addEventListener !== "function") return;
  function start() {
    try { api.autoMount(); api.initPrivateCloudPage(); } catch (error) {
      if (root.gbLogError) root.gbLogError(error, "cloud-private-cloud");
      else if (root.console && root.console.error) root.console.error(error);
    }
  }
  if (root.document.readyState === "loading") {
    root.document.addEventListener("DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
  root.addEventListener("gb:cloud-fragment-loaded", start);
  root.addEventListener("gb:cloud-context-change", function () {
    if (typeof root.document.querySelectorAll !== "function") return;
    root.document.querySelectorAll("[data-private-cloud-delivery]").forEach(function (node) {
      if (node.__privateCloudController) node.__privateCloudController.reload();
    });
  });
})(typeof window !== "undefined" ? window : (typeof globalThis !== "undefined" ? globalThis : null), function (root) {
  "use strict";

  var COMPARISON_FIELDS = [
    "operator_upgrades_backups",
    "support",
    "region_residency",
    "capacity",
    "data_separation",
    "retention",
    "network_requirements",
    "availability",
    "included_ai_usage",
    "setup_charges",
    "recurring_charges"
  ];

  function t(key, fallback, params) {
    var value = fallback;
    try {
      value = root && typeof root.gbT === "function" ? root.gbT(key, fallback, params) : fallback;
    } catch (_) { value = fallback; }
    if (value == null) value = fallback;
    value = String(value);
    if (params) {
      Object.keys(params).forEach(function (name) {
        value = value.split("{" + name + "}").join(String(params[name]))
          .split("{$" + name + "}").join(String(params[name]));
      });
    }
    return value;
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function helper() {
    return root && root.GBPrivateCloudDelivery ? root.GBPrivateCloudDelivery : null;
  }

  function comparisonRows(offers, tFn) {
    var H = helper();
    if (!Array.isArray(offers) || !offers.length) return "";
    var managed = offers.filter(function (offer) {
      return H ? H.modeEnabled(offer, "request_quote", "provider_managed") || H.modeEnabled(offer, "fixed_order", "provider_managed") : false;
    })[0] || offers[0];
    var customer = offers.filter(function (offer) {
      return H ? H.modeEnabled(offer, "request_quote", "customer_managed") || H.modeEnabled(offer, "fixed_order", "customer_managed") : false;
    })[0] || offers[1] || managed;
    var rows = [];
    var buy = function (offer) {
      var modes = (offer && offer.enabled_modes) || [];
      return modes.map(function (mode) {
        return tFn("cloud-pc-mode-" + String(mode.purchase || "").replace(/_/g, "-"), mode.purchase) +
          " · " + tFn("cloud-pc-mode-" + String(mode.deployment || "").replace(/_/g, "-"), mode.deployment);
      }).join(", ");
    };
    rows.push({
      key: "how-to-buy",
      label: tFn("cloud-pc-compare-how-to-buy", "How to buy"),
      managed: buy(managed),
      customer: buy(customer)
    });
    rows.push({
      key: "where-it-runs",
      label: tFn("cloud-pc-compare-where-it-runs", "Where it runs"),
      managed: tFn("cloud-pc-compare-provider-managed", "Provider-managed dedicated infrastructure"),
      customer: tFn("cloud-pc-compare-customer-managed", "Customer-managed installation")
    });
    COMPARISON_FIELDS.forEach(function (field) {
      var key = field.replace(/_/g, "-");
      rows.push({
        key: key,
        label: tFn("cloud-pc-compare-" + key, field.replace(/_/g, " ")),
        managed: (managed && managed.comparison && managed.comparison[field]) || "—",
        customer: (customer && customer.comparison && customer.comparison[field]) || "—"
      });
    });
    rows.push({
      key: "price",
      label: tFn("cloud-pc-compare-price", "Price"),
      managed: managed && H ? (H.effectivePrice(managed).kind === "starting_at"
        ? tFn("cloud-pc-price-from", "From {amount} {currency}", { amount: (H.effectivePrice(managed).amount_cents / 100).toFixed(2), currency: H.effectivePrice(managed).currency })
        : tFn("cloud-pc-price-request", "Request pricing")) : "—",
      customer: customer && H ? (H.effectivePrice(customer).kind === "starting_at"
        ? tFn("cloud-pc-price-from", "From {amount} {currency}", { amount: (H.effectivePrice(customer).amount_cents / 100).toFixed(2), currency: H.effectivePrice(customer).currency })
        : tFn("cloud-pc-price-request", "Request pricing")) : "—"
    });
    return rows;
  }

  function renderComparisonTable(offers, tFn) {
    var rows = comparisonRows(offers, tFn || t);
    var body = rows.map(function (row) {
      return "<tr data-compare-row=\"" + escapeHtml(row.key) + "\"><th scope=\"row\" data-i18n=\"cloud-pc-compare-" +
        escapeHtml(row.key) + "\">" + escapeHtml(row.label) + "</th><td>" + escapeHtml(row.managed) +
        "</td><td>" + escapeHtml(row.customer) + "</td></tr>";
    }).join("");
    return "<div class=\"cloud-table-scroll\" role=\"region\" tabindex=\"0\" aria-label=\"" +
      escapeHtml(t("cloud-pc-compare-aria", "Private Cloud comparison")) +
      "\" data-i18n-aria-label=\"cloud-pc-compare-aria\"><table class=\"invoice-table pc-compare-table\">" +
      "<thead><tr><th scope=\"col\" data-i18n=\"cloud-pc-compare-feature\">" + escapeHtml(t("cloud-pc-compare-feature", "Feature")) +
      "</th><th scope=\"col\" data-i18n=\"cloud-pc-compare-provider-managed-col\">" + escapeHtml(t("cloud-pc-compare-provider-managed-col", "Provider-managed")) +
      "</th><th scope=\"col\" data-i18n=\"cloud-pc-compare-customer-managed-col\">" + escapeHtml(t("cloud-pc-compare-customer-managed-col", "Customer-managed")) +
      "</th></tr></thead><tbody>" + body + "</tbody></table></div>";
  }

  function readParam(name) {
    try { return new URLSearchParams(root.location.search || "").get(name) || ""; } catch (_) { return ""; }
  }

  function resolveOrganization(fetchJson) {
    var shell = root.GBCloudShell;
    var context = shell && typeof shell.getContext === "function" ? shell.getContext() : {};
    var selected = (context && context.workspace) || "default";
    return fetchJson("/api/cloud/organizations").then(function (data) {
      var orgs = (data && (data.organizations || data)) || [];
      if (!Array.isArray(orgs)) throw new Error("organizations");
      if (selected && selected !== "default" && orgs.some(function (org) { return org.id === selected; })) {
        return selected;
      }
      if (orgs.length === 1) return orgs[0].id;
      var wanted = readParam("org") || readParam("org_id");
      if (wanted && orgs.some(function (org) { return org.id === wanted; })) return wanted;
      return null;
    });
  }

  function makeRequester() {
    return function (path, options) {
      var opts = Object.assign({ method: "GET", cache: "no-store", credentials: "same-origin" }, options || {});
      var headers = Object.assign({ Accept: "application/json" }, (options && options.headers) || {});
      var method = String(opts.method || "GET").toUpperCase();
      if (method !== "GET" && method !== "HEAD") {
        var csrf = "";
        try {
          if (root.GBSecurity && typeof root.GBSecurity.csrfToken === "function") csrf = root.GBSecurity.csrfToken() || "";
          if (!csrf) {
            var match = String((root.document && root.document.cookie) || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (match) csrf = decodeURIComponent(match[1]);
          }
        } catch (_) { csrf = ""; }
        if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
        if (!headers["Content-Type"]) headers["Content-Type"] = "application/json";
      }
      opts.headers = headers;
      var fn = root.cloudFetch || root.fetch;
      if (typeof fn !== "function") return Promise.reject(new Error("network"));
      return fn.call(root, path, opts).then(function (response) {
        return response.json().catch(function () { return {}; }).then(function (body) {
          if (!response.ok) {
            var error = new Error((body && (body.detail || body.error || body.message)) || "request_failed");
            error.status = response.status;
            error.body = body;
            throw error;
          }
          return body;
        });
      });
    };
  }

  function readJson(path, options) {
    var req = makeRequester();
    return req(path, options);
  }

  function stateKey(container) {
    return container.getAttribute("data-private-cloud-key") || "default";
  }

  function selectedModes(container) {
    var key = stateKey(container);
    var stored = {};
    try { stored = JSON.parse(root.sessionStorage.getItem("gb-pc-selection:" + key) || "{}"); } catch (_) { stored = {}; }
    if (!stored.purchase && !stored.deployment) {
      try {
        var signup = JSON.parse(root.sessionStorage.getItem("gb-pc-signup-selection") || "{}");
        if (signup.purchase) stored.purchase = signup.purchase;
        if (signup.deployment) stored.deployment = signup.deployment;
      } catch (_) { /* ignore malformed signup selection */ }
    }
    var purchase = readParam("purchase") || readParam("purchase_mode") || stored.purchase || "request_quote";
    var deployment = readParam("deployment") || readParam("deployment_mode") || stored.deployment ||
      (readParam("mode") === "customer_managed" ? "customer_managed" : "provider_managed");
    return { purchase: purchase, deployment: deployment };
  }

  function saveSelection(container, selection) {
    try {
      root.sessionStorage.setItem("gb-pc-selection:" + stateKey(container), JSON.stringify(selection));
    } catch (_) { /* storage disabled */ }
  }

  function matchingOffer(offers, selection) {
    var H = helper();
    return H ? H.findOffer(offers, selection.purchase, selection.deployment) : null;
  }

  function render(container, state) {
    var H = helper();
    var selection = state.selection;
    var scope = container.getAttribute("data-private-cloud-scope") || "full";
    var offer = matchingOffer(state.context.offers || [], selection);
    var modeNote = offer
      ? t("cloud-pc-mode-available", "This offer supports the selected buying and deployment modes.")
      : t("cloud-pc-mode-unavailable", "No published offer enables this combination of buying and deployment mode.");
    var html = "";
    html += "<section class=\"pc-block\" aria-labelledby=\"pc-modes-title\"><h2 id=\"pc-modes-title\" data-i18n=\"cloud-pc-modes-title\">How to buy and where it runs</h2>";
    html += "<fieldset class=\"pc-mode-group\"><legend data-i18n=\"cloud-pc-purchase-mode\">How to buy</legend>";
    [["request_quote", "cloud-pc-mode-request-quote", "Request a quote"],
     ["fixed_order", "cloud-pc-mode-fixed-order", "Fixed configured order"]].forEach(function (mode) {
      html += "<label class=\"pc-mode-option\"><input type=\"radio\" name=\"pc-purchase\" value=\"" + mode[0] + "\"" +
        (selection.purchase === mode[0] ? " checked" : "") + "><span data-i18n=\"" + mode[1] + "\">" + escapeHtml(t(mode[1], mode[2])) + "</span></label>";
    });
    html += "</fieldset><fieldset class=\"pc-mode-group\"><legend data-i18n=\"cloud-pc-deployment-mode\">Where it runs</legend>";
    [["provider_managed", "cloud-pc-mode-provider-managed", "Provider-managed"],
     ["customer_managed", "cloud-pc-mode-customer-managed", "Customer-managed"]].forEach(function (mode) {
      html += "<label class=\"pc-mode-option\"><input type=\"radio\" name=\"pc-deployment\" value=\"" + mode[0] + "\"" +
        (selection.deployment === mode[0] ? " checked" : "") + "><span data-i18n=\"" + mode[1] + "\">" + escapeHtml(t(mode[1], mode[2])) + "</span></label>";
    });
    html += "</fieldset><p class=\"pc-mode-note\" role=\"status\" aria-live=\"polite\" data-pc-mode-status>" +
      escapeHtml(modeNote) + "</p>";
    if (scope === "compare") {
      html += "<p><a class=\"btn btn-primary\" href=\"/private-cloud?purchase=" + encodeURIComponent(selection.purchase) +
        "&deployment=" + encodeURIComponent(selection.deployment) + "\" data-i18n=\"cloud-pc-open\">Open Private Cloud</a></p>";
    }
    html += "</section>";

    if (scope !== "compare") {
      html += "<section class=\"pc-block\" aria-labelledby=\"pc-compare-title\"><h2 id=\"pc-compare-title\" data-i18n=\"cloud-pc-compare-title\">Provider-managed vs customer-managed</h2>" +
        renderComparisonTable(state.context.offers || []) + "</section>";
    }

    if (scope === "full" || scope === "home") {
      var idem = H ? H.idempotencyKey(root.localStorage) : "";
      html += "<section class=\"pc-block\" aria-labelledby=\"pc-quote-title\"><h2 id=\"pc-quote-title\" data-i18n=\"cloud-pc-quote-title\">Request a Private Cloud quote</h2>" +
        "<p data-i18n=\"cloud-pc-quote-intro\">A quote request is an inquiry only. It creates no charge, invoice, subscription or server order.</p>" +
        "<form class=\"pc-form\" data-pc-quote-form novalidate>" +
        "<input type=\"hidden\" name=\"idempotency_key\" value=\"" + escapeHtml(idem) + "\">" +
        "<div class=\"pc-field\"><label for=\"pc-contact-name\" data-i18n=\"cloud-pc-contact-name\">Contact name</label><input id=\"pc-contact-name\" name=\"contact_name\" autocomplete=\"name\" required></div>" +
        "<div class=\"pc-field\"><label for=\"pc-contact-email\" data-i18n=\"cloud-pc-contact-email\">Contact email</label><input id=\"pc-contact-email\" name=\"contact_email\" type=\"email\" autocomplete=\"email\" required></div>" +
        "<div class=\"pc-field\"><label for=\"pc-company\" data-i18n=\"cloud-pc-company\">Company</label><input id=\"pc-company\" name=\"company\" autocomplete=\"organization\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-region\" data-i18n=\"cloud-pc-region\">Region</label><select id=\"pc-region\" name=\"region\">" +
        ((offer && offer.allowed_regions) || ["us", "eu", "br"]).map(function (region) {
          return "<option value=\"" + escapeHtml(region) + "\">" + escapeHtml(region) + "</option>";
        }).join("") + "</select></div>" +
        "<div class=\"pc-field\"><label for=\"pc-capacity\" data-i18n=\"cloud-pc-capacity\">Capacity</label><input id=\"pc-capacity\" name=\"capacity\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-residency\" data-i18n=\"cloud-pc-data-residency\">Data residency</label><input id=\"pc-residency\" name=\"data_residency\"></div>" +
        "<div class=\"pc-field pc-field-wide\"><label for=\"pc-network\" data-i18n=\"cloud-pc-network\">Network requirements</label><textarea id=\"pc-network\" name=\"network_requirements\" rows=\"2\"></textarea></div>" +
        "<div class=\"pc-field pc-field-wide\"><label for=\"pc-notes\" data-i18n=\"cloud-pc-notes\">Notes</label><textarea id=\"pc-notes\" name=\"notes\" rows=\"2\"></textarea></div>" +
        "<label class=\"pc-consent pc-field-wide\"><input type=\"checkbox\" name=\"contact_consent\" value=\"true\" required><span data-i18n=\"cloud-pc-consent\">I consent to be contacted about this quote request.</span></label>" +
        "<div class=\"pc-form-actions pc-field-wide\"><button type=\"submit\" class=\"btn-primary\" data-i18n=\"cloud-pc-submit-quote\">Submit quote request</button></div>" +
        "</form><p class=\"pc-status\" role=\"status\" aria-live=\"polite\" aria-atomic=\"true\" data-pc-quote-status></p></section>";
    }

    if (scope === "full" || scope === "home") {
      html += "<section class=\"pc-block\" aria-labelledby=\"pc-requests-title\"><div class=\"pc-block-head\"><h2 id=\"pc-requests-title\" data-i18n=\"cloud-pc-requests-title\">Quote requests</h2>" +
        "<button type=\"button\" data-pc-refresh data-i18n=\"cloud-pc-refresh\">Refresh</button></div>" +
        "<div data-pc-requests role=\"region\" aria-live=\"polite\"></div></section>";
    }

    if (scope === "full") {
      html += "<section class=\"pc-block\" aria-labelledby=\"pc-deployments-title\"><h2 id=\"pc-deployments-title\" data-i18n=\"cloud-pc-deployments-title\">Deployments and orders</h2>" +
        "<div class=\"pc-form\" data-pc-deploy-form>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-request\" data-i18n=\"cloud-pc-linked-quote\">Linked quote request</label><select id=\"pc-deploy-request\" name=\"quote_request_id\"></select></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-offer\" data-i18n=\"cloud-pc-offer\">Offer</label><select id=\"pc-deploy-offer\" name=\"offer_id\">" +
        (state.context.offers || []).map(function (entry) {
          return "<option value=\"" + escapeHtml(entry.id) + "\">" + escapeHtml(entry.display_name || entry.id) + "</option>";
        }).join("") + "</select></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-mode\" data-i18n=\"cloud-pc-deployment-mode\">Where it runs</label><select id=\"pc-deploy-mode\" name=\"deployment_mode\"><option value=\"provider_managed\">provider_managed</option><option value=\"customer_managed\">customer_managed</option></select></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-sku\" data-i18n=\"cloud-pc-sku\">SKU</label><input id=\"pc-deploy-sku\" name=\"sku\" value=\"vps-small\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-region\" data-i18n=\"cloud-pc-region\">Region</label><input id=\"pc-deploy-region\" name=\"region\" value=\"eu\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-party\" data-i18n=\"cloud-pc-operating-party\">Operating party</label><input id=\"pc-deploy-party\" name=\"operating_party\" value=\"customer\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-price\" data-i18n=\"cloud-pc-quoted-price-cents\">Quoted price (minor units)</label><input id=\"pc-deploy-price\" name=\"quoted_price_cents\" type=\"number\" min=\"0\" step=\"1\" value=\"0\"></div>" +
        "<div class=\"pc-field\"><label for=\"pc-deploy-currency\" data-i18n=\"cloud-pc-currency\">Currency</label><input id=\"pc-deploy-currency\" name=\"currency\" value=\"USD\" maxlength=\"3\"></div>" +
        "<label class=\"pc-consent pc-field-wide\"><input type=\"checkbox\" name=\"prerequisites_checked\" value=\"true\"><span data-i18n=\"cloud-pc-readiness\">Customer-managed prerequisites checked</span></label>" +
        "<div class=\"pc-form-actions pc-field-wide\"><button type=\"button\" class=\"btn-primary\" data-pc-create-deployment data-i18n=\"cloud-pc-create-deployment\">Create deployment from quote</button></div>" +
        "</div><p class=\"pc-status\" role=\"status\" aria-live=\"polite\" aria-atomic=\"true\" data-pc-deployment-status></p>" +
        "<div data-pc-deployments role=\"region\" aria-live=\"polite\"></div></section>";
    }

    container.innerHTML = html;
    bind(container, state);
    renderRequests(container, state);
    if (scope === "full") renderDeployments(container, state);
    if (root.i18n && typeof root.i18n.translatePage === "function") root.i18n.translatePage(container);
    if (typeof root.gbTranslate === "function") root.gbTranslate(container);
  }

  function bind(container, state) {
    container.querySelectorAll("input[name='pc-purchase'],input[name='pc-deployment']").forEach(function (input) {
      input.addEventListener("change", function () {
        state.selection.purchase = (container.querySelector("input[name='pc-purchase']:checked") || {}).value || "request_quote";
        state.selection.deployment = (container.querySelector("input[name='pc-deployment']:checked") || {}).value || "provider_managed";
        saveSelection(container, state.selection);
        try { root.dispatchEvent(new CustomEvent("gb:private-cloud-mode-changed", { detail: state.selection })); } catch (_) {}
        render(container, state);
      });
    });
    var form = container.querySelector("[data-pc-quote-form]");
    if (form) {
      form.addEventListener("submit", function (event) {
        event.preventDefault();
        submitQuote(container, state, form);
      });
    }
    container.querySelectorAll("[data-pc-refresh]").forEach(function (button) {
      button.addEventListener("click", function () { refresh(container, state); });
    });
    var create = container.querySelector("[data-pc-create-deployment]");
    if (create) create.addEventListener("click", function () { createDeployment(container, state); });
  }

  function setStatus(container, selector, key, fallback, ok) {
    var node = container.querySelector(selector);
    if (!node) return;
    node.textContent = t(key, fallback);
    node.setAttribute("data-state", ok ? "ok" : "error");
  }

  function submitQuote(container, state, form) {
    var H = helper();
    var offer = matchingOffer(state.context.offers || [], state.selection);
    var input = {
      offer_id: offer ? offer.id : "",
      deployment_mode: state.selection.deployment,
      contact_name: form.querySelector("[name='contact_name']").value,
      contact_email: form.querySelector("[name='contact_email']").value,
      company: form.querySelector("[name='company']").value,
      region: form.querySelector("[name='region']").value,
      capacity: form.querySelector("[name='capacity']").value,
      data_residency: form.querySelector("[name='data_residency']").value,
      network_requirements: form.querySelector("[name='network_requirements']").value,
      notes: form.querySelector("[name='notes']").value,
      contact_consent: form.querySelector("[name='contact_consent']").checked,
      idempotency_key: form.querySelector("[name='idempotency_key']").value
    };
    if (state.selection.purchase !== "request_quote") {
      setStatus(container, "[data-pc-quote-status]", "cloud-pc-fixed-order-use-deployment", "Fixed orders use the deployment order form after a quote is published.", false);
      return;
    }
    var built = H ? H.buildQuoteRequest(input, state.context.offers || []) : { ok: false, errors: ["client_unavailable"] };
    if (!built.ok) {
      var first = built.errors[0] || "quote_invalid";
      var key = "cloud-pc-error-" + String(first).replace(/_/g, "-");
      setStatus(container, "[data-pc-quote-status]", key, t("cloud-pc-error-quote-invalid", "Check the highlighted fields and try again."), false);
      return;
    }
    var button = form.querySelector("button[type='submit']");
    if (button) button.disabled = true;
    var status = container.querySelector("[data-pc-quote-status]");
    if (status) {
      status.textContent = t("cloud-pc-submitting", "Submitting quote request…");
      status.setAttribute("data-state", "busy");
    }
    readJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/private-cloud/quote-requests", {
      method: "POST",
      headers: { "Content-Type": "application/json", "Accept": "application/json" },
      body: JSON.stringify(built.payload)
    }).then(function (row) {
      if (status) {
        status.textContent = t("cloud-pc-quote-created", "Quote request {reference} submitted.", { reference: row.reference });
        status.setAttribute("data-state", "ok");
      }
      form.reset();
      try { root.localStorage.removeItem("gb-pc-quote-idempotency"); } catch (_) {}
      if (H) form.querySelector("[name='idempotency_key']").value = H.idempotencyKey(root.localStorage);
      return refresh(container, state);
    }).catch(function () {
      if (status) {
        status.textContent = t("cloud-pc-quote-failed", "Could not submit the quote request. Try again.");
        status.setAttribute("data-state", "error");
      }
    }).finally(function () {
      if (button) button.disabled = false;
    });
  }

  function renderRequests(container, state) {
    var host = container.querySelector("[data-pc-requests]");
    if (!host) return;
    var H = helper();
    var rows = state.context.quote_requests || [];
    if (!rows.length) {
      host.innerHTML = "<p role=\"status\" data-i18n=\"cloud-pc-requests-empty\">" +
        escapeHtml(t("cloud-pc-requests-empty", "No Private Cloud requests yet.")) + "</p>";
      return;
    }
    host.innerHTML = rows.map(function (row) {
      var actions = [];
      if (row.status === "submitted") actions.push("start_review");
      if (row.status === "in_review") actions.push("mark_quoted");
      if (["submitted", "in_review", "quoted"].indexOf(row.status) >= 0) actions.push("close", "withdraw");
      var billingOptions = (state.context.billing_quotes || []).map(function (quote) {
        return "<option value=\"" + escapeHtml(quote.id) + "\">" + escapeHtml(quote.quote_number || quote.id) + "</option>";
      }).join("");
      return "<article class=\"pc-card\" data-quote-request=\"" + escapeHtml(row.id) + "\" data-status=\"" + escapeHtml(row.status) + "\">" +
        "<h3>" + escapeHtml(row.provider) + " · " + escapeHtml(row.reference) + "</h3>" +
        "<p class=\"pc-card-status\">" + escapeHtml(t(H ? H.quoteStatusKey(row.status) : "cloud-pc-status-unknown", row.status)) + "</p>" +
        "<dl><div><dt data-i18n=\"cloud-pc-card-mode\">Mode</dt><dd>" + escapeHtml(row.deployment_mode) + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-xrm\">XRM contact</dt><dd>" + escapeHtml(row.xrm_contact_id || "—") + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-billing\">Billing quote</dt><dd>" + escapeHtml(row.billing_quote_id || "—") + "</dd></div></dl>" +
        (actions.indexOf("mark_quoted") >= 0
          ? "<label data-i18n=\"cloud-pc-card-billing-select\">Attach Billing quote</label><select data-pc-billing-quote>" +
            "<option value=\"\">—</option>" + billingOptions + "</select>"
          : "") +
        "<div class=\"pc-card-actions\">" + actions.map(function (action) {
          return "<button type=\"button\" data-pc-quote-action=\"" + escapeHtml(action) + "\" data-i18n=\"" +
            escapeHtml(H ? H.actionLabelKey(action) : "cloud-pc-action-unknown") + "\">" +
            escapeHtml(t(H ? H.actionLabelKey(action) : "cloud-pc-action-unknown", action.replace(/_/g, " "))) + "</button>";
        }).join("") + "</div></article>";
    }).join("");
    host.querySelectorAll("[data-pc-quote-action]").forEach(function (button) {
      button.addEventListener("click", function () {
        var card = button.closest("[data-quote-request]");
        var id = card && card.getAttribute("data-quote-request");
        var action = button.getAttribute("data-pc-quote-action");
        if (!id) return;
        var body = { action: action };
        if (action === "mark_quoted") {
          var select = card.querySelector("[data-pc-billing-quote]");
          if (select && select.value) body.billing_quote_id = select.value;
        }
        button.disabled = true;
        readJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/private-cloud/quote-requests/" +
          encodeURIComponent(id) + "/transition", {
          method: "POST",
          headers: { "Content-Type": "application/json", "Accept": "application/json" },
          body: JSON.stringify(body)
        }).then(function () { return refresh(container, state); }).catch(function () {
          setStatus(container, "[data-pc-quote-status]", "cloud-pc-request-action-failed", "Could not update the quote request. Try again.", false);
          button.disabled = false;
        });
      });
    });
  }

  function renderDeployments(container, state) {
    var host = container.querySelector("[data-pc-deployments]");
    if (!host) return;
    var H = helper();
    var rows = state.context.deployments || [];
    var quoteSelect = container.querySelector("#pc-deploy-request");
    if (quoteSelect) {
      var quoted = (state.context.quote_requests || []).filter(function (row) {
        return row.status === "quoted";
      });
      quoteSelect.innerHTML = "<option value=\"\">—</option>" + quoted.map(function (row) {
        return "<option value=\"" + escapeHtml(row.id) + "\">" + escapeHtml(row.reference + " · " + row.deployment_mode) + "</option>";
      }).join("");
    }
    if (!rows.length) {
      host.innerHTML = "<p role=\"status\" data-i18n=\"cloud-pc-deployments-empty\">" +
        escapeHtml(t("cloud-pc-deployments-empty", "No deployments yet.")) + "</p>";
      return;
    }
    host.innerHTML = rows.map(function (row) {
      var stateName = row.status;
      var actions = H ? H.deploymentActions(stateName) : [];
      if (String(row.deployment_mode || "").trim().toLowerCase() === "customer_managed") {
        actions = actions.filter(function (action) {
          return action !== "begin_provisioning" && action !== "resume_provisioning";
        });
      }
      var actionHtml = actions.map(function (action) {
        var extra = "";
        if (action === "begin_provisioning" || action === "resume_provisioning") {
          extra = "<label class=\"pc-inline-check\"><input type=\"checkbox\" data-pc-payment-received value=\"true\"><span data-i18n=\"cloud-pc-payment-received\">Payment/approval gate satisfied</span></label>";
        }
        if (action === "complete_validation") {
          extra = "<fieldset class=\"pc-checks\"><legend data-i18n=\"cloud-pc-validation-checks\">Validation checks</legend>" +
            "<label><input type=\"checkbox\" data-pc-check=\"health_ok\"><span data-i18n=\"cloud-pc-health-ok\">Health</span></label>" +
            "<label><input type=\"checkbox\" data-pc-check=\"ownership_ok\"><span data-i18n=\"cloud-pc-ownership-ok\">Ownership</span></label>" +
            "<label><input type=\"checkbox\" data-pc-check=\"routing_ok\"><span data-i18n=\"cloud-pc-routing-ok\">Routing</span></label></fieldset>";
        }
        if (action === "cleanup") {
          extra = "<fieldset class=\"pc-checks\"><legend data-i18n=\"cloud-pc-cleanup-confirm\">Cleanup confirmation</legend>" +
            "<label><input type=\"checkbox\" data-pc-cleanup=\"owned_by_seller\"><span data-i18n=\"cloud-pc-owned-by-seller\">Owned by seller</span></label>" +
            "<label><input type=\"checkbox\" data-pc-cleanup=\"unused\"><span data-i18n=\"cloud-pc-unused\">Unused</span></label>" +
            "<label><input type=\"checkbox\" data-pc-cleanup=\"approval_granted\"><span data-i18n=\"cloud-pc-cleanup-approved\">Cleanup approved</span></label></fieldset>";
        }
        return "<div class=\"pc-deployment-action\">" + extra + "<button type=\"button\" data-pc-deployment-action=\"" +
          escapeHtml(action) + "\" data-i18n=\"" + escapeHtml(H ? H.actionLabelKey(action) : "cloud-pc-action-unknown") + "\">" +
          escapeHtml(t(H ? H.actionLabelKey(action) : "cloud-pc-action-unknown", action.replace(/_/g, " "))) + "</button></div>";
      }).join("");
      return "<article class=\"pc-card\" data-deployment=\"" + escapeHtml(row.id) + "\" data-status=\"" + escapeHtml(stateName) + "\">" +
        "<h3>" + escapeHtml(row.offer_id) + " · " + escapeHtml(row.deployment_mode) + "</h3>" +
        "<p class=\"pc-card-status\">" + escapeHtml(t(H ? H.deploymentStatusKey(stateName) : "cloud-pc-status-unknown", stateName)) + "</p>" +
        "<dl><div><dt data-i18n=\"cloud-pc-card-ownership\">Ownership</dt><dd>" + escapeHtml(row.ownership) + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-operator\">Operator</dt><dd>" + escapeHtml(row.operator) + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-location\">Data location</dt><dd>" + escapeHtml(row.data_location) + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-billing-start\">Billing start</dt><dd>" + escapeHtml(row.billing_start) + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-ready\">Infrastructure / workspace ready</dt><dd>" +
        (row.infrastructure_ready ? "yes" : "no") + " / " + (row.workspace_ready ? "yes" : "no") + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-linked-quote\">Linked quote request</dt><dd>" + escapeHtml(row.quote_request_id || "—") + "</dd></div>" +
        "<div><dt data-i18n=\"cloud-pc-card-resource\">External resource</dt><dd>" + escapeHtml(row.external_resource_id || "—") + "</dd></div></dl>" +
        "<div class=\"pc-card-actions\">" + actionHtml + "</div></article>";
    }).join("");
    host.querySelectorAll("[data-pc-deployment-action]").forEach(function (button) {
      button.addEventListener("click", function () {
        var card = button.closest("[data-deployment]");
        var id = card && card.getAttribute("data-deployment");
        var action = button.getAttribute("data-pc-deployment-action");
        if (!id || !card) return;
        var wrapper = button.closest(".pc-deployment-action") || card;
        var body = { action: action };
        if (action === "begin_provisioning" || action === "resume_provisioning") {
          var pay = wrapper.querySelector("[data-pc-payment-received]");
          body.payment_received = Boolean(pay && pay.checked);
        }
        if (action === "complete_validation") {
          var checks = { health_ok: false, ownership_ok: false, routing_ok: false };
          wrapper.querySelectorAll("[data-pc-check]").forEach(function (input) {
            checks[input.getAttribute("data-pc-check")] = input.checked;
          });
          body.validation = checks;
        }
        if (action === "cleanup") {
          wrapper.querySelectorAll("[data-pc-cleanup]").forEach(function (input) {
            body[input.getAttribute("data-pc-cleanup")] = input.checked;
          });
        }
        button.disabled = true;
        readJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/private-cloud/deployments/" +
          encodeURIComponent(id) + "/transition", {
          method: "POST",
          headers: { "Content-Type": "application/json", "Accept": "application/json" },
          body: JSON.stringify(body)
        }).then(function () { return refresh(container, state); }).catch(function () {
          setStatus(container, "[data-pc-deployment-status]", "cloud-pc-deployment-action-failed", "Could not update the deployment. Try again.", false);
          button.disabled = false;
        });
      });
    });
  }

  function createDeployment(container, state) {
    var H = helper();
    var form = container.querySelector("[data-pc-deploy-form]");
    if (!form || !H) return;
    var quoteId = form.querySelector("[name='quote_request_id']").value;
    var input = {
      offer_id: form.querySelector("[name='offer_id']").value,
      purchase_mode: "fixed_order",
      deployment_mode: form.querySelector("[name='deployment_mode']").value,
      sku: form.querySelector("[name='sku']").value,
      region: form.querySelector("[name='region']").value,
      operating_party: form.querySelector("[name='operating_party']").value,
      quoted_price_cents: Number(form.querySelector("[name='quoted_price_cents']").value),
      currency: form.querySelector("[name='currency']").value,
      quote_request_id: quoteId || null,
      workspace_id: null,
      prerequisites_checked: form.querySelector("[name='prerequisites_checked']").checked
    };
    var built = H.buildDeploymentRequest(input);
    if (!built.ok) {
      setStatus(container, "[data-pc-deployment-status]", "cloud-pc-error-deployment-invalid", "Check the deployment details and try again.", false);
      return;
    }
    readJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/private-cloud/deployments", {
      method: "POST",
      headers: { "Content-Type": "application/json", "Accept": "application/json" },
      body: JSON.stringify(built.payload)
    }).then(function () {
      setStatus(container, "[data-pc-deployment-status]", "cloud-pc-deployment-created", "Deployment created.", true);
      return refresh(container, state);
    }).catch(function () {
      setStatus(container, "[data-pc-deployment-status]", "cloud-pc-deployment-create-failed", "Could not create the deployment. Check the quote, offer modes and prerequisites.", false);
    });
  }

  function refresh(container, state) {
    var billingQuotes = (state.context && state.context.billing_quotes) || [];
    return readJson("/api/cloud/organizations/" + encodeURIComponent(state.org) + "/private-cloud/context").then(function (context) {
      context.billing_quotes = billingQuotes;
      state.context = context;
      render(container, state);
    }).catch(function () {
      var status = container.querySelector("[data-pc-quote-status]");
      if (status) {
        status.textContent = t("cloud-pc-load-failed", "Could not load Private Cloud details. Try again.");
        status.setAttribute("data-state", "error");
      }
    });
  }

  function mount(container) {
    if (!container || container.__privateCloudController) return Promise.resolve(null);
    var state = { org: null, context: null, selection: selectedModes(container) };
    container.__privateCloudController = { reload: function () { if (state.org) return refresh(container, state); } };
    return resolveOrganization(readJson).then(function (org) {
      if (!org) {
        container.innerHTML = "<p role=\"status\" aria-live=\"polite\" data-i18n=\"cloud-offers-select-org\">" +
          escapeHtml(t("cloud-offers-select-org", "Please select or create an organization first.")) + "</p>";
        return null;
      }
      state.org = org;
      return readJson("/api/cloud/organizations/" + encodeURIComponent(org) + "/private-cloud/context").then(function (context) {
        state.context = context;
        state.context.billing_quotes = state.context.billing_quotes || [];
        return readJson("/api/cloud/organizations/" + encodeURIComponent(org) + "/private-cloud/billing-quotes")
          .then(function (quotes) { state.context.billing_quotes = quotes.billing_quotes || []; })
          .catch(function () { state.context.billing_quotes = []; })
          .then(function () { render(container, state); return state; });
      });
    }).catch(function () {
      container.innerHTML = "<p role=\"alert\" data-i18n=\"cloud-pc-load-failed\">" +
        escapeHtml(t("cloud-pc-load-failed", "Could not load Private Cloud details. Try again.")) + "</p>";
      return null;
    });
  }

  function autoMount() {
    if (!root || !root.document || typeof root.document.querySelectorAll !== "function") return;
    root.document.querySelectorAll("[data-private-cloud-delivery]").forEach(function (node) {
      mount(node);
    });
  }


  function initPrivateCloudPage() {
    if (!root || !root.document) return null;
    var document = root.document;
    var page = document.querySelector("[data-private-cloud-page]");
    if (!page) return null;
    if (document.querySelector("[data-private-cloud-delivery]")) return null;
    var D = root.GBPrivateCloudDelivery || {};
    var state = { orgId: "", offers: [], offerId: "", mode: null, requests: [], deployments: [], busy: false, loading: false };
    var orgSelect = document.getElementById("private-cloud-org");
    var status = document.getElementById("private-cloud-status");
    var offerBox = document.getElementById("private-cloud-offers");
    var compareBox = document.getElementById("private-cloud-compare");
    var modeBox = document.getElementById("private-cloud-modes");
    var quoteForm = document.getElementById("private-cloud-quote-form");
    var orderForm = document.getElementById("private-cloud-order-form");
    var quoteStatus = document.getElementById("private-cloud-quote-status");
    var orderStatus = document.getElementById("private-cloud-order-status");
    var requestsBox = document.getElementById("private-cloud-requests");
    var deploymentsBox = document.getElementById("private-cloud-deployments");
    var refreshButton = document.getElementById("private-cloud-refresh");
    var t = function (key, fallback, params) {
      if (root.gbT) return root.gbT(key, fallback, params);
      var text = fallback == null ? key : String(fallback);
      if (params) Object.keys(params).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    };
    function esc(value) {
      return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
        return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
      });
    }
    function csrfToken() {
      try {
        if (root.GBSecurity && typeof root.GBSecurity.csrfToken === "function") {
          var live = root.GBSecurity.csrfToken();
          if (live) return live;
        }
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        return match ? decodeURIComponent(match[1]) : "";
      } catch (_) { return ""; }
    }
    function apiFetch(url, init) {
      var opts = Object.assign({ credentials: "same-origin" }, init || {});
      var headers = Object.assign({ Accept: "application/json" }, (init && init.headers) || {});
      var method = String(opts.method || "GET").toUpperCase();
      if (method !== "GET" && method !== "HEAD") {
        if (!headers["Content-Type"]) headers["Content-Type"] = "application/json";
        var csrf = csrfToken();
        if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
      }
      opts.headers = headers;
      var fetcher = root.cloudFetch || root.fetch;
      return Promise.resolve(fetcher(url, opts)).then(function (response) {
        return response.text().then(function (text) {
          var data = {};
          try { data = text ? JSON.parse(text) : {}; } catch (_) { data = { message: text }; }
          return { ok: response.ok, status: response.status, data: data };
        });
      });
    }
    function setStatus(node, message, isError) {
      if (!node) return;
      node.textContent = message || "";
      if (node.classList) node.classList.toggle("is-error", !!isError);
    }
    function setBusy(value) {
      state.busy = !!value;
      [quoteForm, orderForm].forEach(function (form) {
        if (!form) return;
        var submit = form.querySelector('button[type="submit"]');
        if (submit) submit.disabled = state.busy;
      });
    }
    function queryParam(name) {
      try { return new URLSearchParams((root.location && root.location.search) || "").get(name) || ""; }
      catch (_) { return ""; }
    }
    function filterOffersForQuery(offers, providerQuery) {
      if (!providerQuery) return { offers: offers, unavailable: false };
      var wanted = String(providerQuery).trim().toLowerCase();
      var matched = offers.filter(function (offer) {
        return String(offer.provider || "").trim().toLowerCase() === wanted ||
          String(offer.seller || "").trim().toLowerCase() === wanted ||
          String(offer.seller || "").trim().toLowerCase().replace(/[^a-z0-9]+/g, "-") === wanted;
      });
      return { offers: matched, unavailable: matched.length === 0 };
    }
    function selectedOffer() { return D.findOffer(state.offers, state.offerId); }
    function modeKey(mode) { return mode ? mode.purchase + ":" + mode.deployment : ""; }
    function selectedMode(offer) {
      if (!state.mode) return null;
      return D.enabledModes(offer).filter(function (mode) { return modeKey(mode) === state.mode; })[0] || null;
    }
    function modeLabel(mode) {
      var purchase = mode.purchase === "fixed_order"
        ? t("cloud-private-cloud-fixed-order", "Configured order")
        : t("cloud-private-cloud-request-quote", "Request quote");
      var deployment = mode.deployment === "customer_managed"
        ? t("cloud-private-cloud-customer-managed", "Customer-managed installation")
        : t("cloud-private-cloud-provider-managed", "Provider-managed deployment");
      return purchase + " — " + deployment;
    }
    function renderOffers() {
      offerBox.textContent = "";
      if (!state.offers.length) {
        offerBox.innerHTML = '<p data-private-cloud-empty>' + esc(t("cloud-private-cloud-empty-offers", "No Private Cloud offers are published for this selection.")) + '</p>';
        renderSelection();
        return;
      }
      state.offers.forEach(function (offer) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = "pc-offer-card";
        button.setAttribute("data-private-cloud-offer", String(offer.id || ""));
        button.setAttribute("aria-pressed", String(offer.id) === String(state.offerId) ? "true" : "false");
        button.innerHTML = '<strong>' + esc(offer.display_name || offer.id) + '</strong>' +
          '<span>' + esc(offer.provider || "") + ' · ' + esc(D.priceText ? D.priceText(offer, { t: t }) : "") + '</span>' +
          '<span class="pc-offer-summary">' + esc(offer.summary || "") + '</span>';
        button.addEventListener("click", function () {
          state.offerId = String(offer.id || "");
          var modes = D.enabledModes(offer);
          state.mode = modes.length ? modeKey(modes[0]) : null;
          renderOffers();
        });
        offerBox.appendChild(button);
      });
      renderSelection();
    }
    function renderSelection() {
      var offer = selectedOffer();
      if (!offer) {
        compareBox.textContent = "";
        modeBox.textContent = "";
        if (quoteForm) quoteForm.hidden = true;
        if (orderForm) orderForm.hidden = true;
        return;
      }
      var comparison = offer.comparison || {};
      var fieldKey = {
        operator_upgrades_backups: ["cloud-private-cloud-operator", "Who operates upgrades and backups"],
        support: ["cloud-private-cloud-support", "Support responsibility"],
        region_residency: ["cloud-private-cloud-region-residency", "Region and residency"],
        capacity: ["cloud-private-cloud-capacity", "Capacity"],
        data_separation: ["cloud-private-cloud-separation", "Data separation"],
        retention: ["cloud-private-cloud-retention", "Retention"],
        network_requirements: ["cloud-private-cloud-network", "Network requirements"],
        availability: ["cloud-private-cloud-availability", "Availability"],
        included_ai_usage: ["cloud-private-cloud-ai-usage", "Included AI usage"],
        setup_charges: ["cloud-private-cloud-setup-charges", "Setup charges"],
        recurring_charges: ["cloud-private-cloud-recurring-charges", "Recurring charges"]
      };
      var rows = Object.keys(fieldKey).map(function (key) {
        return '<div><dt>' + esc(t(fieldKey[key][0], fieldKey[key][1])) + '</dt><dd>' + esc(comparison[key] || "") + '</dd></div>';
      }).join("");
      compareBox.innerHTML = '<h3>' + esc(t("cloud-private-cloud-compare", "Provider and deployment comparison")) + '</h3>' +
        '<p class="pc-price" data-private-cloud-price>' + esc(D.priceText ? D.priceText(offer, { t: t }) : "") + '</p>' +
        '<dl class="pc-compare-grid">' + rows + '</dl>';
      var modes = D.enabledModes(offer);
      if (!state.mode || !selectedMode(offer)) state.mode = modes.length ? modeKey(modes[0]) : null;
      modeBox.innerHTML = '<fieldset class="delivery-choice"><legend>' + esc(t("cloud-private-cloud-modes", "How to buy and where it runs")) + '</legend>' +
        modes.map(function (mode) {
          var key = modeKey(mode);
          return '<label><input type="radio" name="private_cloud_mode" value="' + esc(key) + '"' +
            (key === state.mode ? ' checked' : '') + '><span>' + esc(modeLabel(mode)) + '</span></label>';
        }).join("") + '</fieldset>';
      Array.prototype.forEach.call(modeBox.querySelectorAll('input[name="private_cloud_mode"]'), function (input) {
        input.addEventListener("change", function () {
          state.mode = input.value;
          renderRequirementForms(offer);
        });
      });
      renderRequirementForms(offer);
    }
    function renderRequirementForms(offer) {
      var mode = selectedMode(offer);
      var isQuote = mode && mode.purchase === "request_quote";
      var isOrder = mode && mode.purchase === "fixed_order";
      if (quoteForm) quoteForm.hidden = !isQuote;
      if (orderForm) orderForm.hidden = !isOrder;
      if (isQuote) {
        var regionSelect = quoteForm.querySelector('[name="region"]');
        regionSelect.innerHTML = (offer.allowed_regions || []).map(function (region) {
          return '<option value="' + esc(region) + '">' + esc(region) + '</option>';
        }).join("");
        quoteForm.querySelector('[name="offer_id"]').value = offer.id;
        quoteForm.querySelector('[name="deployment_mode"]').value = mode.deployment;
        if (quoteStatus) quoteStatus.textContent = t("cloud-private-cloud-quote-note", "A quote request creates no charge, invoice, subscription or server order.");
      }
      if (isOrder) {
        var regionOrder = orderForm.querySelector('[name="region"]');
        regionOrder.innerHTML = (offer.allowed_regions || []).map(function (region) {
          return '<option value="' + esc(region) + '">' + esc(region) + '</option>';
        }).join("");
        var skuSelect = orderForm.querySelector('[name="sku"]');
        skuSelect.innerHTML = (offer.supported_skus || []).map(function (sku) {
          return '<option value="' + esc(sku) + '">' + esc(sku) + '</option>';
        }).join("");
        orderForm.querySelector('[name="offer_id"]').value = offer.id;
        orderForm.querySelector('[name="deployment_mode"]').value = mode.deployment;
        var readinessBox = orderForm.querySelector('[data-customer-readiness]');
        if (readinessBox) readinessBox.hidden = mode.deployment !== "customer_managed";
        var price = D.effectivePrice(offer);
        var priceInput = orderForm.querySelector('[name="quoted_price_cents"]');
        if (price.kind === "starting_at") priceInput.value = String(price.amount_cents);
        orderForm.querySelector('[name="currency"]').value = price.currency || "USD";
        if (orderStatus) orderStatus.textContent = "";
      }
    }
    function renderRequests() {
      requestsBox.textContent = "";
      if (!state.requests.length) {
        requestsBox.innerHTML = '<p data-private-cloud-empty>' + esc(t("cloud-private-cloud-no-requests", "No Private Cloud requests in this workspace.")) + '</p>';
        return;
      }
      var list = document.createElement("ul");
      state.requests.forEach(function (row) {
        var item = document.createElement("li");
        var statusLabels = {
          submitted: ["cloud-private-cloud-status-submitted", "Submitted"],
          in_review: ["cloud-private-cloud-status-in-review", "In review"],
          quoted: ["cloud-private-cloud-status-quoted", "Quoted"],
          closed: ["cloud-private-cloud-status-closed", "Closed"],
          withdrawn: ["cloud-private-cloud-status-withdrawn", "Withdrawn"]
        };
        var spec = statusLabels[row.status] || ["cloud-private-cloud-status-unknown", "Status unavailable"];
        item.textContent = String(row.provider || "") + " · " + String(row.reference || "") + " — " +
          t(spec[0], spec[1]) + " · " + String(row.deployment_mode || "");
        list.appendChild(item);
      });
      requestsBox.appendChild(list);
    }
    function renderDeployments() {
      deploymentsBox.textContent = "";
      if (!state.deployments.length) {
        deploymentsBox.innerHTML = '<p data-private-cloud-empty>' + esc(t("cloud-private-cloud-no-deployments", "No Private Cloud deployments in this workspace.")) + '</p>';
        return;
      }
      var list = document.createElement("ul");
      state.deployments.forEach(function (row) {
        var readiness = D.deploymentReadiness ? D.deploymentReadiness(row) : { status: row.status };
        var item = document.createElement("li");
        item.setAttribute("data-private-cloud-deployment", String(row.id || ""));
        item.innerHTML = '<strong>' + esc(row.offer_id || "") + '</strong> · ' + esc(row.provider || "") +
          ' · ' + esc(readiness.status || "") +
          '<span class="pc-readiness">' +
          esc(t("cloud-private-cloud-infrastructure-ready", "Infrastructure ready")) + ': ' + esc(readiness.infrastructureReady ? t("cloud-migrations-yes", "Yes") : t("cloud-migrations-no", "No")) +
          ' · ' + esc(t("cloud-private-cloud-workspace-ready", "Workspace ready")) + ': ' + esc(readiness.workspaceReady ? t("cloud-migrations-yes", "Yes") : t("cloud-migrations-no", "No")) +
          '</span>' +
          (readiness.missingPrerequisites && readiness.missingPrerequisites.length
            ? '<span class="pc-prereq">' + esc(t("cloud-private-cloud-prereq", "Missing prerequisite")) + ': ' + esc(readiness.missingPrerequisites.join("; ")) + '</span>'
            : '') +
          '<span class="pc-next">' + esc(t(readiness.nextStepKey || "cloud-private-cloud-next-pending", "")) + '</span>';
        list.appendChild(item);
      });
      deploymentsBox.appendChild(list);
    }
    function loadOffers() {
      return apiFetch("/api/cloud/plans", { method: "GET", headers: { Accept: "application/json" } }).then(function (result) {
        if (!result.ok) throw new Error("plans");
        var all = D.offersFromPlans ? D.offersFromPlans(result.data) : [];
        var filtered = filterOffersForQuery(all, queryParam("provider"));
        state.offers = filtered.offers;
        var requested = queryParam("offer") || queryParam("plan");
        var match = D.findOffer ? D.findOffer(state.offers, requested) : null;
        state.offerId = match ? String(match.id) : (state.offers[0] ? String(state.offers[0].id) : "");
        var offer = selectedOffer();
        var modes = offer && D.enabledModes ? D.enabledModes(offer) : [];
        var requestedMode = queryParam("deployment_mode");
        state.mode = null;
        if (modes.length) {
          var wanted = String(requestedMode || "").trim().toLowerCase();
          var mode = modes.filter(function (candidate) {
            return !wanted || String(candidate.deployment || "").toLowerCase() === wanted ||
              String(candidate.deployment || "").toLowerCase().replace(/_/g, "-") === wanted;
          })[0] || modes[0];
          state.mode = modeKey(mode);
        }
        if (filtered.unavailable) {
          offerBox.innerHTML = '<p data-private-cloud-empty>' + esc(t("cloud-private-cloud-provider-unavailable", "This provider is unavailable for Private Cloud. Choose another provider.")) + '</p>';
          compareBox.textContent = "";
          modeBox.textContent = "";
          if (quoteForm) quoteForm.hidden = true;
          if (orderForm) orderForm.hidden = true;
        } else {
          renderOffers();
        }
      });
    }
    function loadOrgData() {
      if (!state.orgId) return Promise.resolve();
      return Promise.all([
        apiFetch(D.quoteEndpoint(state.orgId), { method: "GET" }),
        apiFetch(D.deploymentsEndpoint(state.orgId), { method: "GET" })
      ]).then(function (results) {
        state.requests = results[0].ok && results[0].data && Array.isArray(results[0].data.quote_requests)
          ? results[0].data.quote_requests : [];
        state.deployments = results[1].ok && results[1].data && Array.isArray(results[1].data.deployments)
          ? results[1].data.deployments : [];
        renderRequests();
        renderDeployments();
      });
    }
    function loadOrganizations() {
      return apiFetch("/api/cloud/organizations", { method: "GET" }).then(function (result) {
        if (!result.ok) throw new Error("organizations");
        var orgs = result.data && Array.isArray(result.data.organizations) ? result.data.organizations : [];
        orgSelect.textContent = "";
        orgs.forEach(function (org) {
          var option = document.createElement("option");
          option.value = String(org.id || "");
          option.textContent = String(org.name || org.id || "");
          orgSelect.appendChild(option);
        });
        var requested = queryParam("org");
        var match = orgs.filter(function (org) { return String(org.id) === requested; })[0] || orgs[0];
        state.orgId = match ? String(match.id) : "";
        if (orgSelect.value !== state.orgId) orgSelect.value = state.orgId;
        return loadOrgData();
      });
    }
    function submitQuote(event) {
      if (event && event.preventDefault) event.preventDefault();
      if (state.busy) return;
      var offer = selectedOffer();
      var mode = selectedMode(offer);
      if (!offer || !mode) return;
      var form = new FormData(quoteForm);
      var input = {};
      form.forEach(function (value, key) { input[key] = typeof value === "string" ? value : ""; });
      input.offer_id = offer.id;
      input.deployment_mode = mode.deployment;
      input.contact_consent = !!quoteForm.querySelector('[name="contact_consent"]:checked');
      input.idempotency_key = D.ensureQuoteKey ? D.ensureQuoteKey(root.sessionStorage || null, input) : "";
      var built = D.buildQuoteRequest(input, state.offers);
      if (!built.ok) {
        setStatus(quoteStatus, t("cloud-private-cloud-quote-invalid", "Complete the required quote fields and consent.") + " " + built.errors.join(", "), true);
        return;
      }
      setBusy(true);
      setStatus(quoteStatus, t("cloud-private-cloud-quote-submitting", "Submitting quote request…"), false);
      apiFetch(D.quoteEndpoint(state.orgId), { method: "POST", body: JSON.stringify(built.payload) })
        .then(function (result) {
          if (!result.ok) {
            var detail = result.data && (result.data.message || result.data.error || result.data.detail);
            throw new Error(detail || "request");
          }
          setStatus(quoteStatus, t("cloud-private-cloud-quote-submitted", "Quote request received. Track it below."), false);
          return loadOrgData();
        }).catch(function (error) {
          setStatus(quoteStatus, t("cloud-private-cloud-quote-error", "Could not submit the quote request.") + (error && error.message ? " " + error.message : ""), true);
        }).finally(function () { setBusy(false); });
    }
    function submitOrder(event) {
      if (event && event.preventDefault) event.preventDefault();
      if (state.busy) return;
      var offer = selectedOffer();
      var mode = selectedMode(offer);
      if (!offer || !mode) return;
      var form = new FormData(orderForm);
      var input = {};
      form.forEach(function (value, key) { input[key] = typeof value === "string" ? value : ""; });
      input.offer_id = offer.id;
      input.deployment_mode = mode.deployment;
      input.purchase_mode = "fixed_order";
      input.options = String(input.options || "").split(/[\n,]/).map(function (item) { return item.trim(); }).filter(Boolean);
      input.quoted_price_cents = Number(input.quoted_price_cents);
      input.customer_managed_readiness = {
        region_ok: !!orderForm.querySelector('[name="readiness_region"]:checked'),
        network_ok: !!orderForm.querySelector('[name="readiness_network"]:checked'),
        capacity_ok: !!orderForm.querySelector('[name="readiness_capacity"]:checked'),
        ownership_ok: !!orderForm.querySelector('[name="readiness_ownership"]:checked')
      };
      var built = D.buildConfiguredOrder(input, state.offers);
      if (!built.ok) {
        setStatus(orderStatus, t("cloud-private-cloud-order-invalid", "Complete the order prerequisites before continuing.") + " " + built.errors.join(", "), true);
        return;
      }
      setBusy(true);
      setStatus(orderStatus, t("cloud-private-cloud-order-submitting", "Recording deployment request…"), false);
      apiFetch(D.deploymentsEndpoint(state.orgId), { method: "POST", body: JSON.stringify(built.payload) })
        .then(function (result) {
          if (!result.ok) {
            var detail = result.data && (result.data.message || result.data.error || result.data.detail);
            throw new Error(detail || "request");
          }
          setStatus(orderStatus, t("cloud-private-cloud-order-created", "Deployment request recorded."), false);
          return loadOrgData();
        }).catch(function (error) {
          setStatus(orderStatus, t("cloud-private-cloud-order-error", "Could not record the deployment request.") + (error && error.message ? " " + error.message : ""), true);
        }).finally(function () { setBusy(false); });
    }
    function refresh() {
      setStatus(status, t("cloud-private-cloud-loading", "Loading Private Cloud offers…"), false);
      return Promise.all([loadOffers(), loadOrganizations()]).then(function () {
        setStatus(status, t("cloud-private-cloud-ready", "Offers and requests loaded."), false);
      }).catch(function () {
        setStatus(status, t("cloud-private-cloud-error", "Could not load Private Cloud information."), true);
      });
    }
    orgSelect.addEventListener("change", function () {
      state.orgId = orgSelect.value;
      loadOrgData();
    });
    if (refreshButton) refreshButton.addEventListener("click", refresh);
    if (quoteForm) quoteForm.addEventListener("submit", submitQuote);
    if (orderForm) orderForm.addEventListener("submit", submitOrder);
    refresh();
    return state;
  }


  return {
    mount: mount,
    autoMount: autoMount,
    comparisonRows: comparisonRows,
    renderComparisonTable: renderComparisonTable,
    matchingOffer: matchingOffer,
    initPrivateCloudPage: initPrivateCloudPage
  };
});
