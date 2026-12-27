/* Standalone provider workspace client controller (#4239).
 * Wiring note: cloud pages/js are owned by other active lanes, so this module
 * is intentionally dependency-free and mountable from the Suite XRM app or a
 * future clean cloud page. All visible copy is resolved through gbT() with
 * catalog keys (never hardcoded here).
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBProviderWorkspace = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  var ROLE_SCOPES = {
    admin: [
      "workspace_read", "products_read", "products_write", "billing_read",
      "billing_write", "quotes_write", "xrm_read", "xrm_write",
      "customers_search", "customers_detail", "audit_read", "grants_manage",
      "support_retry", "sync_retry"
    ],
    catalog_editor: [
      "workspace_read", "products_read", "products_write",
      "customers_search", "customers_detail", "audit_read"
    ],
    sales: [
      "workspace_read", "products_read", "billing_read", "quotes_write",
      "xrm_read", "xrm_write", "customers_search", "customers_detail",
      "audit_read"
    ],
    finance: [
      "workspace_read", "billing_read", "billing_write", "quotes_write",
      "xrm_read", "customers_search", "customers_detail", "audit_read",
      "finance_write"
    ],
    support: [
      "workspace_read", "billing_read", "xrm_read", "customers_search",
      "customers_detail", "audit_read", "support_retry", "sync_retry"
    ]
  };

  function scopesForGrant(grant) {
    if (!grant || !grant.role) return [];
    var base = (ROLE_SCOPES[grant.role] || []).slice();
    var extra = Array.isArray(grant.extra_scopes) ? grant.extra_scopes : [];
    extra.forEach(function (scope) {
      if (base.indexOf(scope) === -1) base.push(scope);
    });
    return base;
  }

  function can(grant, scope) {
    if (!grant || grant.revoked) return false;
    return scopesForGrant(grant).indexOf(scope) !== -1;
  }

  function translate(t, key, fallback) {
    if (typeof t === "function") {
      var value = t(key, fallback);
      if (value) return value;
    }
    return fallback;
  }

  function createSwitcher() {
    var activeProviderId = null;
    var generation = 0;
    var controller = null;
    var fragments = new Map();
    var selection = null;
    var history = [];
    var badges = new Map();
    var pending = new Map();

    function clearTransient() {
      fragments.clear();
      selection = null;
      history = [];
      badges.clear();
      pending.clear();
    }

    function switchTo(providerId) {
      if (controller) controller.abort();
      generation += 1;
      controller = typeof AbortController === "undefined" ? null : new AbortController();
      clearTransient();
      activeProviderId = providerId || null;
      return {
        token: generation,
        providerId: activeProviderId,
        signal: controller ? controller.signal : null
      };
    }

    function isCurrent(token, providerId) {
      return token === generation && providerId === activeProviderId;
    }

    function expireAccess() {
      if (controller) controller.abort();
      generation += 1;
      controller = null;
      activeProviderId = null;
      clearTransient();
    }

    function storeFragment(key, value, token) {
      if (!isCurrent(token, activeProviderId)) return false;
      fragments.set(key, value);
      return true;
    }

    function getFragment(key) {
      return fragments.get(key);
    }

    function setSelection(value) {
      selection = value;
    }

    function getSelection() {
      return selection;
    }

    function pushHistory(view, state) {
      history.push({ view: view, state: state });
    }

    function popHistory() {
      return history.length ? history.pop() : null;
    }

    function setBadges(value) {
      badges = new Map(Object.entries(value || {}));
    }

    function getBadge(key) {
      return badges.get(key) || 0;
    }

    function track(key, promise) {
      pending.set(key, promise);
      if (promise && typeof promise.then === "function") {
        var clear = function () {
          if (pending.get(key) === promise) pending.delete(key);
        };
        promise.then(clear, clear);
      }
      return promise;
    }

    function isPending(key) {
      return pending.has(key);
    }

    return {
      switchTo: switchTo,
      isCurrent: isCurrent,
      expireAccess: expireAccess,
      current: function () { return activeProviderId; },
      storeFragment: storeFragment,
      getFragment: getFragment,
      setSelection: setSelection,
      getSelection: getSelection,
      pushHistory: pushHistory,
      popHistory: popHistory,
      setBadges: setBadges,
      getBadge: getBadge,
      track: track,
      isPending: isPending,
      hasCachedFragments: function () { return fragments.size > 0; }
    };
  }

  function overviewCards(overview, t) {
    var cards = (overview && overview.cards) || {};
    return Object.keys(cards).map(function (key) {
      var card = cards[key] || {};
      var unavailable = card.value === null || card.value === undefined;
      return {
        key: key,
        label: translate(t, "provider-overview-" + key, key),
        value: unavailable ? null : card.value,
        unavailable: unavailable,
        unavailableLabel: unavailable
          ? translate(t, "provider-metric-unavailable", "Unavailable")
          : null,
        filterUrl: card.filter_url || null
      };
    });
  }

  function customersQueryUrl(basePath, providerId, filters) {
    var params = new URLSearchParams();
    params.set("provider", providerId);
    params.set("view", "customers");
    if (filters && filters.q) params.set("q", filters.q);
    if (filters && filters.status) params.set("status", filters.status);
    if (filters && filters.cursor) params.set("cursor", filters.cursor);
    if (filters && filters.limit) params.set("limit", String(filters.limit));
    var separator = basePath.indexOf("?") === -1 ? "?" : "&";
    return basePath + separator + params.toString();
  }

  function handoffResult(response) {
    if (!response || !response.authorized || !response.url) {
      return {
        allowed: false,
        url: null,
        messageKey: (response && response.message_key) || "provider-handoff-blocked"
      };
    }
    return { allowed: true, url: response.url, messageKey: null };
  }

  function safeActionAllowed(grant, action) {
    if (action === "retry_sync") {
      return can(grant, "support_retry") || can(grant, "sync_retry");
    }
    if (action === "void_invoice" || action === "refund" || action === "price_change") {
      return can(grant, "finance_write");
    }
    if (action === "publish_offer") return can(grant, "products_write");
    if (action === "quote_create" || action === "quote_accept" || action === "quote_decline") {
      return can(grant, "quotes_write");
    }
    return false;
  }

  function financialConfirmationValid(payload) {
    return Boolean(
      payload &&
      payload.confirmed === true &&
      payload.impact_acknowledged === true &&
      typeof payload.reason === "string" &&
      payload.reason.trim().length >= 4
    );
  }

  function escapeHtml(value) {
    return String(value === null || value === undefined ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function timelineModel(entry) {
    var links = entry && entry.links ? entry.links : {};
    var owner = entry && entry.owner && typeof entry.owner === "object" ? entry.owner : {};
    return {
      id: entry && entry.id ? String(entry.id) : "",
      kind: entry && entry.kind ? String(entry.kind) : "event",
      occurredAt: entry && entry.occurred_at ? String(entry.occurred_at) : "",
      amount: entry && entry.amount !== null && entry.amount !== undefined
        ? String(entry.amount) : null,
      currency: entry && entry.currency ? String(entry.currency) : null,
      offerRevision: entry && entry.offer_revision ? String(entry.offer_revision) : null,
      status: entry && entry.status ? String(entry.status) : "",
      source: entry && entry.source ? String(entry.source) : "",
      customerName: entry && entry.customer_name ? String(entry.customer_name) : "",
      ownerEmail: owner.email ? String(owner.email) : "",
      ownerLabel: owner.label ? String(owner.label) : "",
      quoteUrl: links.quote || null,
      invoiceUrl: links.invoice || null,
      serviceUrl: links.service || null
    };
  }

  function setText(node, text) {
    if (node) node.textContent = text;
  }

  return {
    ROLE_SCOPES: ROLE_SCOPES,
    scopesForGrant: scopesForGrant,
    can: can,
    createSwitcher: createSwitcher,
    overviewCards: overviewCards,
    customersQueryUrl: customersQueryUrl,
    handoffResult: handoffResult,
    safeActionAllowed: safeActionAllowed,
    financialConfirmationValid: financialConfirmationValid,
    escapeHtml: escapeHtml,
    timelineModel: timelineModel,
    setText: setText
  };
});
