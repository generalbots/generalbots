/* #4239 — Provider workspace data loaders and UI events. */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBProviderWorkspaceActions = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var QUOTA_LIMIT_FIELDS = [
    ["storage_bytes", "provider-offer-quota-storage-bytes", "5368709120"],
    ["bots", "provider-offer-quota-bots", "5"],
    ["users", "provider-offer-quota-users", "5"],
    ["apps", "provider-offer-quota-apps", "5"],
    ["kb_documents", "provider-offer-quota-kb-documents", "50"],
    ["messages_per_day", "provider-offer-quota-messages-per-day", "200"],
    ["api_calls_per_day", "provider-offer-quota-api-calls-per-day", "2000"],
    ["emails_per_day", "provider-offer-quota-emails-per-day", "100"],
    ["builds_per_day", "provider-offer-quota-builds-per-day", "20"],
    ["uploads_per_hour", "provider-offer-quota-uploads-per-hour", "30"],
    ["llm_tokens_per_day", "provider-offer-quota-llm-tokens-per-day", "100000"],
    ["llm_tokens_per_month", "provider-offer-quota-llm-tokens-per-month", "2000000"],
    ["llm_spend_micros_per_day", "provider-offer-quota-llm-spend-micros-per-day", "1000000"],
    ["llm_spend_micros_per_month", "provider-offer-quota-llm-spend-micros-per-month", "10000000"],
    ["throughput_per_minute", "provider-offer-quota-throughput-per-minute", "120"],
    ["concurrency", "provider-offer-quota-concurrency", "5"]
  ];

  function safeExternalUrl(url) {
    if (typeof url !== "string") return "";
    if (url.charAt(0) === "/" && url.charAt(1) !== "/") return url;
    if (/^https?:\/\//i.test(url)) return url;
    return "";
  }

  function fallbackCopy(value) {
    if (typeof document === "undefined" || !document.createElement) return false;
    try {
      var area = document.createElement("textarea");
      area.value = value;
      area.setAttribute("readonly", "readonly");
      area.style.position = "fixed";
      area.style.opacity = "0";
      document.body.appendChild(area);
      if (area.select) area.select();
      var copied = typeof document.execCommand === "function" && document.execCommand("copy");
      document.body.removeChild(area);
      return Boolean(copied);
    } catch (_) {
      return false;
    }
  }

  function copyText(text) {
    var value = String(text || "");
    if (typeof navigator !== "undefined" && navigator.clipboard && navigator.clipboard.writeText) {
      return navigator.clipboard.writeText(value).then(function () { return true; }, function () { return fallbackCopy(value); });
    }
    return Promise.resolve(fallbackCopy(value));
  }

  function create(app) {
    var tr = app.tr;
    var esc = app.esc;
    var core = app.core;

    function state() { return app.state; }
    function el(id) {
      return app.rootNode.querySelector("#" + id) || (typeof document !== "undefined" ? document.getElementById(id) : null);
    }
    function setStatus(message, isError) { app.setStatus(message, isError); }

    function loadCustomers(token, providerId) {
      if (!app.hasScope("customers_search")) return Promise.resolve();
      var st = state();
      var seq = ++st.searchSeq;
      var controller = app.api.requestController(st.searchController);
      st.searchController = controller;
      var params = new URLSearchParams();
      if (st.query.q) params.set("q", st.query.q);
      if (st.query.status) params.set("status", st.query.status);
      if (st.query.cursor) params.set("cursor", st.query.cursor);
      if (st.query.limit) params.set("limit", st.query.limit);
      var suffix = params.toString();
      return app.api.request("/" + encodeURIComponent(providerId) + "/customers" + (suffix ? "?" + suffix : ""),
        { signal: controller ? controller.signal : undefined }
      ).then(function (data) {
        if (seq !== st.searchSeq || !app.isCurrent(token, providerId)) return;
        st.cache.customers = data;
        app.renderCustomers(data);
      }).catch(function (error) {
        if (seq !== st.searchSeq) return;
        app.handleError(error, token, providerId);
      });
    }

    function openCustomer(customerId, push) {
      var st = state();
      if (!customerId || !app.hasScope("customers_detail") || !st.active) return;
      var token = st.activeToken;
      var providerId = st.active.provider_org_id;
      clearDetail(st);
      var controller = app.api.requestController(null);
      st.detailController = controller;
      var signal = controller ? controller.signal : undefined;
      st.query.customerId = customerId;
      app.updateUrl(!push);
      Promise.all([
        app.api.request("/" + encodeURIComponent(providerId) + "/customers/" + encodeURIComponent(customerId), { signal: signal }),
        app.api.request("/" + encodeURIComponent(providerId) + "/customers/" + encodeURIComponent(customerId) + "/timeline", { signal: signal })
      ]).then(function (results) {
        if (st.detailController !== controller || !app.isCurrent(token, providerId) || st.query.customerId !== customerId) return;
        st.cache.detail = results[0];
        st.cache.timeline = results[1];
        app.renderDetail();
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function clearDetail(st) {
      if (st.detailController) st.detailController.abort();
      st.detailController = null;
      delete st.cache.detail;
      delete st.cache.timeline;
      if (st.els.detail) st.els.detail.hidden = true;
      if (st.els.detailBody) st.els.detailBody.innerHTML = "";
    }

    function closeCustomer() {
      var st = state();
      if (!st.active) return;
      clearDetail(st);
      st.query.customerId = null;
      app.updateUrl(true);
    }

    function loadProducts(token, providerId) {
      if (!app.hasScope("products_read")) return;
      var st = state();
      var controller = app.api.requestController(null);
      var signal = controller ? controller.signal : undefined;
      Promise.all([
        app.api.request("/" + encodeURIComponent(providerId) + "/products", { signal: signal }),
        app.api.request("/" + encodeURIComponent(providerId) + "/offers", { signal: signal }),
        app.api.request("/" + encodeURIComponent(providerId) + "/ai/offers", { signal: signal })
          .catch(function () { return { offers: [], packs: [] }; }),
        app.api.request("/" + encodeURIComponent(providerId) + "/plans/audit", { signal: signal })
          .catch(function () { return { entries: [] }; })
      ]).then(function (results) {
        if (!app.isCurrent(token, providerId)) return;
        st.cache.products = results[0].products || [];
        st.cache.offers = results[1].offers || [];
        st.cache.aiProducts = results[2] || { offers: [], packs: [] };
        st.cache.planAudit = results[3] && Array.isArray(results[3].entries) ? results[3].entries : [];
        app.renderProducts();
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function loadBilling(token, providerId) {
      if (!app.hasScope("billing_read")) return;
      var st = state();
      var controller = app.api.requestController(null);
      var signal = controller ? controller.signal : undefined;
      Promise.all([
        app.api.request("/" + encodeURIComponent(providerId) + "/billing/invoices", { signal: signal }),
        app.api.request("/" + encodeURIComponent(providerId) + "/billing/quotes", { signal: signal }),
        app.api.request("/" + encodeURIComponent(providerId) + "/ai/usage", { signal: signal })
          .catch(function () { return { totals_by_currency: [] }; })
      ]).then(function (results) {
        if (!app.isCurrent(token, providerId)) return;
        st.cache.invoices = results[0].invoices || [];
        st.cache.quotes = results[1].quotes || [];
        st.cache.aiUsage = results[2] || { totals_by_currency: [] };
        app.renderBilling();
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function loadGrants(token, providerId) {
      var st = state();
      if (!app.hasScope("grants_manage")) { st.cache.grants = null; app.renderGrants(); return; }
      var controller = app.api.requestController(null);
      var signal = controller ? controller.signal : undefined;
      app.api.request("/" + encodeURIComponent(providerId) + "/grants", { signal: signal }).then(function (data) {
        if (!app.isCurrent(token, providerId)) return;
        st.cache.grants = data;
        app.renderGrants();
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function loadOnboarding(token, providerId, signal) {
      return app.api.request("/" + encodeURIComponent(providerId) + "/onboarding", { signal: signal }).then(function (data) {
        if (!app.isCurrent(token, providerId)) return;
        var st = state();
        st.cache.onboarding = data;
        app.renderOnboarding(data);
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function loadAll(token, providerId, signal) {
      var st = state();
      var q = new URLSearchParams();
      q.set("period_days", String(st.query.periodDays || 30));
      q.set("timezone", st.query.timezone || (st.active && st.active.timezone) || "UTC");
      q.set("currency", st.query.currency || (st.active && st.active.default_currency) || "USD");
      app.api.request("/" + encodeURIComponent(providerId) + "/overview?" + q.toString(), { signal: signal }).then(function (data) {
        if (!app.isCurrent(token, providerId)) return;
        st.cache.overview = data;
        app.renderOverview(data);
        app.fillControls();
      }).catch(function (error) { app.handleError(error, token, providerId); });
      loadOnboarding(token, providerId, signal);
      loadCustomers(token, providerId);
      loadProducts(token, providerId);
      loadBilling(token, providerId);
      loadGrants(token, providerId);
    }

    function performHandoff(target, objectId, objectKind) {
      var st = state();
      if (!st.active || !objectId) return;
      var providerId = st.active.provider_org_id;
      var token = st.activeToken;
      var params = new URLSearchParams();
      params.set("target", target);
      params.set("object_id", objectId);
      if (objectKind) params.set("object_kind", objectKind);
      app.updateUrl(true);
      app.api.request("/" + encodeURIComponent(providerId) + "/handoff?" + params.toString(), {}).then(function (response) {
        if (!app.isCurrent(token, providerId)) return;
        var result = core.handoffResult(response);
        if (!result.allowed) {
          setStatus(tr(result.messageKey || "provider-handoff-blocked", "This destination is not available for the selected object."), true);
          return;
        }
        window.location.assign(result.url);
      }).catch(function (error) { app.handleError(error, token, providerId); });
    }

    function promptReason(messageKey, fallback, done) {
      var token = state().activeToken, providerId = state().active.provider_org_id;
      var ask = typeof window.gbPrompt === "function"
        ? window.gbPrompt(tr(messageKey, fallback), "")
        : Promise.resolve("");
      return ask.then(function (reason) {
        if (!app.isCurrent(token, providerId)) return null;
        var text = String(reason == null ? "" : reason).trim();
        if (text.length < 4) {
          setStatus(tr("cloud-provider-reason-required", "Enter a reason of at least 4 characters."), true);
          return null;
        }
        return done(text, token, providerId);
      });
    }

    function quotaLimitValue(raw) {
      var text = String(raw == null ? "" : raw).trim();
      if (!text) return undefined;
      if (/^unlimited$/i.test(text)) return "Unlimited";
      if (!/^[0-9]+$/.test(text)) return undefined;
      var value = Number(text);
      if (!isFinite(value) || value < 0 || Math.floor(value) !== value || value > 9000000000000000) return undefined;
      return value;
    }

    function readQuotaPolicy() {
      var enabled = el("provider-offer-quota-enabled");
      if (enabled && !enabled.checked) return null;
      var policy = { schema_version: 1 };
      for (var i = 0; i < QUOTA_LIMIT_FIELDS.length; i += 1) {
        var field = QUOTA_LIMIT_FIELDS[i];
        var input = el(field[1]);
        var raw = input ? input.value : field[2];
        var parsed = quotaLimitValue(raw);
        if (parsed === undefined) return undefined;
        policy[field[0]] = parsed;
      }
      var period = (el("provider-offer-quota-reset-period") || {}).value || "daily";
      if (["hourly", "daily", "monthly", "billing_cycle"].indexOf(period) === -1) period = "daily";
      var timezone = String((el("provider-offer-quota-reset-timezone") || {}).value || "UTC").trim() || "UTC";
      policy.reset = { period: period, timezone: timezone };
      return policy;
    }

    function scrollToTarget(anchor) {
      var st = state();
      var target = app.rootNode.querySelector("#provider-" + anchor) || (typeof document !== "undefined" ? document.getElementById("provider-" + anchor) : null);
      if (!target) return null;
      if (target.scrollIntoView) target.scrollIntoView({ block: "start" });
      if (typeof target.focus === "function") target.focus({ preventScroll: true });
      return target;
    }

    function bindEvents() {
      var st = state();
      var els = st.els;
      if (!els.overviewControls && !els.switcher && !els.search) return;
      if (els.switcher) {
        els.switcher.addEventListener("change", function () {
          var next = st.workspaces.filter(function (w) { return w.provider_org_id === els.switcher.value; })[0];
          app.resolveWorkspace(next && next.provider_org_id);
        });
      }
      if (els.overviewControls) {
        els.overviewControls.addEventListener("submit", function (event) {
          event.preventDefault();
          if (!st.active) return;
          var period = parseInt((el("provider-period") || {}).value || "30", 10);
          st.query.periodDays = (!isFinite(period) || period < 1 || period > 366) ? 30 : period;
          st.query.timezone = String((el("provider-timezone") || {}).value || "UTC").trim() || "UTC";
          st.query.currency = String((el("provider-currency") || {}).value || "USD").trim().toUpperCase() || "USD";
          app.updateUrl(true);
          loadAll(st.activeToken, st.active.provider_org_id, st.activeSignal);
        });
      }
      if (els.search) {
        els.search.addEventListener("input", function () {
          if (st.searchTimer) clearTimeout(st.searchTimer);
          var value = els.search.value;
          st.searchTimer = setTimeout(function () {
            st.searchTimer = null;
            if (!st.active) return;
            st.query.q = value.trim();
            st.query.cursor = "";
            st.query.status = els.statusFilter ? els.statusFilter.value : "";
            st.cursorStack = [];
            app.updateUrl(true);
            loadCustomers(st.activeToken, st.active.provider_org_id);
          }, 300);
        });
      }
      if (els.statusFilter) {
        els.statusFilter.addEventListener("change", function () {
          if (!st.active) return;
          st.query.status = els.statusFilter.value;
          st.query.cursor = "";
          st.cursorStack = [];
          app.updateUrl(true);
          loadCustomers(st.activeToken, st.active.provider_org_id);
        });
      }
      if (els.next) {
        els.next.addEventListener("click", function () {
          if (!st.active || !st.cache.customers || !st.cache.customers.next_cursor) return;
          st.cursorStack.push(st.query.cursor || "");
          st.query.cursor = st.cache.customers.next_cursor;
          app.updateUrl(true);
          loadCustomers(st.activeToken, st.active.provider_org_id);
        });
      }
      if (els.prev) {
        els.prev.addEventListener("click", function () {
          if (!st.active || !st.cursorStack.length) return;
          st.query.cursor = st.cursorStack.pop() || "";
          app.updateUrl(true);
          loadCustomers(st.activeToken, st.active.provider_org_id);
        });
      }
      if (els.detailBack) els.detailBack.addEventListener("click", closeCustomer);

      app.rootNode.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || !target.closest) return;
        var stepLink = target.closest("[data-onboarding-step-link]");
        if (stepLink) {
          var anchor = stepLink.getAttribute("data-onboarding-step-link");
          if (anchor && app.rootNode.querySelector("#provider-" + anchor)) {
            event.preventDefault();
            st.query.step = anchor;
            app.updateUrl(true);
            scrollToTarget(anchor);
          }
          return;
        }
        var goto = target.closest("[data-onboarding-goto]");
        if (goto) {
          var gotoId = goto.getAttribute("data-onboarding-goto");
          var gotoNode = app.rootNode.querySelector("#" + gotoId) || (typeof document !== "undefined" ? document.getElementById(gotoId) : null);
          if (gotoNode) {
            event.preventDefault();
            if (gotoNode.scrollIntoView) gotoNode.scrollIntoView({ block: "start" });
          }
          return;
        }
        var refreshOnboarding = target.closest("[data-onboarding-refresh]");
        if (refreshOnboarding && st.active) {
          loadOnboarding(st.activeToken, st.active.provider_org_id, st.activeSignal);
          setStatus(tr("cloud-provider-onboarding-refreshed", "Onboarding readiness refreshed."));
          return;
        }
        var testCheckout = target.closest("[data-test-checkout]");
        if (testCheckout && st.active) {
          var checkoutUrl = safeExternalUrl(testCheckout.getAttribute("data-checkout-url"));
          if (!checkoutUrl) {
            setStatus(tr("cloud-provider-copy-failed", "Copy failed"), true);
            return;
          }
          if (typeof window.open === "function") window.open(checkoutUrl, "_blank", "noopener");
          setStatus(tr("cloud-provider-test-checkout-opened", "Test checkout opened in a new tab. Readiness updates after it completes."));
          return;
        }
        var filterLink = target.closest("[data-provider-filter-link]");
        if (filterLink) {
          event.preventDefault();
          var url = new URL(filterLink.getAttribute("href"), location.origin);
          if (st.searchTimer) { clearTimeout(st.searchTimer); st.searchTimer = null; }
          st.query.status = url.searchParams.get("status") || "";
          st.query.view = "customers";
          st.query.q = "";
          st.query.cursor = "";
          st.cursorStack = [];
          var p = parseInt(url.searchParams.get("period_days") || "", 10);
          if (isFinite(p) && p >= 1 && p <= 366) st.query.periodDays = p;
          if (url.searchParams.get("timezone")) st.query.timezone = url.searchParams.get("timezone");
          if (url.searchParams.get("currency")) st.query.currency = url.searchParams.get("currency");
          app.fillControls();
          app.updateUrl(true);
          loadCustomers(st.activeToken, st.active.provider_org_id);
          if (els.customers && els.customers.scrollIntoView) els.customers.scrollIntoView({ block: "start" });
          return;
        }
        var opener = target.closest("[data-customer-open]");
        if (opener) { openCustomer(opener.getAttribute("data-customer-open"), true); return; }
        var handoff = target.closest("[data-handoff]");
        if (handoff) {
          performHandoff(handoff.getAttribute("data-handoff"), handoff.getAttribute("data-object-id"),
            handoff.getAttribute("data-object-kind") || "");
          return;
        }
        var quoteAction = target.closest("[data-quote-action]");
        if (quoteAction && st.active) {
          var action = quoteAction.getAttribute("data-quote-action");
          var quoteId = quoteAction.getAttribute("data-quote-id");
          promptReason("cloud-provider-quote-reason-prompt", "Reason for this quote action", function (reason, token, providerId) {
            return app.api.request("/" + encodeURIComponent(providerId) + "/quotes/" + encodeURIComponent(quoteId) + "/" + action,
              { method: "POST", body: { reason: reason } }).then(function () {
                if (!app.isCurrent(token, providerId)) return;
                setStatus(tr("cloud-provider-quote-updated", "Quote updated."));
                loadBilling(token, providerId);
                if (st.query.customerId) openCustomer(st.query.customerId, false);
              }).catch(function (error) { app.handleError(error, token, providerId); });
          });
          return;
        }
        var retry = target.closest("[data-retry-sync]");
        if (retry && st.active) {
          var customerId = retry.getAttribute("data-customer-id");
          promptReason("cloud-provider-retry-prompt", "Reason for this safe retry", function (reason, token, providerId) {
            return app.api.request("/" + encodeURIComponent(providerId) + "/customers/" + encodeURIComponent(customerId) + "/retry",
              { method: "POST", body: { reason: reason } }).then(function () {
                if (!app.isCurrent(token, providerId)) return;
                setStatus(tr("cloud-provider-retry-done", "Safe retry queued."));
                if (st.query.customerId) openCustomer(st.query.customerId, false);
              }).catch(function (error) { app.handleError(error, token, providerId); });
          });
          return;
        }
        var revoke = target.closest("[data-grant-revoke]");
        if (revoke && st.active) {
          var grantId = revoke.getAttribute("data-grant-revoke");
          promptReason("cloud-provider-grant-revoke-prompt", "Reason for revoking this grant", function (reason, token, providerId) {
            return app.api.request("/" + encodeURIComponent(providerId) + "/grants/" + encodeURIComponent(grantId) + "/revoke",
              { method: "POST", body: { reason: reason } }).then(function () {
                if (!app.isCurrent(token, providerId)) return;
                setStatus(tr("cloud-provider-grant-revoked", "Grant revoked."));
                loadGrants(token, providerId);
              }).catch(function (error) { app.handleError(error, token, providerId); });
          });
          return;
        }
        var copy = target.closest("[data-copy-link]");
        if (copy) {
          var link = copy.getAttribute("data-copy-link");
          copyText(link).then(function (copied) {
            setStatus(copied
              ? tr("cloud-provider-link-copied", "Link copied")
              : tr("cloud-provider-copy-unsupported", "Copy is not available in this browser."), !copied);
          });
        }
      });

      app.rootNode.addEventListener("submit", function (event) {
        var form = event.target;
        if (!st.active || !form || !form.id) return;
        if (form.id === "provider-offer-form") {
          event.preventDefault();
          var token = st.activeToken, providerId = st.active.provider_org_id;
          var body = {
            plan: (el("provider-offer-plan") || {}).value || "",
            name: (el("provider-offer-name") || {}).value || "",
            amount: Number((el("provider-offer-amount") || {}).value),
            currency: String((el("provider-offer-currency") || {}).value || "USD").toUpperCase(),
            billing_period: (el("provider-offer-period") || {}).value || "monthly",
            description: (el("provider-offer-description") || {}).value || "",
            requirements: {}
          };
          var quotaPolicy = readQuotaPolicy();
          if (quotaPolicy === undefined) {
            setStatus(tr("cloud-provider-offer-quota-invalid", 'Enter valid quota limits: whole numbers or "Unlimited".'), true);
            return;
          }
          if (quotaPolicy) body.requirements.quota_policy = quotaPolicy;
          app.api.request("/" + encodeURIComponent(providerId) + "/offers", { method: "POST", body: body }).then(function () {
            if (!app.isCurrent(token, providerId)) return;
            setStatus(tr("cloud-provider-offer-published", "Offer published."));
            loadProducts(token, providerId);
            loadOnboarding(token, providerId, st.activeSignal);
          }).catch(function (error) { app.handleError(error, token, providerId); });
        } else if (form.id === "provider-ai-offer-form") {
          event.preventDefault();
          var aiToken = st.activeToken, aiProvider = st.active.provider_org_id;
          var allowanceMode = (el("provider-ai-offer-allowance") || {}).value || "limited";
          var hardCapRaw = String((el("provider-ai-offer-hard-cap") || {}).value || "").trim();
          var includedRaw = String((el("provider-ai-offer-included") || {}).value || "").trim();
          var aiBody = {
            provider_org_id: aiProvider,
            provider_branch_id: st.active.operating_branch_id || "00000000-0000-0000-0000-000000000000",
            product_id: null,
            sku: String((el("provider-ai-offer-sku") || {}).value || "").trim(),
            name: String((el("provider-ai-offer-name") || {}).value || "").trim(),
            description: null,
            billable_unit: (el("provider-ai-offer-billable") || {}).value || "token_total",
            model_class: String((el("provider-ai-offer-model") || {}).value || "standard").trim(),
            measure_input: true,
            measure_output: true,
            allowance_mode: allowanceMode,
            included_units: allowanceMode === "limited" ? Number(includedRaw || 0) : null,
            reset_period: (el("provider-ai-offer-reset") || {}).value || "monthly",
            reset_timezone: String((el("provider-ai-offer-timezone") || {}).value || "UTC").trim(),
            prepaid_pack_units: null,
            prepaid_pack_sku: null,
            prepaid_pack_price_micros: null,
            prepaid_expiry_days: null,
            prepaid_expiry_policy: "never",
            hard_cap_units: hardCapRaw ? Number(hardCapRaw) : null,
            overage_opt_in_allowed: false,
            overage_rate_micros_per_unit: null,
            wholesale_cost_micros_per_unit: 0,
            retail_price_micros_per_unit: Number((el("provider-ai-offer-retail") || {}).value || 0),
            platform_fee_micros_per_unit: 0,
            currency: String((el("provider-ai-offer-currency") || {}).value || "USD").toUpperCase(),
            entitlement: String((el("provider-ai-offer-entitlement") || {}).value || "ai-hosting").trim()
          };
          app.api.request("/" + encodeURIComponent(aiProvider) + "/ai/offers", { method: "POST", body: aiBody }).then(function () {
            if (!app.isCurrent(aiToken, aiProvider)) return;
            setStatus(tr("cloud-provider-ai-offer-published", "AI offer published."));
            form.reset();
            loadProducts(aiToken, aiProvider);
          }).catch(function (error) { app.handleError(error, aiToken, aiProvider); });
        } else if (form.id === "provider-ai-pack-form") {
          event.preventDefault();
          var packToken = st.activeToken, packProvider = st.active.provider_org_id;
          var offerSelect = el("provider-ai-pack-offer");
          var selectedOffer = offerSelect && offerSelect.options ? offerSelect.options[offerSelect.selectedIndex] : null;
          var packCurrency = (selectedOffer && selectedOffer.getAttribute("data-currency")) || "USD";
          var expiryRaw = String((el("provider-ai-pack-expiry-days") || {}).value || "").trim();
          var packBody = {
            offer_id: offerSelect ? offerSelect.value : "",
            provider_org_id: packProvider,
            sku: String((el("provider-ai-pack-sku") || {}).value || "").trim(),
            name: String((el("provider-ai-pack-name") || {}).value || "").trim(),
            units: Number((el("provider-ai-pack-units") || {}).value || 0),
            price_micros: Number((el("provider-ai-pack-price") || {}).value || 0),
            currency: String(packCurrency || "USD").toUpperCase(),
            expiry_days: expiryRaw ? Number(expiryRaw) : null,
            expiry_policy: (el("provider-ai-pack-expiry-policy") || {}).value || "never"
          };
          app.api.request("/" + encodeURIComponent(packProvider) + "/ai/packs", { method: "POST", body: packBody }).then(function () {
            if (!app.isCurrent(packToken, packProvider)) return;
            setStatus(tr("cloud-provider-ai-pack-published", "AI credit pack published."));
            form.reset();
            loadProducts(packToken, packProvider);
          }).catch(function (error) { app.handleError(error, packToken, packProvider); });
        } else if (form.id === "provider-grant-form") {
          event.preventDefault();
          var grantToken = st.activeToken, grantProvider = st.active.provider_org_id;
          var extra = String((el("provider-grant-extra") || {}).value || "").split(",").map(function (s) { return s.trim(); }).filter(Boolean);
          var grantBody = {
            user_email: (el("provider-grant-email") || {}).value || "",
            role: (el("provider-grant-role") || {}).value || "sales",
            extra_scopes: extra,
            reason: (el("provider-grant-reason") || {}).value || ""
          };
          if (String(grantBody.reason).trim().length < 4) {
            setStatus(tr("cloud-provider-reason-required", "Enter a reason of at least 4 characters."), true);
            return;
          }
          app.api.request("/" + encodeURIComponent(grantProvider) + "/grants", { method: "POST", body: grantBody }).then(function () {
            if (!app.isCurrent(grantToken, grantProvider)) return;
            setStatus(tr("cloud-provider-grant-saved", "Grant saved."));
            form.reset();
            loadGrants(grantToken, grantProvider);
          }).catch(function (error) { app.handleError(error, grantToken, grantProvider); });
        }
      });
    }

    return {
      loadAll: loadAll,
      loadCustomers: loadCustomers,
      loadOnboarding: loadOnboarding,
      loadProducts: loadProducts,
      loadBilling: loadBilling,
      loadGrants: loadGrants,
      openCustomer: openCustomer,
      closeCustomer: closeCustomer,
      performHandoff: performHandoff,
      bindEvents: bindEvents
    };
  }

  return { create: create };
});
