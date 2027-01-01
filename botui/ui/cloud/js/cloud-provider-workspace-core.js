/* #4239 — Delegated provider workspace: state/switching helpers.
 * Shared by the Cloud provider console and offline Node tests. No DOM access.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) module.exports = factory();
  else root.GBProviderWorkspaceCore = factory();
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
      "workspace_read", "customers_search", "customers_detail",
      "support_retry", "sync_retry"
    ]
  };

  var OVERVIEW_KEYS = {
    quotes_awaiting_follow_up: "provider-overview-quotes-follow-up",
    renewals_due: "provider-overview-renewals-due",
    failed_payments: "provider-overview-failed-payments",
    incomplete_activation: "provider-overview-incomplete-activation",
    provisioning_exceptions: "provider-overview-provisioning-exceptions"
  };

  function scopesForGrant(grant) {
    if (!grant || !grant.role) return [];
    var base = (ROLE_SCOPES[grant.role] || []).slice();
    if (grant.role === "support") return base;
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

  function textOrNull(value) {
    if (typeof value !== "string") return null;
    var trimmed = value.trim();
    return trimmed ? trimmed : null;
  }

  function normalizeWorkspace(raw) {
    if (!raw || typeof raw !== "object" || !textOrNull(raw.provider_org_id)) return null;
    var scopes = Array.isArray(raw.scopes)
      ? raw.scopes.filter(function (scope) { return typeof scope === "string" && scope; })
      : [];
    var currency = String(raw.default_currency == null ? "" : raw.default_currency).trim().toUpperCase();
    if (!/^[A-Z]{3}$/.test(currency)) currency = "USD";
    return {
      provider_org_id: textOrNull(raw.provider_org_id),
      provider_name: textOrNull(raw.provider_name) || textOrNull(raw.provider_org_id),
      role: textOrNull(raw.role) || "",
      scopes: scopes,
      operating_branch_id: textOrNull(raw.operating_branch_id),
      default_currency: currency,
      timezone: textOrNull(raw.timezone) || "UTC"
    };
  }

  function normalizeWorkspaces(list) {
    if (!Array.isArray(list)) return [];
    return list.map(normalizeWorkspace).filter(Boolean);
  }

  function chooseWorkspace(list, options) {
    var workspaces = normalizeWorkspaces(list);
    var opts = options || {};
    var requested = textOrNull(opts.requested);
    var stored = textOrNull(opts.stored);
    var expired = opts.expired === true;
    function find(id) {
      return workspaces.filter(function (ws) { return ws.provider_org_id === id; })[0] || null;
    }
    if (requested) {
      var requestedMatch = find(requested);
      return {
        workspace: requestedMatch,
        source: requestedMatch ? "requested" : "requested-missing",
        expired: !requestedMatch,
        clearStored: !requestedMatch
      };
    }
    if (stored && !expired) {
      var storedMatch = find(stored);
      if (storedMatch) {
        return { workspace: storedMatch, source: "stored", expired: false, clearStored: false };
      }
      if (!expired && workspaces.length === 1) {
        return { workspace: workspaces[0], source: "single", expired: false, clearStored: true };
      }
      return { workspace: null, source: "stored-missing", expired: expired, clearStored: true };
    }
    if (expired) {
      return { workspace: null, source: "expired", expired: true, clearStored: Boolean(stored) };
    }
    if (workspaces.length === 1) {
      return { workspace: workspaces[0], source: "single", expired: false, clearStored: false };
    }
    return { workspace: null, source: "none", expired: false, clearStored: false };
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

    function abort() {
      if (controller) controller.abort();
      controller = null;
    }

    function clearTransient() {
      fragments.clear();
      selection = null;
      history = [];
      badges.clear();
      pending.clear();
    }

    function switchTo(providerId) {
      abort();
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
      if (token !== generation) return false;
      return providerId === undefined || providerId === activeProviderId;
    }

    function expireAccess() {
      abort();
      generation += 1;
      activeProviderId = null;
      clearTransient();
    }

    function storeFragment(key, value, token) {
      if (!isCurrent(token)) return false;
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
      var translationKey = OVERVIEW_KEYS[key] || ("provider-overview-" + key);
      var label = typeof t === "function" ? t(translationKey, key) : key;
      return {
        key: key,
        label: label,
        value: unavailable ? null : card.value,
        unavailable: unavailable,
        unavailableLabel: unavailable
          ? (typeof t === "function" ? t("provider-metric-unavailable", "Unavailable") : "Unavailable")
          : null,
        unavailableReason: unavailable ? (card.unavailable_reason || null) : null,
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

  function parseState(search) {
    var params = new URLSearchParams(search || "");
    var period = parseInt(params.get("period_days") || "30", 10);
    if (!isFinite(period) || period < 1 || period > 366) period = 30;
    return {
      providerId: params.get("provider") || null,
      view: params.get("view") || "overview",
      q: params.get("q") || "",
      status: params.get("status") || "",
      cursor: params.get("cursor") || "",
      limit: params.get("limit") || "",
      periodDays: period,
      timezone: params.get("timezone") || "",
      currency: params.get("currency") || "",
      customerId: params.get("customer") || null,
      step: params.get("step") || ""
    };
  }

  function stateQuery(state, overrides) {
    var merged = Object.assign({}, state || {}, overrides || {});
    var params = new URLSearchParams();
    if (merged.providerId) params.set("provider", merged.providerId);
    if (merged.view && merged.view !== "overview") params.set("view", merged.view);
    if (merged.q) params.set("q", merged.q);
    if (merged.status) params.set("status", merged.status);
    if (merged.cursor) params.set("cursor", merged.cursor);
    if (merged.limit) params.set("limit", String(merged.limit));
    if (merged.periodDays && Number(merged.periodDays) !== 30) params.set("period_days", String(merged.periodDays));
    if (merged.timezone) params.set("timezone", merged.timezone);
    if (merged.currency) params.set("currency", merged.currency);
    if (merged.customerId) params.set("customer", merged.customerId);
    if (merged.step) params.set("step", merged.step);
    var text = params.toString();
    return text ? "?" + text : "";
  }

  function handoffResult(response) {
    var url = response && response.url;
    var safe = typeof url === "string" && url.charAt(0) === "/" && url.charAt(1) !== "/";
    if (!response || !response.authorized || !safe) {
      return {
        allowed: false,
        url: null,
        messageKey: (response && response.message_key) || "provider-handoff-blocked"
      };
    }
    return { allowed: true, url: url, messageKey: null };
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

  return {
    ROLE_SCOPES: ROLE_SCOPES,
    OVERVIEW_KEYS: OVERVIEW_KEYS,
    scopesForGrant: scopesForGrant,
    can: can,
    normalizeWorkspace: normalizeWorkspace,
    normalizeWorkspaces: normalizeWorkspaces,
    chooseWorkspace: chooseWorkspace,
    createSwitcher: createSwitcher,
    overviewCards: overviewCards,
    customersQueryUrl: customersQueryUrl,
    parseState: parseState,
    stateQuery: stateQuery,
    handoffResult: handoffResult,
    safeActionAllowed: safeActionAllowed,
    financialConfirmationValid: financialConfirmationValid
  };
});
