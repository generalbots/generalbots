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
    sections.push('<section class="provider-detail-section"><h3>' + esc(t("cloud-provider-usage", "Usage")) + '</h3>' +
      '<p>' + esc(detail.usage && detail.usage.available ? t("cloud-provider-usage-available", "Available") : t("provider-metric-unavailable", "Unavailable")) + '</p></section>');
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

  function renderProducts(products, offers, canWrite, t, esc) {
    var productRows = (products || []).length ? '<ul class="provider-doc-list">' + products.map(function (p) {
      return '<li><span>' + esc(p.name || p.sku || p.id) + ' · ' + esc(String(p.price || "")) + ' ' + esc(p.currency || "") + '</span>' +
        '<span class="provider-row-actions">' + renderHandoffButton("products", p.id, null, t, esc, "cloud-provider-handoff-products", "Open in Products") + '</span></li>';
    }).join("") + '</ul>' : '<p class="provider-empty" data-i18n="cloud-provider-products-empty">No products in this operating branch.</p>';
    var offerRows = (offers || []).length ? '<ul class="provider-doc-list">' + offers.map(function (o) {
      return '<li><span>' + esc(o.name || o.plan) + ' · ' + esc(String(o.amount || "")) + ' ' + esc(o.currency || "") +
        ' · ' + esc(o.billing_period || "") + ' · r' + esc(String(o.revision || "")) + '</span></li>';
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
      '<button type="submit" class="btn btn-primary btn-sm" data-i18n="cloud-provider-offer-publish">Publish offer</button>' +
      '</form>' : "";
    return '<h3>' + esc(t("cloud-provider-products-list", "Products")) + '</h3>' + productRows +
      '<h3>' + esc(t("cloud-provider-offers-title", "Offers")) + '</h3>' + offerRows + form;
  }

  function renderBilling(invoices, quotes, canWriteQuotes, t, esc) {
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
    return html;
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

  function renderOnboarding(data, t, esc) {
    var readiness = (data && data.readiness) || {};
    var items = readiness.items || [];
    var itemHtml = items.map(function (item) {
      var link = safeUrl(item.link);
      var label = onboardingLabel(item.key, t);
      var state = item.ready ? t("cloud-provider-onboarding-ready", "Ready") : t("cloud-provider-onboarding-incomplete", "Incomplete");
      var content = esc(label) + ' · ' + esc(state);
      return '<li data-onboarding-key="' + esc(item.key) + '">' +
        (link ? '<a href="' + esc(link) + '">' + content + '</a>' : content) + '</li>';
    }).join("");
    var preview = safeUrl(readiness.preview_url);
    var share = safeUrl(readiness.shareable_offer_url);
    var sync = readiness.last_successful_sync_at || t("cloud-provider-onboarding-never", "Never");
    return '<p class="provider-readiness-state">' + esc(readiness.ready ? t("cloud-provider-onboarding-ready", "Ready") : t("cloud-provider-onboarding-incomplete", "Incomplete")) + '</p>' +
      '<ul class="provider-onboarding-list">' + itemHtml + '</ul>' +
      '<dl class="provider-onboarding-meta">' +
        (preview ? '<div><dt>' + esc(t("cloud-provider-onboarding-preview", "Preview customer page")) + '</dt><dd><a href="' + esc(preview) + '" rel="noopener">' + esc(preview) + '</a></dd></div>' : "") +
        (share ? '<div><dt>' + esc(t("cloud-provider-onboarding-share", "Shareable offer URL")) + '</dt><dd><a href="' + esc(share) + '" rel="noopener">' + esc(share) + '</a> ' +
          '<button type="button" class="btn btn-outline btn-sm" data-copy-link="' + esc(share) + '" data-i18n="cloud-provider-copy-link">Copy link</button></dd></div>' : "") +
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
    renderOverview: renderOverview,
    renderCustomers: renderCustomers,
    renderCustomerDetail: renderCustomerDetail,
    renderProducts: renderProducts,
    renderBilling: renderBilling,
    renderGrants: renderGrants,
    renderOnboarding: renderOnboarding
  };
});
