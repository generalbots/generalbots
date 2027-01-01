/* #4236 — Cloud Private Cloud offer, quote request and deployment page. */
(function (root) {
  "use strict";

  function initPrivateCloudPage() {
    if (typeof document === "undefined") return null;
    var page = document.querySelector("[data-private-cloud-page]");
    if (!page) return null;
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

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", initPrivateCloudPage, { once: true });
    } else {
      initPrivateCloudPage();
    }
  }
  if (typeof module !== "undefined" && module.exports) module.exports = { initPrivateCloudPage: initPrivateCloudPage };
})(typeof window !== "undefined" ? window : this);
