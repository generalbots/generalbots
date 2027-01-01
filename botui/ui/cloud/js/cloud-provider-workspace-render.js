/* #4239 — Delegated provider workspace HTML renderers.
 * Every dynamic value is escaped by the caller-supplied esc(); visible copy is
 * resolved through the caller-supplied t(key, fallback, params).
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBProviderWorkspaceRender = factory();
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var STATUS_KEYS = {
    quote_follow_up: "cloud-provider-status-quote-follow-up",
    renewal_due: "cloud-provider-status-renewal-due",
    failed_payment: "cloud-provider-status-failed-payment",
    incomplete_activation: "cloud-provider-status-incomplete-activation",
    provisioning_exception: "cloud-provider-status-provisioning-exception"
  };
  var ROLE_KEYS = {
    admin: "cloud-provider-role-admin",
    provider_admin: "cloud-provider-role-admin",
    catalog_editor: "cloud-provider-role-catalog-editor",
    sales: "cloud-provider-role-sales",
    finance: "cloud-provider-role-finance",
    support: "cloud-provider-role-support"
  };
  var ONBOARDING_KEYS = {
    settlement: "cloud-provider-onboarding-settlement",
    first_offer: "cloud-provider-onboarding-first-offer",
    sales_pipeline: "cloud-provider-onboarding-sales-pipeline",
    domain_verification: "cloud-provider-onboarding-domain-verification",
    test_checkout: "cloud-provider-onboarding-test-checkout"
  };
  var QUOTA_FIELDS = [
    ["storage_bytes", "provider-offer-quota-storage-bytes", "Storage limit (bytes)", "5368709120"],
    ["bots", "provider-offer-quota-bots", "Bots", "5"],
    ["users", "provider-offer-quota-users", "Users", "5"],
    ["apps", "provider-offer-quota-apps", "Apps", "5"],
    ["kb_documents", "provider-offer-quota-kb-documents", "Knowledge-base documents", "50"],
    ["messages_per_day", "provider-offer-quota-messages-per-day", "Messages per day", "200"],
    ["api_calls_per_day", "provider-offer-quota-api-calls-per-day", "API calls per day", "2000"],
    ["emails_per_day", "provider-offer-quota-emails-per-day", "Emails per day", "100"],
    ["builds_per_day", "provider-offer-quota-builds-per-day", "Builds per day", "20"],
    ["uploads_per_hour", "provider-offer-quota-uploads-per-hour", "Uploads per hour", "30"],
    ["llm_tokens_per_day", "provider-offer-quota-llm-tokens-per-day", "LLM tokens per day", "100000"],
    ["llm_tokens_per_month", "provider-offer-quota-llm-tokens-per-month", "LLM tokens per month", "2000000"],
    ["llm_spend_micros_per_day", "provider-offer-quota-llm-spend-micros-per-day", "LLM spend micros per day", "1000000"],
    ["llm_spend_micros_per_month", "provider-offer-quota-llm-spend-micros-per-month", "LLM spend micros per month", "10000000"],
    ["throughput_per_minute", "provider-offer-quota-throughput-per-minute", "Throughput per minute", "120"],
    ["concurrency", "provider-offer-quota-concurrency", "Concurrency", "5"]
  ];
  var PLAN_AUDIT_ACTION_KEYS = {
    offer_revision_publish: "cloud-provider-plan-audit-action-offer-publish",
    partner_quota_pin: "cloud-provider-plan-audit-action-quota-pin"
  };
  var STEP_ANCHORS = {
    settlement: "settlement",
    first_offer: "products",
    sales_pipeline: "xrm-pipeline",
    domain_verification: "domains",
    test_checkout: "test-checkout"
  };

  function safeUrl(url) {
    if (typeof url !== "string") return "";
    if (url.charAt(0) === "/" && url.charAt(1) !== "/") return url;
    if (/^https?:\/\//i.test(url)) return url;
    return "";
  }

  function statusLabel(status, t) {
    var key = STATUS_KEYS[status];
    return key ? t(key, status) : (status || "—");
  }

  function roleLabel(role, t) {
    var key = ROLE_KEYS[String(role || "").toLowerCase()];
    return key ? t(key, role) : String(role || "");
  }

  function onboardingLabel(key, t) {
    var translationKey = ONBOARDING_KEYS[key];
    return translationKey ? t(translationKey, key) : String(key || "");
  }

  function shellHtml() {
    var statusOptions = [
      ["", "cloud-provider-status-all"],
      ["quote_follow_up", "cloud-provider-status-quote-follow-up"],
      ["renewal_due", "cloud-provider-status-renewal-due"],
      ["failed_payment", "cloud-provider-status-failed-payment"],
      ["incomplete_activation", "cloud-provider-status-incomplete-activation"],
      ["provisioning_exception", "cloud-provider-status-provisioning-exception"]
    ].map(function (item) {
      return '<option value="' + item[0] + '" data-i18n="' + item[1] + '">' + item[1] + '</option>';
    }).join("");
    return '<div class="provider-workspace-shell">' +
      '<div class="provider-workspace-header">' +
        '<div class="provider-workspace-title">' +
          '<h1 id="provider-workspace-heading" data-i18n="cloud-provider-title">Provider workspace</h1>' +
          '<p class="provider-workspace-sub" data-i18n="cloud-provider-subtitle">Operate the selected seller workspace across customers, offers, billing, grants and onboarding.</p>' +
        '</div>' +
        '<div class="provider-workspace-switcher">' +
          '<label for="provider-workspace-switcher" data-i18n="cloud-provider-select-label">Operating organization</label>' +
          '<select id="provider-workspace-switcher" name="provider"></select>' +
          '<output id="provider-workspace-active" class="provider-workspace-active" aria-live="polite"></output>' +
        '</div>' +
      '</div>' +
      '<p id="provider-workspace-status" class="provider-workspace-status" role="status" aria-live="polite"></p>' +
      '<div id="provider-workspace-meta" class="provider-workspace-meta"></div>' +
      '<div class="provider-workspace-grid">' +
        '<section class="provider-card" id="provider-overview" aria-labelledby="provider-overview-heading">' +
          '<div class="provider-section-head"><h2 id="provider-overview-heading" data-i18n="cloud-provider-overview-title">Overview</h2>' +
          '<form class="provider-controls" id="provider-overview-controls" novalidate>' +
            '<label for="provider-period"><span data-i18n="cloud-provider-period-label">Period (days)</span>' +
            '<input id="provider-period" name="period_days" type="number" min="1" max="366" step="1" value="30"></label>' +
            '<label for="provider-timezone"><span data-i18n="cloud-provider-timezone-label">Time zone</span>' +
            '<input id="provider-timezone" name="timezone" type="text" maxlength="64" autocomplete="off" placeholder="UTC"></label>' +
            '<label for="provider-currency"><span data-i18n="cloud-provider-currency-label">Currency</span>' +
            '<input id="provider-currency" name="currency" type="text" maxlength="3" autocomplete="off" placeholder="USD"></label>' +
            '<button type="submit" class="btn btn-outline btn-sm" data-i18n="cloud-provider-refresh">Refresh</button>' +
          '</form></div>' +
          '<div id="provider-overview-cards" class="provider-cards" role="list"></div>' +
        '</section>' +
        '<section class="provider-card" id="provider-onboarding" aria-labelledby="provider-onboarding-heading">' +
          '<h2 id="provider-onboarding-heading" data-i18n="cloud-provider-onboarding-title">Onboarding readiness</h2>' +
          '<div id="provider-onboarding-body"></div>' +
        '</section>' +
        '<section class="provider-card provider-card-wide" id="provider-customers" aria-labelledby="provider-customers-heading">' +
          '<div class="provider-section-head"><h2 id="provider-customers-heading" data-i18n="cloud-provider-customers-title">Customers</h2>' +
          '<span id="provider-customer-count" class="provider-count" role="status" aria-live="polite"></span></div>' +
          '<div class="customer-work">' +
            '<div class="provider-field"><label for="buyer-search" data-i18n="cloud-find-customer">Find customer</label>' +
            '<input type="search" id="buyer-search" name="query" autocomplete="off" placeholder="Search customers" data-i18n-placeholder="cloud-provider-search-placeholder"></div>' +
            '<div class="provider-field"><label for="provider-customer-status" data-i18n="cloud-provider-status-filter">Status</label>' +
            '<select id="provider-customer-status" name="status">' + statusOptions + '</select></div>' +
          '</div>' +
          '<div id="buyer-results" class="customer-results" aria-describedby="provider-customer-count"></div>' +
          '<div class="provider-pagination">' +
            '<button type="button" id="provider-prev-page" class="btn btn-outline btn-sm" data-i18n="cloud-provider-prev-page" disabled>Previous page</button>' +
            '<button type="button" id="provider-next-page" class="btn btn-outline btn-sm" data-i18n="cloud-provider-next-page" disabled>Next page</button>' +
          '</div>' +
        '</section>' +
        '<section class="provider-card provider-card-wide" id="provider-detail" hidden aria-labelledby="provider-detail-heading">' +
          '<div class="provider-section-head"><h2 id="provider-detail-heading" data-i18n="cloud-provider-detail-title">Customer detail</h2>' +
          '<button type="button" id="provider-detail-back" class="btn btn-outline btn-sm" data-i18n="cloud-provider-back-customers">Back to customers</button></div>' +
          '<div id="provider-detail-body"></div>' +
        '</section>' +
        '<section class="provider-card" id="provider-products" aria-labelledby="provider-products-heading">' +
          '<h2 id="provider-products-heading" data-i18n="cloud-provider-products-title">Products &amp; offers</h2>' +
          '<div id="provider-products-body"></div>' +
        '</section>' +
        '<section class="provider-card" id="provider-billing" aria-labelledby="provider-billing-heading">' +
          '<h2 id="provider-billing-heading" data-i18n="cloud-provider-billing-title">Billing documents</h2>' +
          '<div id="provider-billing-body"></div>' +
        '</section>' +
        '<section class="provider-card provider-card-wide" id="provider-grants" aria-labelledby="provider-grants-heading">' +
          '<h2 id="provider-grants-heading" data-i18n="cloud-provider-grants-title">Grants</h2>' +
          '<div id="provider-grants-body"></div>' +
        '</section>' +
      '</div>' +
    '</div>';
  }

  function renderOverview(data, t, esc) {
    var cards = data && data.cards ? data.cards : {};
    var keys = Object.keys(cards);
    if (!keys.length) return '<p class="provider-empty" data-i18n="cloud-provider-empty">Nothing to show yet.</p>';
    var keyMap = {
      quotes_awaiting_follow_up: ["provider-overview-quotes-follow-up", "Quotes awaiting follow-up"],
      renewals_due: ["provider-overview-renewals-due", "Renewals due"],
      failed_payments: ["provider-overview-failed-payments", "Failed payments"],
      incomplete_activation: ["provider-overview-incomplete-activation", "Incomplete activation"],
      provisioning_exceptions: ["provider-overview-provisioning-exceptions", "Provisioning exceptions"]
    };
    return keys.map(function (key) {
      var card = cards[key] || {};
      var unavailable = card.value === null || card.value === undefined;
      var meta = keyMap[key] || ["provider-overview-" + key, key];
      var label = t(meta[0], meta[1]);
      var valueText = unavailable ? t("provider-metric-unavailable", "Unavailable") : String(card.value);
      var inner = '<span class="provider-metric-label">' + esc(label) + '</span>' +
        '<span class="provider-metric-value" data-metric-state="' + (unavailable ? "unavailable" : "available") + '">' +
        esc(valueText) + '</span>';
      if (unavailable && card.unavailable_reason) {
        inner += '<span class="provider-metric-reason">' + esc(card.unavailable_reason) + '</span>';
      }
      var href = safeUrl(card.filter_url);
      if (href) {
        return '<a class="provider-metric-card" role="listitem" data-provider-filter-link="1" data-metric-key="' +
          esc(key) + '" href="' + esc(href) + '" aria-label="' + esc(label + ": " + valueText) + '">' + inner + '</a>';
      }
      return '<div class="provider-metric-card" role="listitem" data-metric-key="' + esc(key) + '">' + inner + '</div>';
    }).join("");
  }

  function renderCustomers(data, t, esc, canXrm) {
    var customers = (data && data.customers) || [];
    if (!customers.length) {
      return '<p class="provider-empty" data-i18n="cloud-provider-customers-empty">No customers match these filters.</p>';
    }
    return '<ul class="customer-list">' + customers.map(function (row) {
      var xrm = canXrm && row.xrm_account_id
        ? '<button type="button" class="btn btn-outline btn-sm" data-handoff="xrm" data-object-id="' +
          esc(row.xrm_account_id) + '" data-object-kind="account" data-i18n="cloud-provider-handoff-xrm">Open in XRM</button>'
        : "";
      return '<li class="customer-row" data-customer-id="' + esc(row.customer_org_id) + '">' +
        '<div class="customer-main"><button type="button" class="provider-link" data-customer-open="' +
          esc(row.customer_org_id) + '">' + esc(row.name || row.customer_org_id) + '</button>' +
          '<span class="provider-badge">' + esc(statusLabel(row.status, t)) + '</span></div>' +
        '<dl class="customer-meta">' +
          '<div><dt>' + esc(t("cloud-provider-col-product", "Product")) + '</dt><dd>' + esc(row.purchased_product || "—") + '</dd></div>' +
          '<div><dt>' + esc(t("cloud-provider-col-plan", "Plan")) + '</dt><dd>' + esc(row.plan || "—") + '</dd></div>' +
          '<div><dt>' + esc(t("cloud-provider-col-renewal", "Next renewal")) + '</dt><dd>' + esc(row.next_renewal || "—") + '</dd></div>' +
          '<div><dt>' + esc(t("cloud-provider-col-owner", "Owner")) + '</dt><dd>' + esc(row.owner || "—") + '</dd></div>' +
        '</dl>' +
        '<div class="provider-row-actions">' + xrm + '</div>' +
      '</li>';
    }).join("") + '</ul>';
  }

  function renderHandoffButton(target, objectId, objectKind, t, esc, labelKey, fallback) {
    if (!objectId) return "";
    return '<button type="button" class="btn btn-outline btn-sm" data-handoff="' + esc(target) +
      '" data-object-id="' + esc(objectId) + '"' + (objectKind ? ' data-object-kind="' + esc(objectKind) + '"' : "") +
      '>' + esc(t(labelKey, fallback)) + '</button>';
  }

  function renderCustomerDetail(data, timeline, opts, t, esc) {
    var detail = data || {};
    var perms = detail.restricted_fields || {};
    var sections = [];
    if (detail.xrm_account_id && opts.canXrm) {
      sections.push('<div class="provider-row-actions">' +
        renderHandoffButton("xrm", detail.xrm_account_id, "account", t, esc, "cloud-provider-handoff-xrm", "Open in XRM") + '</div>');
    }
    var serviceCount = detail.service_summary ? (detail.service_summary.links || 0) : 0;
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-services", "Services")) + '</h3>' +
      '<p>' + esc(t("cloud-provider-service-count", "{count} linked services", { count: serviceCount })) + '</p></section>');
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-contacts", "Commercial contacts")) + '</h3>' +
      (perms.contacts ? '<p class="provider-restricted">' + esc(t("cloud-provider-restricted", "Restricted for your role")) + '</p>' :
        ((detail.commercial_contacts || []).length
          ? '<ul>' + detail.commercial_contacts.map(function (c) { return '<li>' + esc(c.xrm_contact_id || "") + '</li>'; }).join("") + '</ul>'
          : '<p class="provider-empty">' + esc(t("cloud-provider-empty", "Nothing to show yet.")) + '</p>')) + '</section>');
    function docs(titleKey, titleFallback, list, kind, restricted, quoteActions) {
      var body;
      if (restricted) body = '<p class="provider-restricted">' + esc(t("cloud-provider-restricted", "Restricted for your role")) + '</p>';
      else if (!list || !list.length) body = '<p class="provider-empty">' + esc(t("cloud-provider-empty", "Nothing to show yet.")) + '</p>';
      else body = '<ul class="provider-doc-list">' + list.map(function (doc) {
        var actions = renderHandoffButton("billing", doc.id, kind, t, esc, "cloud-provider-handoff-billing", "Open in Billing");
        if (quoteActions && (doc.status === "draft" || doc.status === "sent")) {
          actions += '<button type="button" class="btn btn-outline btn-sm" data-quote-action="accept" data-quote-id="' + esc(doc.id) + '" data-i18n="cloud-provider-quote-accept">Accept quote</button>';
          actions += '<button type="button" class="btn btn-outline btn-sm" data-quote-action="decline" data-quote-id="' + esc(doc.id) + '" data-i18n="cloud-provider-quote-decline">Decline quote</button>';
        }
        return '<li><span>' + esc(doc.number || doc.id) + ' · ' + esc(statusLabel(doc.status, t)) + ' · ' +
          esc(String(doc.total || "")) + ' ' + esc(doc.currency || "") + '</span><span class="provider-row-actions">' + actions + '</span></li>';
      }).join("") + '</ul>';
      return '<section class="provider-detail-section"><h3>' + esc(t(titleKey, titleFallback)) + '</h3>' + body + '</section>';
    }
    sections.push(docs("cloud-provider-quotes", "Quotes", detail.quotes, "quote", perms.quotes, opts.canQuotes));
    sections.push(docs("cloud-provider-invoices", "Invoices", detail.invoices, "invoice", perms.invoices, false));
    var usage = detail.usage || {};
    var usageTotals = (usage.available && Array.isArray(usage.totals_by_currency)) ? usage.totals_by_currency : [];
    var usageBody = usageTotals.length
      ? '<ul class="provider-doc-list" data-provider-customer-usage="1">' + usageTotals.map(function (row) {
          return '<li><span>' + esc(row.currency || "") + ' · ' +
            esc(String(row.accepted_units || 0)) + ' ' + esc(t("cloud-provider-ai-usage-units", "Accepted units")) +
            ' · ' + esc(String(row.charge_micros || 0)) + ' ' + esc(t("cloud-provider-ai-usage-charge", "Charge micros")) +
            ' · ' + esc(String(row.platform_fee_micros || 0)) + ' ' + esc(t("cloud-provider-ai-usage-fee", "Platform fee micros")) +
            '</span></li>';
        }).join("") + '</ul>'
      : '<p>' + esc(usage.available ? t("cloud-provider-usage-available", "Available") : t("provider-metric-unavailable", "Unavailable")) + '</p>';
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-usage", "Usage")) + '</h3>' +
      usageBody + '</section>');
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-documents", "Documents")) + '</h3>' +
      '<p>' + esc(detail.documents_available ? t("cloud-provider-documents-available", "Available to your role") : t("cloud-provider-restricted", "Restricted for your role")) + '</p></section>');
    var entries = (timeline && timeline.timeline) || detail.timeline || [];
    var timelineHtml = entries.length ? '<ul class="provider-timeline">' + entries.map(function (entry) {
      var links = entry.links || {};
      var anchors = ["quote", "invoice", "service"].map(function (kind) {
        var href = safeUrl(links[kind]);
        if (!href) return "";
        var labelKey = kind === "quote" ? "cloud-provider-quotes" : (kind === "invoice" ? "cloud-provider-invoices" : "cloud-provider-handoff-xrm");
        return '<a href="' + esc(href) + '" rel="noopener">' + esc(t(labelKey, kind)) + '</a>';
      }).join(" ");
      return '<li><strong>' + esc(statusLabel(entry.kind, t)) + '</strong> · ' + esc(entry.occurred_at || "") +
        (entry.amount !== null && entry.amount !== undefined ? ' · ' + esc(String(entry.amount)) + ' ' + esc(entry.currency || "") : "") +
        (anchors ? ' <span class="provider-row-actions">' + anchors + '</span>' : "") + '</li>';
    }).join("") + '</ul>' : '<p class="provider-empty">' + esc(t("cloud-provider-empty", "Nothing to show yet.")) + '</p>';
    if (timeline && timeline.incomplete_sync && timeline.can_retry) {
      timelineHtml += '<button type="button" class="btn btn-outline btn-sm" data-retry-sync="1" data-customer-id="' +
        esc(detail.customer_org_id) + '" data-i18n="cloud-provider-retry-sync">Retry sync</button>';
    }
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-timeline", "Commercial timeline")) + '</h3>' + timelineHtml + '</section>');
    return '<h3 class="provider-detail-name">' + esc(detail.name || detail.customer_org_id || "") + '</h3>' + sections.join("");
  }

  function limitText(value, t) {
    if (value === "Unlimited") return t("cloud-provider-quota-unlimited", "Unlimited");
    if (typeof value === "number") return String(value);
    if (typeof value === "string") return value === "" ? "—" : value;
    return "—";
  }

  function renderQuotaPolicy(quota, t, esc) {
    if (!quota || !quota.present) {
      return '<div class="provider-offer-quota" data-offer-quota="none">' +
        esc(t("cloud-provider-offer-quota-none", "No partner quota policy")) + '</div>';
    }
    if (quota.valid !== true) {
      return '<div class="provider-offer-quota provider-quota-invalid" data-offer-quota="invalid">' +
        '<strong>' + esc(t("cloud-provider-offer-quota-invalid-policy", "Policy is unsealed or invalid")) + '</strong>' +
        (quota.error ? ' <span>' + esc(String(quota.error)) + '</span>' : '') + '</div>';
    }
    var policy = quota.policy || {};
    var rows = QUOTA_FIELDS.map(function (field) {
      var labelKey = "cloud-provider-offer-quota-" + field[0].replace(/_/g, "-");
      return '<div data-quota-field="' + field[0] + '"><dt>' + esc(t(labelKey, field[2])) + '</dt>' +
        '<dd>' + esc(limitText(policy[field[0]], t)) + '</dd></div>';
    }).join("");
    var reset = policy.reset || {};
    rows += '<div data-quota-field="reset"><dt>' +
      esc(t("cloud-provider-offer-quota-reset-period", "Reset period")) + '</dt><dd>' +
      esc(String(reset.period || "")) + ' / ' + esc(String(reset.timezone || "UTC")) + '</dd></div>';
    var sha = quota.policy_sha256
      ? '<span class="provider-quota-sha" data-quota-sha="' + esc(quota.policy_sha256) + '">' +
        esc(t("cloud-provider-offer-quota-sha", "SHA-256")) + ': ' +
        esc(String(quota.policy_sha256).slice(0, 16)) + '…</span>'
      : "";
    return '<div class="provider-offer-quota" data-offer-quota="valid" data-quota-valid="true">' +
      '<strong>' + esc(t("cloud-provider-offer-quota-valid", "Valid policy")) + '</strong> ' + sha +
      '<dl class="provider-quota-limits">' + rows + '</dl></div>';
  }

  function renderPlanAudit(entries, t, esc) {
    var list = Array.isArray(entries) ? entries : [];
    var rows = list.map(function (entry) {
      var action = String(entry.action || "");
      var actionKey = PLAN_AUDIT_ACTION_KEYS[action];
      var actionFallback = action === "offer_revision_publish"
        ? "Offer revision published"
        : (action === "partner_quota_pin" ? "Quota pinned" : action);
      var actionLabel = actionKey ? t(actionKey, actionFallback) : action;
      var details = entry.details && typeof entry.details === "object" ? entry.details : {};
      var parts = [];
      if (details.offer_revision !== undefined && details.offer_revision !== null) {
        parts.push("r" + String(details.offer_revision));
      }
      var sha = details.quota_policy_sha256 || details.policy_sha256;
      if (sha) parts.push(t("cloud-provider-offer-quota-sha", "SHA-256") + ": " + String(sha).slice(0, 16) + "…");
      if (details.outcome) parts.push(String(details.outcome));
      return '<li data-plan-audit-action="' + esc(action) + '"><strong>' + esc(actionLabel) + '</strong> · ' +
        esc(entry.entity || "") + ' ' + esc(entry.entity_id || "") + ' · ' + esc(entry.created_at || "") +
        (parts.length ? ' · <span class="provider-audit-detail">' + esc(parts.join(" ")) + '</span>' : "") +
        '</li>';
    }).join("");
    return '<section class="provider-plan-audit" data-provider-plan-audit="1">' +
      '<h3 data-i18n="cloud-provider-plan-audit-title">' + esc(t("cloud-provider-plan-audit-title", "Partner plan audit")) + '</h3>' +
      (rows
        ? '<ul class="provider-doc-list">' + rows + '</ul>'
        : '<p class="provider-empty" data-i18n="cloud-provider-plan-audit-empty">' +
          esc(t("cloud-provider-plan-audit-empty", "No partner plan audit entries yet.")) + '</p>') +
      '</section>';
  }

  function renderProducts(products, offers, canWrite, t, esc, ai, planAudit) {
    var productRows = (products || []).length ? '<ul class="provider-doc-list">' + products.map(function (p) {
      return '<li><span>' + esc(p.name || p.sku || p.id) + ' · ' + esc(String(p.price || "")) + ' ' + esc(p.currency || "") + '</span>' +
        '<span class="provider-row-actions">' + renderHandoffButton("products", p.id, null, t, esc, "cloud-provider-handoff-products", "Open in Products") + '</span></li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-products-empty">No products in this operating branch.</p>';
    var offerRows = (offers || []).length ? '<ul class="provider-doc-list">' + offers.map(function (o) {
      return '<li><span>' + esc(o.name || o.plan) + ' · ' + esc(String(o.amount || "")) + ' ' + esc(o.currency || "") +
        ' · ' + esc(o.billing_period || "") + ' · r' + esc(String(o.revision || "")) + '</span>' +
        renderQuotaPolicy(o.quota_policy, t, esc) + '</li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-offers-empty">No offers published yet.</p>';
    var form = canWrite ? '<form class="provider-form" id="provider-offer-form" novalidate>' +
      '<h3 data-i18n="cloud-provider-offer-publish-title">Publish offer</h3>' +
      '<label for="provider-offer-plan" data-i18n="cloud-provider-offer-plan">Plan slug</label>' +
      '<input id="provider-offer-plan" name="plan" type="text" autocomplete="off" required>' +
      '<label for="provider-offer-name" data-i18n="cloud-provider-offer-name">Offer name</label>' +
      '<input id="provider-offer-name" name="name" type="text" autocomplete="off" required>' +
      '<label for="provider-offer-amount" data-i18n="cloud-provider-offer-amount">Amount</label>' +
      '<input id="provider-offer-amount" name="amount" type="number" min="0" step="0.01" required>' +
      '<label for="provider-offer-currency" data-i18n="cloud-provider-offer-currency">Currency</label>' +
      '<input id="provider-offer-currency" name="currency" type="text" maxlength="3" value="USD" required>' +
      '<label for="provider-offer-period" data-i18n="cloud-provider-offer-period">Billing period</label>' +
      '<select id="provider-offer-period" name="billing_period">' +
        '<option value="monthly" data-i18n="cloud-provider-offer-period-monthly">Monthly</option>' +
        '<option value="yearly" data-i18n="cloud-provider-offer-period-yearly">Yearly</option>' +
        '<option value="once" data-i18n="cloud-provider-offer-period-once">One-time</option></select>' +
      '<label for="provider-offer-description" data-i18n="cloud-provider-offer-description">Description</label>' +
      '<input id="provider-offer-description" name="description" type="text" autocomplete="off">' +
      '<fieldset class="provider-quota-fieldset">' +
      '<legend data-i18n="cloud-provider-offer-quota-legend">Partner quota policy</legend>' +
      '<label class="provider-check" for="provider-offer-quota-enabled"><input id="provider-offer-quota-enabled" name="include_quota_policy" type="checkbox" checked> ' +
      '<span data-i18n="cloud-provider-offer-quota-enable">Include partner quota policy</span></label>' +
      QUOTA_FIELDS.map(function (field) {
        var key = "cloud-provider-offer-quota-" + field[0].replace(/_/g, "-");
        return '<label for="' + field[1] + '" data-i18n="' + key + '">' + field[2] + '</label>' +
          '<input id="' + field[1] + '" name="quota_' + field[0] + '" type="text" inputmode="numeric" autocomplete="off" value="' + field[3] + '">';
      }).join("") +
      '<label for="provider-offer-quota-reset-period" data-i18n="cloud-provider-offer-quota-reset-period">Reset period</label>' +
      '<select id="provider-offer-quota-reset-period" name="quota_reset_period">' +
        '<option value="hourly" data-i18n="cloud-provider-offer-quota-period-hourly">Hourly</option>' +
        '<option value="daily" selected data-i18n="cloud-provider-offer-quota-period-daily">Daily</option>' +
        '<option value="monthly" data-i18n="cloud-provider-offer-quota-period-monthly">Monthly</option>' +
        '<option value="billing_cycle" data-i18n="cloud-provider-offer-quota-period-billing-cycle">Billing cycle</option></select>' +
      '<label for="provider-offer-quota-reset-timezone" data-i18n="cloud-provider-offer-quota-reset-timezone">Reset time zone</label>' +
      '<input id="provider-offer-quota-reset-timezone" name="quota_reset_timezone" type="text" maxlength="64" autocomplete="off" value="UTC">' +
      '</fieldset>' +
      '<button type="submit" class="btn btn-primary btn-sm" data-i18n="cloud-provider-offer-publish">Publish offer</button>' +
      '</form>' : "";
    var aiOffers = (ai && Array.isArray(ai.offers)) ? ai.offers : [];
    var aiPacks = (ai && Array.isArray(ai.packs)) ? ai.packs : [];
    var aiOfferRows = aiOffers.length ? '<ul class="provider-doc-list" data-provider-ai-offers="1">' + aiOffers.map(function (o) {
      var allowance = o.allowance_mode === "limited"
        ? esc(String(o.included_units == null ? 0 : o.included_units)) + ' ' + esc(t("cloud-provider-ai-units", "units"))
        : esc(o.allowance_mode || "unknown");
      return '<li><span>' + esc(o.name || o.sku || o.offer_id) + ' · ' + esc(o.sku || "") + ' · ' +
        esc(o.model_class || "") + ' · ' + allowance + ' · ' +
        esc(String(o.retail_price_micros_per_unit == null ? "" : o.retail_price_micros_per_unit)) + ' ' +
        esc(o.currency || "") + ' · ' + esc(o.reset_period || "") + '/' + esc(o.reset_timezone || "") +
        ' · r' + esc(String(o.revision || "")) + '</span></li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-ai-offers-empty">No AI offers published yet.</p>';
    var aiPackRows = aiPacks.length ? '<ul class="provider-doc-list" data-provider-ai-packs="1">' + aiPacks.map(function (p) {
      return '<li><span>' + esc(p.name || p.sku || p.id) + ' · ' + esc(p.sku || "") + ' · ' +
        esc(String(p.units || 0)) + ' ' + esc(t("cloud-provider-ai-units", "units")) + ' · ' +
        esc(String(p.price_micros || 0)) + ' ' + esc(p.currency || "") + '</span></li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-ai-packs-empty">No AI credit packs published yet.</p>';
    var aiOfferForm = canWrite ? '<form class="provider-form" id="provider-ai-offer-form" novalidate>' +
      '<h3 data-i18n="cloud-provider-ai-offer-publish">Publish AI offer</h3>' +
      '<label for="provider-ai-offer-sku" data-i18n="cloud-provider-ai-offer-sku">SKU</label>' +
      '<input id="provider-ai-offer-sku" name="sku" type="text" autocomplete="off" required>' +
      '<label for="provider-ai-offer-name" data-i18n="cloud-provider-ai-offer-name">Offer name</label>' +
      '<input id="provider-ai-offer-name" name="name" type="text" autocomplete="off" required>' +
      '<label for="provider-ai-offer-model" data-i18n="cloud-provider-ai-offer-model">Model class</label>' +
      '<input id="provider-ai-offer-model" name="model_class" type="text" autocomplete="off" value="standard" required>' +
      '<label for="provider-ai-offer-allowance" data-i18n="cloud-provider-ai-offer-allowance">Allowance mode</label>' +
      '<select id="provider-ai-offer-allowance" name="allowance_mode">' +
        '<option value="limited">Limited</option><option value="unlimited">Unlimited</option><option value="unknown">Unknown</option></select>' +
      '<label for="provider-ai-offer-included" data-i18n="cloud-provider-ai-offer-included">Included units</label>' +
      '<input id="provider-ai-offer-included" name="included_units" type="number" min="0" step="1" value="100">' +
      '<label for="provider-ai-offer-billable" data-i18n="cloud-provider-ai-offer-billable-unit">Billable unit</label>' +
      '<select id="provider-ai-offer-billable" name="billable_unit">' +
        '<option value="token_total">Total tokens</option><option value="token_input">Input tokens</option>' +
        '<option value="token_output">Output tokens</option><option value="request">Request</option>' +
        '<option value="credit_unit">Credit unit</option></select>' +
      '<label for="provider-ai-offer-retail" data-i18n="cloud-provider-ai-offer-retail">Retail price (micros per unit)</label>' +
      '<input id="provider-ai-offer-retail" name="retail_price_micros_per_unit" type="number" min="0" step="1" value="0">' +
      '<label for="provider-ai-offer-currency" data-i18n="cloud-provider-ai-offer-currency">Currency</label>' +
      '<input id="provider-ai-offer-currency" name="currency" type="text" maxlength="3" value="USD" required>' +
      '<label for="provider-ai-offer-reset" data-i18n="cloud-provider-ai-offer-reset">Reset period</label>' +
      '<select id="provider-ai-offer-reset" name="reset_period">' +
        '<option value="monthly">Monthly</option><option value="daily">Daily</option>' +
        '<option value="weekly">Weekly</option><option value="yearly">Yearly</option><option value="none">Never</option></select>' +
      '<label for="provider-ai-offer-timezone" data-i18n="cloud-provider-ai-offer-timezone">Reset time zone</label>' +
      '<input id="provider-ai-offer-timezone" name="reset_timezone" type="text" autocomplete="off" value="UTC" required>' +
      '<label for="provider-ai-offer-hard-cap" data-i18n="cloud-provider-ai-offer-hard-cap">Hard cap units (optional)</label>' +
      '<input id="provider-ai-offer-hard-cap" name="hard_cap_units" type="number" min="1" step="1">' +
      '<label for="provider-ai-offer-entitlement" data-i18n="cloud-provider-ai-offer-entitlement">Entitlement</label>' +
      '<input id="provider-ai-offer-entitlement" name="entitlement" type="text" autocomplete="off" value="ai-hosting">' +
      '<button type="submit" class="btn btn-primary btn-sm" data-i18n="cloud-provider-ai-offer-publish">Publish AI offer</button>' +
      '</form>' : "";
    var aiPackForm = canWrite && aiOffers.length ? '<form class="provider-form" id="provider-ai-pack-form" novalidate>' +
      '<h3 data-i18n="cloud-provider-ai-pack-publish">Publish AI credit pack</h3>' +
      '<label for="provider-ai-pack-offer" data-i18n="cloud-provider-ai-pack-offer">AI offer</label>' +
      '<select id="provider-ai-pack-offer" name="offer_id">' + aiOffers.map(function (o) {
        return '<option value="' + esc(o.offer_id || o.id) + '" data-currency="' + esc(o.currency || "USD") + '">' +
          esc(o.name || o.sku || o.offer_id) + '</option>';
      }).join("") + '</select>' +
      '<label for="provider-ai-pack-sku" data-i18n="cloud-provider-ai-pack-sku">Pack SKU</label>' +
      '<input id="provider-ai-pack-sku" name="sku" type="text" autocomplete="off" required>' +
      '<label for="provider-ai-pack-name" data-i18n="cloud-provider-ai-pack-name">Pack name</label>' +
      '<input id="provider-ai-pack-name" name="name" type="text" autocomplete="off" required>' +
      '<label for="provider-ai-pack-units" data-i18n="cloud-provider-ai-pack-units">Units</label>' +
      '<input id="provider-ai-pack-units" name="units" type="number" min="1" step="1" value="50" required>' +
      '<label for="provider-ai-pack-price" data-i18n="cloud-provider-ai-pack-price">Price (micros)</label>' +
      '<input id="provider-ai-pack-price" name="price_micros" type="number" min="0" step="1" value="0" required>' +
      '<label for="provider-ai-pack-expiry-days" data-i18n="cloud-provider-ai-pack-expiry-days">Expiry days (optional)</label>' +
      '<input id="provider-ai-pack-expiry-days" name="expiry_days" type="number" min="1" step="1">' +
      '<label for="provider-ai-pack-expiry-policy" data-i18n="cloud-provider-ai-pack-expiry-policy">Expiry policy</label>' +
      '<select id="provider-ai-pack-expiry-policy" name="expiry_policy">' +
        '<option value="never">Never</option><option value="fixed_days_from_purchase">Fixed days from purchase</option>' +
        '<option value="end_of_billing_period">End of billing period</option></select>' +
      '<button type="submit" class="btn btn-primary btn-sm" data-i18n="cloud-provider-ai-pack-publish">Publish AI credit pack</button>' +
      '</form>' : "";
    return '<h3>' + esc(t("cloud-provider-products-list", "Products")) + '</h3>' + productRows +
      '<h3>' + esc(t("cloud-provider-offers-title", "Offers")) + '</h3>' + offerRows + form +
      '<h3 data-i18n="cloud-provider-ai-offers-title">AI offers</h3>' + aiOfferRows +
      '<h3 data-i18n="cloud-provider-ai-packs-title">AI credit packs</h3>' + aiPackRows +
      aiOfferForm + aiPackForm + renderPlanAudit(planAudit, t, esc);
  }

  function renderBilling(invoices, quotes, canWriteQuotes, t, esc, aiUsage) {
    function list(titleKey, titleFallback, rows, kind) {
      if (!rows || !rows.length) return '<p class="provider-empty">' + esc(t(titleKey, titleFallback)) + ': ' + esc(t("cloud-provider-empty", "Nothing to show yet.")) + '</p>';
      return '<h3>' + esc(t(titleKey, titleFallback)) + '</h3><ul class="provider-doc-list">' + rows.map(function (doc) {
        var actions = renderHandoffButton("billing", doc.id, kind, t, esc, "cloud-provider-handoff-billing", "Open in Billing");
        if (kind === "quote" && canWriteQuotes && (doc.status === "draft" || doc.status === "sent")) {
          actions += '<button type="button" class="btn btn-outline btn-sm" data-quote-action="accept" data-quote-id="' + esc(doc.id) + '" data-i18n="cloud-provider-quote-accept">Accept quote</button>';
          actions += '<button type="button" class="btn btn-outline btn-sm" data-quote-action="decline" data-quote-id="' + esc(doc.id) + '" data-i18n="cloud-provider-quote-decline">Decline quote</button>';
        }
        return '<li><span>' + esc(doc.number || doc.id) + ' · ' + esc(doc.customer_name || "") + ' · ' +
          esc(statusLabel(doc.status, t)) + ' · ' + esc(String(doc.total || "")) + ' ' + esc(doc.currency || "") + '</span>' +
          '<span class="provider-row-actions">' + actions + '</span></li>';
      }).join("") + '</ul>';
    }
    var html = list("cloud-provider-invoices", "Invoices", invoices, "invoice") +
      list("cloud-provider-quotes", "Quotes", quotes, "quote");
    if ((!invoices || !invoices.length) && (!quotes || !quotes.length)) {
      html = '<p class="provider-empty" data-i18n="cloud-provider-billing-empty">No billing documents in this operating branch.</p>';
    }
    var totals = (aiUsage && Array.isArray(aiUsage.totals_by_currency)) ? aiUsage.totals_by_currency : [];
    var aiRows = totals.length
      ? '<div class="provider-table-scroll"><table class="provider-table"><thead><tr>' +
        '<th>' + esc(t("cloud-provider-ai-usage-currency", "Currency")) + '</th>' +
        '<th>' + esc(t("cloud-provider-ai-usage-units", "Accepted units")) + '</th>' +
        '<th>' + esc(t("cloud-provider-ai-usage-charge", "Charge micros")) + '</th>' +
        '<th>' + esc(t("cloud-provider-ai-usage-fee", "Platform fee micros")) + '</th>' +
        '</tr></thead><tbody>' + totals.map(function (row) {
          return '<tr><td>' + esc(row.currency || "") + '</td><td>' + esc(String(row.accepted_units || 0)) +
            '</td><td>' + esc(String(row.charge_micros || 0)) + '</td><td>' +
            esc(String(row.platform_fee_micros || 0)) + '</td></tr>';
        }).join("") + '</tbody></table></div>'
      : '<p class="provider-empty" data-i18n="cloud-provider-ai-usage-empty">No settled AI usage in this period.</p>';
    var aiHtml = '<section class="provider-ai-usage" data-provider-ai-usage="1">' +
      '<h3 data-i18n="cloud-provider-ai-usage-title">AI usage reconciliation</h3>' + aiRows + '</section>';
    return html + aiHtml;
  }

  function renderGrants(data, canManage, t, esc) {
    var roles = (data && data.roles) || [];
    var grants = (data && data.grants) || [];
    var matrix = '<h3 data-i18n="cloud-provider-grants-matrix">Role matrix</h3><div class="provider-table-scroll"><table class="provider-table"><thead><tr>' +
      '<th>' + esc(t("cloud-provider-grant-role", "Role")) + '</th><th>' + esc(t("cloud-provider-grant-scopes", "Scopes")) + '</th></tr></thead><tbody>' +
      roles.map(function (row) {
        return '<tr><th scope="row">' + esc(roleLabel(row.role, t)) + '</th><td>' + esc((row.scopes || []).join(", ")) + '</td></tr>';
      }).join("") + '</tbody></table></div>';
    if (!canManage) {
      return matrix + '<p class="provider-restricted" data-i18n="cloud-provider-grants-restricted">Managing grants requires the provider admin grant.</p>';
    }
    var list = grants.length ? '<ul class="provider-grant-list">' + grants.map(function (grant) {
      var active = grant.active !== false;
      var revoke = active ? '<button type="button" class="btn btn-outline btn-sm" data-grant-revoke="' +
        esc(grant.id) + '" data-grant-email="' + esc(grant.user_email || "") + '" data-i18n="cloud-provider-grant-revoke">Revoke</button>' : "";
      return '<li data-grant-id="' + esc(grant.id) + '"><strong>' + esc(grant.user_email || "") + '</strong> · ' +
        esc(roleLabel(grant.role, t)) + ' · ' + esc(active ? t("cloud-provider-grant-active", "Active") : t("cloud-provider-grant-revoked", "Revoked")) +
        '<div class="provider-row-actions">' + revoke + '</div></li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-grants-empty">No staff grants yet.</p>';
    var form = '<form class="provider-form" id="provider-grant-form" novalidate>' +
      '<h3 data-i18n="cloud-provider-grant-invite-title">Grant staff access</h3>' +
      '<label for="provider-grant-email" data-i18n="cloud-provider-grant-email">Staff email</label>' +
      '<input id="provider-grant-email" name="user_email" type="email" autocomplete="off" required>' +
      '<label for="provider-grant-role" data-i18n="cloud-provider-grant-role">Role</label>' +
      '<select id="provider-grant-role" name="role">' +
        '<option value="admin" data-i18n="cloud-provider-role-admin">Provider admin</option>' +
        '<option value="catalog_editor" data-i18n="cloud-provider-role-catalog-editor">Catalog editor</option>' +
        '<option value="sales" data-i18n="cloud-provider-role-sales">Sales</option>' +
        '<option value="finance" data-i18n="cloud-provider-role-finance">Finance</option>' +
        '<option value="support" data-i18n="cloud-provider-role-support">Support</option></select>' +
      '<label for="provider-grant-extra" data-i18n="cloud-provider-grant-extra">Extra scopes (comma separated)</label>' +
      '<input id="provider-grant-extra" name="extra_scopes" type="text" autocomplete="off">' +
      '<label for="provider-grant-reason" data-i18n="cloud-provider-grant-reason">Audit reason</label>' +
      '<input id="provider-grant-reason" name="reason" type="text" autocomplete="off" required>' +
      '<button type="submit" class="btn btn-primary btn-sm" data-i18n="cloud-provider-grant-invite">Grant access</button></form>';
    return matrix + '<h3>' + esc(t("cloud-provider-grants-active", "Staff grants")) + '</h3>' + list + form;
  }

  function renderWorkspaceFields(workspace, t, esc) {
    var ws = workspace || {};
    var branch = typeof ws.operating_branch_id === "string" && ws.operating_branch_id.trim()
      ? ws.operating_branch_id.trim()
      : "";
    var currency = String(ws.default_currency || "").trim().toUpperCase();
    if (!/^[A-Z]{3}$/.test(currency)) currency = "USD";
    var timezone = typeof ws.timezone === "string" && ws.timezone.trim() ? ws.timezone.trim() : "UTC";
    return '<section class="provider-workspace-fields" data-provider-workspace-fields="1" aria-labelledby="provider-workspace-fields-title">' +
      '<h2 id="provider-workspace-fields-title" data-i18n="cloud-provider-workspace-fields">Workspace settings</h2>' +
      '<dl>' +
        '<div data-workspace-field="operating_branch_id"><dt>' + esc(t("cloud-provider-workspace-branch", "Operating branch")) + '</dt>' +
        '<dd>' + (branch ? esc(branch) : esc(t("cloud-provider-workspace-branch-unset", "Not configured"))) + '</dd></div>' +
        '<div data-workspace-field="default_currency"><dt>' + esc(t("cloud-provider-workspace-currency", "Default currency")) + '</dt>' +
        '<dd>' + esc(currency) + '</dd></div>' +
        '<div data-workspace-field="timezone"><dt>' + esc(t("cloud-provider-workspace-timezone", "Time zone")) + '</dt>' +
        '<dd>' + esc(timezone) + '</dd></div>' +
      '</dl></section>';
  }

  function stepAnchor(key, link) {
    var step = "";
    var raw = typeof link === "string" ? link : "";
    var index = raw.indexOf("step=");
    if (index !== -1) {
      step = raw.slice(index + 5).split("&")[0];
      try { step = decodeURIComponent(step); } catch (_) { step = ""; }
    }
    var anchor = STEP_ANCHORS[key] || step || key;
    return anchor ? anchor : "";
  }

  function renderCheckoutPanel(readiness, t, esc) {
    var preview = safeUrl(readiness.preview_url);
    var share = safeUrl(readiness.shareable_offer_url);
    var target = preview || share;
    var status = readiness.testCheckoutReady
      ? t("cloud-provider-onboarding-test-checkout-ready", "Test checkout completed")
      : t("cloud-provider-onboarding-test-checkout-incomplete", "Test checkout not completed yet");
    var action = target
      ? '<button type="button" class="btn btn-outline btn-sm" data-test-checkout="1" data-checkout-url="' +
        esc(target) + '" data-i18n="cloud-provider-onboarding-test-checkout-open">Open test checkout</button>'
      : '<a class="btn btn-outline btn-sm" href="#provider-products" data-onboarding-goto="provider-products" data-i18n="cloud-provider-onboarding-first-offer">First offer</a>';
    return '<section class="provider-onboarding-step" id="provider-test-checkout" tabindex="-1" ' +
      'data-onboarding-panel="test_checkout" aria-labelledby="provider-test-checkout-title">' +
      '<h3 id="provider-test-checkout-title" data-i18n="cloud-provider-onboarding-test-checkout">Test checkout</h3>' +
      '<p>' + esc(t("cloud-provider-onboarding-test-checkout-help", "Confirm the storefront and checkout before sharing an offer.")) + '</p>' +
      '<p class="provider-onboarding-step-state" data-onboarding-step-state="test_checkout">' + esc(status) + '</p>' +
      '<div class="provider-row-actions">' + action + '</div></section>';
  }

  function renderSettlementPanel(items, t, esc) {
    var settlement = items.filter(function (item) { return item && item.key === "settlement"; })[0] || {};
    var state = settlement.ready
      ? t("cloud-provider-onboarding-ready", "Ready")
      : t("cloud-provider-onboarding-incomplete", "Incomplete");
    return '<section class="provider-onboarding-step" id="provider-settlement" tabindex="-1" ' +
      'data-onboarding-panel="settlement" aria-labelledby="provider-settlement-title">' +
      '<h3 id="provider-settlement-title" data-i18n="cloud-provider-onboarding-settlement">Settlement setup</h3>' +
      '<p>' + esc(t("cloud-provider-onboarding-settlement-help", "Configure settlement on the seller profile before accepting paid offers.")) + '</p>' +
      '<p class="provider-onboarding-step-state" data-onboarding-step-state="settlement">' + esc(state) + '</p>' +
      '<div class="provider-row-actions">' +
        '<a class="btn btn-outline btn-sm" href="/saas-providers" data-onboarding-external="settlement" ' +
          'data-i18n="cloud-provider-onboarding-settlement-open">Open settlement settings</a>' +
      '</div></section>';
  }

  function renderGuidancePanel(anchor, titleKey, titleFallback, helpKey, helpFallback, linkHref, linkKey, linkFallback, t, esc) {
    var link = safeUrl(linkHref)
      ? '<a class="btn btn-outline btn-sm" href="' + esc(linkHref) + '" data-onboarding-external="' + esc(anchor) + '">' +
        esc(t(linkKey, linkFallback)) + '</a>'
      : "";
    return '<section class="provider-onboarding-step" id="provider-' + esc(anchor) + '" tabindex="-1" ' +
      'data-onboarding-panel="' + esc(anchor) + '" aria-labelledby="provider-' + esc(anchor) + '-title">' +
      '<h3 id="provider-' + esc(anchor) + '-title" data-i18n="' + esc(titleKey) + '">' + esc(t(titleKey, titleFallback)) + '</h3>' +
      '<p>' + esc(t(helpKey, helpFallback)) + '</p>' +
      (link ? '<div class="provider-row-actions">' + link + '</div>' : "") + '</section>';
  }

  function renderOnboarding(data, t, esc) {
    var readiness = (data && data.readiness) || {};
    var items = Array.isArray(readiness.items) ? readiness.items : [];
    var itemHtml = items.map(function (item) {
      var key = String(item.key || "");
      var anchor = stepAnchor(key, item.link);
      var label = onboardingLabel(key, t);
      var state = item.ready ? t("cloud-provider-onboarding-ready", "Ready") : t("cloud-provider-onboarding-incomplete", "Incomplete");
      var actionKey = item.ready
        ? ["cloud-provider-onboarding-action-review", "Review"]
        : (key === "test_checkout"
          ? ["cloud-provider-onboarding-action-test-checkout", "Run test checkout"]
          : ["cloud-provider-onboarding-action-setup", "Set up"]);
      var content = '<span class="provider-onboarding-label">' + esc(label) + '</span>' +
        '<span class="provider-badge" data-onboarding-state="' + (item.ready ? "ready" : "incomplete") + '">' + esc(state) + '</span>';
      if (anchor) {
        return '<li data-onboarding-key="' + esc(key) + '" data-onboarding-ready="' + String(Boolean(item.ready)) + '">' +
          content + '<a class="btn btn-outline btn-sm" href="#provider-' + esc(anchor) +
          '" data-onboarding-step-link="' + esc(anchor) + '">' + esc(t(actionKey[0], actionKey[1])) + '</a></li>';
      }
      return '<li data-onboarding-key="' + esc(key) + '" data-onboarding-ready="' + String(Boolean(item.ready)) + '">' + content + '</li>';
    }).join("");
    var preview = safeUrl(readiness.preview_url);
    var share = safeUrl(readiness.shareable_offer_url);
    var sync = readiness.last_successful_sync_at || t("cloud-provider-onboarding-never", "Never");
    var panels = "";
    if (items.length) {
      panels = '<div class="provider-onboarding-steps">' +
        renderSettlementPanel(items, t, esc) +
        renderCheckoutPanel(Object.assign({}, readiness, {
          testCheckoutReady: Boolean((items.filter(function (item) { return item && item.key === "test_checkout"; })[0] || {}).ready)
        }), t, esc) +
        renderGuidancePanel("domains", "cloud-provider-onboarding-domain-verification", "Domain verification",
          "cloud-provider-onboarding-domain-help", "Verify a storefront or sending domain for this provider.",
          "/domains", "cloud-provider-onboarding-domain-open", "Open domains", t, esc) +
        renderGuidancePanel("xrm-pipeline", "cloud-provider-onboarding-sales-pipeline", "Sales pipeline mapping",
          "cloud-provider-onboarding-pipeline-help", "Map the provider sales pipeline stages in XRM.",
          "", "cloud-provider-onboarding-pipeline-open", "Open XRM workspace", t, esc) +
        '</div>';
    }
    var shareBlock = share
      ? '<dd><a href="' + esc(share) + '" rel="noopener">' + esc(share) + '</a> ' +
        '<button type="button" class="btn btn-outline btn-sm" data-copy-link="' + esc(share) +
        '" data-i18n="cloud-provider-copy-link">Copy link</button></dd>'
      : (items.length
        ? '<dd data-onboarding-share-missing="1">' + esc(t("cloud-provider-onboarding-share-missing", "Publish an active offer to generate a share link.")) +
          ' <a href="#provider-products" data-onboarding-goto="provider-products">' +
          esc(t("cloud-provider-products-title", "Products & offers")) + '</a></dd>'
        : "");
    return '<div class="provider-onboarding-head"><p class="provider-readiness-state">' +
      esc(readiness.ready ? t("cloud-provider-onboarding-ready", "Ready") : t("cloud-provider-onboarding-incomplete", "Incomplete")) + '</p>' +
      (items.length
        ? '<button type="button" class="btn btn-outline btn-sm" data-onboarding-refresh="1" ' +
          'data-i18n="cloud-provider-onboarding-refresh">Refresh readiness</button>'
        : "") + '</div>' +
      '<ul class="provider-onboarding-list">' + itemHtml + '</ul>' +
      panels +
      '<dl class="provider-onboarding-meta">' +
        (preview ? '<div><dt>' + esc(t("cloud-provider-onboarding-preview", "Preview customer page")) + '</dt><dd><a href="' + esc(preview) + '" rel="noopener">' + esc(preview) + '</a></dd></div>' : "") +
        (share || (items.length ? true : false)
          ? '<div><dt>' + esc(t("cloud-provider-onboarding-share", "Shareable offer URL")) + '</dt>' + shareBlock + '</div>'
          : "") +
        '<div><dt>' + esc(t("cloud-provider-onboarding-last-sync", "Last successful sync")) + '</dt><dd>' + esc(String(sync)) + '</dd></div>' +
      '</dl>';
  }

  return {
    STATUS_KEYS: STATUS_KEYS,
    ROLE_KEYS: ROLE_KEYS,
    ONBOARDING_KEYS: ONBOARDING_KEYS,
    safeUrl: safeUrl,
    statusLabel: statusLabel,
    roleLabel: roleLabel,
    onboardingLabel: onboardingLabel,
    shellHtml: shellHtml,
    renderWorkspaceFields: renderWorkspaceFields,
    renderOverview: renderOverview,
    renderCustomers: renderCustomers,
    renderCustomerDetail: renderCustomerDetail,
    renderProducts: renderProducts,
    renderQuotaPolicy: renderQuotaPolicy,
    renderPlanAudit: renderPlanAudit,
    renderBilling: renderBilling,
    renderGrants: renderGrants,
    renderOnboarding: renderOnboarding
  };
});
