/* #4239 — Cloud provider workspace controller.
 * Mounts on [data-provider-workspace] in /provider and /organizations, resolves
 * verified staff memberships from the server, and aborts/clears stale state on
 * every operating-organization switch or server-side revocation.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory(
      require("./cloud-provider-workspace-core.js"),
      require("./cloud-provider-workspace-render.js"),
      require("./cloud-provider-workspace-data.js"),
      require("./cloud-provider-workspace-actions.js")
    );
  } else {
    root.GBCloudProviderWorkspace = factory(
      root.GBProviderWorkspaceCore,
      root.GBProviderWorkspaceRender,
      root.GBProviderWorkspaceData,
      root.GBProviderWorkspaceActions
    );
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (core, render, data, Actions) {
  "use strict";

  var STORAGE_KEY = "gb-provider-workspace-active";

  function resetUnavailableSelection(state, switcher, clearTransientDom, removeStored, updateUrl) {
    switcher.expireAccess();
    state.active = null;
    state.activeToken = 0;
    state.activeSignal = null;
    clearTransientDom();
    state.query.providerId = null;
    state.query.customerId = null;
    state.query.cursor = "";
    state.query.step = "";
    state.query.q = "";
    state.query.status = "";
    if (Object.prototype.hasOwnProperty.call(state.query, "timezone")) state.query.timezone = "";
    if (Object.prototype.hasOwnProperty.call(state.query, "currency")) state.query.currency = "";
    if (Object.prototype.hasOwnProperty.call(state.query, "view")) state.query.view = "overview";
    if (Object.prototype.hasOwnProperty.call(state.query, "limit")) state.query.limit = "";
    if (Object.prototype.hasOwnProperty.call(state.query, "periodDays")) state.query.periodDays = 30;
    removeStored();
    updateUrl(true);
  }

  function mount() {
    var rootNode = typeof document === "undefined" ? null : document.getElementById("provider-workspace");
    if (!rootNode || rootNode.getAttribute("data-provider-workspace-ready") === "1") return null;
    rootNode.setAttribute("data-provider-workspace-ready", "1");
    var pageMode = rootNode.getAttribute("data-provider-workspace-page") === "1";
    var tr = data.tr;
    var esc = data.esc;
    var switcher = core.createSwitcher();
    var state = {
      root: rootNode, workspaces: [], active: null, activeToken: 0, activeSignal: null,
      query: core.parseState(typeof location === "undefined" ? "" : location.search),
      cache: {}, els: {}, eventsBound: false, searchTimer: null, searchSeq: 0,
      searchController: null, detailController: null, cursorStack: []
    };
    var api = data.createClient(function () { return state.activeSignal; });
    var actions = null;

    function el(id) { return rootNode.querySelector("#" + id) || document.getElementById(id); }
    function setStatus(message, isError) {
      if (!state.els.status) return;
      state.els.status.textContent = message || "";
      state.els.status.classList.toggle("is-error", Boolean(isError));
    }
    function showNotice(key, fallback) {
      if (!pageMode) { rootNode.hidden = true; rootNode.innerHTML = ""; return; }
      rootNode.hidden = false;
      rootNode.innerHTML = '<p class="provider-notice" role="status" aria-live="polite">' +
        esc(tr(key, fallback)) + "</p>";
    }
    function isCurrent(token, providerId) { return switcher.isCurrent(token, providerId); }
    function hasScope(scope) {
      return Boolean(state.active && Array.isArray(state.active.scopes) && state.active.scopes.indexOf(scope) !== -1);
    }
    function updateUrl(replace, extra) {
      if (typeof history === "undefined") return;
      var url = location.pathname + core.stateQuery(state.query);
      var payload = Object.assign({ workspaceToken: state.activeToken, scrollY: window.scrollY || 0, customer: state.query.customerId || null }, extra || {});
      if (replace) history.replaceState(payload, "", url);
      else history.pushState(payload, "", url);
    }
    function clearTransientDom() {
      if (state.searchTimer) { clearTimeout(state.searchTimer); state.searchTimer = null; }
      if (state.searchController) { state.searchController.abort(); state.searchController = null; }
      if (state.detailController) { state.detailController.abort(); state.detailController = null; }
      state.cache = {};
      state.cursorStack = [];
      state.searchSeq += 1;
      ["overviewCards", "onboardingBody", "results", "detailBody", "productsBody", "billingBody", "grantsBody"].forEach(function (name) {
        if (state.els[name]) state.els[name].innerHTML = "";
      });
      if (state.els.search) state.els.search.value = "";
      if (state.els.detail) state.els.detail.hidden = true;
      if (state.els.count) state.els.count.textContent = "";
      if (state.els.next) state.els.next.disabled = true;
      if (state.els.prev) state.els.prev.disabled = true;
    }
    function buildShell() {
      if (!rootNode.querySelector(".provider-workspace-shell")) {
        rootNode.innerHTML = render.shellHtml();
        data.translateRoot(rootNode);
      }
      rootNode.hidden = false;
      state.els = {
        heading: el("provider-workspace-heading"), switcher: el("provider-workspace-switcher"),
        active: el("provider-workspace-active"), status: el("provider-workspace-status"),
        meta: el("provider-workspace-meta"),
        overviewControls: el("provider-overview-controls"), overviewCards: el("provider-overview-cards"),
        onboarding: el("provider-onboarding"), onboardingBody: el("provider-onboarding-body"),
        customers: el("provider-customers"), search: el("buyer-search"), statusFilter: el("provider-customer-status"),
        count: el("provider-customer-count"), results: el("buyer-results"),
        next: el("provider-next-page"), prev: el("provider-prev-page"),
        detail: el("provider-detail"), detailBody: el("provider-detail-body"), detailBack: el("provider-detail-back"),
        products: el("provider-products"), productsBody: el("provider-products-body"),
        billing: el("provider-billing"), billingBody: el("provider-billing-body"),
        grants: el("provider-grants"), grantsBody: el("provider-grants-body")
      };
      if (!state.eventsBound) {
        state.eventsBound = true;
        actions.bindEvents();
      }
    }
    function fillSwitcher() {
      if (!state.els.switcher) return;
      var options = [];
      if (!state.active) {
        options.push('<option value="">' + esc(tr("cloud-provider-select-placeholder", "Select an operating organization")) + "</option>");
      }
      state.workspaces.forEach(function (ws) {
        options.push('<option value="' + esc(ws.provider_org_id) + '">' + esc(ws.provider_name || ws.provider_org_id) + "</option>");
      });
      state.els.switcher.innerHTML = options.join("");
      state.els.switcher.value = state.active ? state.active.provider_org_id : "";
      if (state.els.heading) {
        state.els.heading.removeAttribute("data-i18n");
        state.els.heading.textContent = state.active
          ? tr("cloud-provider-manage", "Manage {name}", { name: state.active.provider_name || "" })
          : tr("cloud-provider-title", "Provider workspace");
      }
      if (state.els.active) {
        state.els.active.textContent = state.active
          ? tr("cloud-provider-active", "Active operating organization: {name}", { name: state.active.provider_name || "" })
          : tr("cloud-provider-select-placeholder", "Select an operating organization");
      }
    }
    function renderWorkspaceMeta() {
      if (!state.els.meta) return;
      if (!state.active) {
        state.els.meta.innerHTML = "";
        return;
      }
      state.els.meta.innerHTML = render.renderWorkspaceFields(state.active, tr, esc);
      data.translateRoot(state.els.meta);
    }
    function fillControls() {
      if (!state.els.overviewControls) return;
      var period = el("provider-period");
      if (period) period.value = String(state.query.periodDays || 30);
      var timezone = el("provider-timezone");
      if (timezone) timezone.value = state.query.timezone || (state.active && state.active.timezone) || "UTC";
      var currency = el("provider-currency");
      if (currency) currency.value = state.query.currency || (state.active && state.active.default_currency) || "USD";
      if (state.els.search && !state.searchTimer) state.els.search.value = state.query.q || "";
      if (state.els.statusFilter) state.els.statusFilter.value = state.query.status || "";
    }
    function applyScopeVisibility() {
      if (state.els.customers) state.els.customers.hidden = !hasScope("customers_search");
      if (state.els.products) state.els.products.hidden = !hasScope("products_read");
      if (state.els.billing) state.els.billing.hidden = !hasScope("billing_read");
    }
    function handleError(error, token, providerId) {
      if (error && error.name === "AbortError") return;
      if (!isCurrent(token, providerId)) return;
      if (error && (error.status === 401 || (error.status === 403 && error.code === "forbidden"))) {
        expireActive();
        return;
      }
      if (error && error.code === "destination_blocked") {
        setStatus(tr("provider-handoff-blocked", "This destination is not available for the selected object."), true);
        return;
      }
      if (error && error.code === "scope_denied") recheckAccess();
      var message = error && error.code === "scope_denied"
        ? tr("cloud-provider-restricted", "Restricted for your role")
        : (error && error.message) || tr("cloud-provider-request-failed", "The provider workspace request failed.");
      setStatus(message, true);
      if (typeof window !== "undefined" && window.gbLogError) window.gbLogError(error, "provider-workspace");
    }
    var membershipRequest;
    function clearSelection() {
      var shell = window.GBCloudShell;
      var provider = shell && shell.getContext && shell.getContext().provider;
      if (provider && shell.setContext && (provider === state.query.providerId ||
          (state.active && provider === state.active.provider_org_id))) {
        shell.setContext({ provider: "generalbots" });
      }
      resetUnavailableSelection(state, switcher, clearTransientDom, function () {
        try { sessionStorage.removeItem(STORAGE_KEY); } catch (error) { if (typeof console !== "undefined" && console.debug) console.debug("provider storage", error); }
      }, updateUrl);
      fillControls();
      fillSwitcher();
      renderWorkspaceMeta();
      applyScopeVisibility();
      setStatus("");
    }
    function expireActive() { resolveWorkspace(null); }
    function resolveWorkspace(requested) {
      clearSelection();
      loadWorkspaces(true, requested);
    }
    function selectWorkspace(workspace, preserveQuery) {
      var normalized = core.normalizeWorkspace(workspace);
      if (!normalized) return;
      workspace = normalized;
      var session = switcher.switchTo(workspace.provider_org_id);
      state.active = workspace;
      state.activeToken = session.token;
      state.activeSignal = session.signal;
      state.cache = {};
      if (!preserveQuery) state.query = core.parseState("");
      state.query.providerId = workspace.provider_org_id;
      try { sessionStorage.setItem(STORAGE_KEY, workspace.provider_org_id); } catch (error) { if (typeof console !== "undefined" && console.debug) console.debug("provider storage", error); }
      clearTransientDom();
      fillSwitcher();
      renderWorkspaceMeta();
      fillControls();
      applyScopeVisibility();
      updateUrl(true);
      setStatus("");
      actions.loadAll(session.token, workspace.provider_org_id, session.signal);
      if (state.query.customerId) actions.openCustomer(state.query.customerId, false);
      if (state.query.step) {
        var target = document.querySelector("#provider-" + state.query.step);
        if (target && target.scrollIntoView) target.scrollIntoView({ block: "start" });
        if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
      }
    }
    function loadWorkspaces(expired, requested) {
      var request = api.requestController(membershipRequest);
      membershipRequest = request;
      return api.request("", { signal: request.signal }).then(function (response) {
        if (membershipRequest !== request) return;
        state.workspaces = core.normalizeWorkspaces(response && response.workspaces);
        var wanted = requested || state.query.providerId;
        if (!state.workspaces.length) {
          if (state.query.providerId || state.active) clearSelection();
          var shortcut = document.getElementById("nav-provider-workspace");
          if (shortcut) shortcut.style.display = "none";
          showNotice("cloud-provider-none", "Provider workspace is available to verified provider staff.");
          return;
        }
        buildShell();
        if (wanted && !state.workspaces.some(function (w) { return w.provider_org_id === wanted; }) && !expired) {
          expireActive();
          return;
        }
        var stored = "";
        try { stored = sessionStorage.getItem(STORAGE_KEY) || ""; } catch (error) { if (typeof console !== "undefined" && console.debug) console.debug("provider storage", error); }
        var choice = core.chooseWorkspace(state.workspaces, { requested: wanted, stored: stored, expired: expired });
        if (choice.clearStored) {
          try { sessionStorage.removeItem(STORAGE_KEY); } catch (error) { if (typeof console !== "undefined" && console.debug) console.debug("provider storage", error); }
        }
        if (choice.workspace) {
          selectWorkspace(choice.workspace, !requested);
        } else {
          state.active = null;
          fillSwitcher();
          renderWorkspaceMeta();
          applyScopeVisibility();
          setStatus(choice.expired ? tr("cloud-provider-expired", "Your provider access changed. Choose an operating organization to continue.") : "", choice.expired);
        }
      }).catch(function (error) {
        if (membershipRequest !== request) return;
        if (error && error.status === 401) {
          showNotice("cloud-provider-signin", "Sign in to manage a provider workspace.");
        } else if (error && error.status === 403) {
          showNotice("cloud-provider-none", "Provider workspace is available to verified provider staff.");
        } else {
          setStatus((error && error.message) || tr("cloud-provider-request-failed", "The provider workspace request failed."), true);
        }
      });
    }
    function renderOverview(value) {
      if (!state.els.overviewCards) return;
      state.els.overviewCards.innerHTML = render.renderOverview(value, tr, esc);
      data.translateRoot(state.els.overviewCards);
    }
    function renderOnboarding(value) {
      if (!state.els.onboardingBody) return;
      state.els.onboardingBody.innerHTML = render.renderOnboarding(value, tr, esc);
      data.translateRoot(state.els.onboardingBody);
    }
    function renderCustomers(value) {
      if (!state.els.results) return;
      state.els.results.innerHTML = render.renderCustomers(value, tr, esc, hasScope("xrm_read"));
      data.translateRoot(state.els.results);
      var count = value && value.customers ? value.customers.length : 0;
      if (state.els.count) state.els.count.textContent = tr("cloud-provider-customer-count", "{count} customers", { count: count });
      if (state.els.next) state.els.next.disabled = !(value && value.has_more);
      if (state.els.prev) state.els.prev.disabled = !state.cursorStack.length;
    }
    function renderDetail() {
      if (!state.els.detailBody || !state.cache.detail) return;
      var opts = { canXrm: hasScope("xrm_read"), canQuotes: hasScope("quotes_write") };
      state.els.detailBody.innerHTML = render.renderCustomerDetail(state.cache.detail, state.cache.timeline, opts, tr, esc);
      data.translateRoot(state.els.detailBody);
      if (state.els.detail) state.els.detail.hidden = false;
    }
    function renderProducts() {
      if (!state.els.productsBody) return;
      state.els.productsBody.innerHTML = render.renderProducts(
        state.cache.products || [], state.cache.offers || [], hasScope("products_write"), tr, esc,
        state.cache.aiProducts || { offers: [], packs: [] }, state.cache.planAudit || []);
      data.translateRoot(state.els.productsBody);
    }
    function renderBilling() {
      if (!state.els.billingBody) return;
      state.els.billingBody.innerHTML = render.renderBilling(
        state.cache.invoices || [], state.cache.quotes || [], hasScope("quotes_write"), tr, esc,
        state.cache.aiUsage || { totals_by_currency: [] });
      data.translateRoot(state.els.billingBody);
    }
    function renderGrants() {
      if (!state.els.grantsBody) return;
      var value = state.cache.grants;
      if (!value) {
        var roles = Object.keys(core.ROLE_SCOPES).map(function (role) {
          return { role: role, scopes: core.ROLE_SCOPES[role] };
        });
        value = { roles: roles, grants: [] };
      }
      state.els.grantsBody.innerHTML = render.renderGrants(value, hasScope("grants_manage"), tr, esc);
      data.translateRoot(state.els.grantsBody);
    }
    function onPopState(event) {
      var parsed = core.parseState(location.search);
      if (!state.active || parsed.providerId !== state.active.provider_org_id ||
          (event && event.state && event.state.workspaceToken !== state.activeToken)) {
        // History entries from another seller cannot authorize a switch.
        updateUrl(true);
        return;
      }
      if (state.searchTimer) { clearTimeout(state.searchTimer); state.searchTimer = null; }
      state.query = parsed;
      fillControls();
      actions.loadAll(state.activeToken, state.active.provider_org_id, state.activeSignal);
      if (state.query.customerId) actions.openCustomer(state.query.customerId, false);
      else actions.closeCustomer();
      if (event && event.state && typeof event.state.scrollY === "number") {
        window.scrollTo(0, event.state.scrollY);
      }
    }

    var checking;
    function recheckAccess() {
      if (!state.active || document.hidden || !rootNode.isConnected || checking === state.activeToken) return;
      var token = state.activeToken, active = state.active;
      checking = token;
      api.request("", {}).then(function (response) {
        if (!isCurrent(token, active.provider_org_id)) return;
        var fresh = core.normalizeWorkspaces(response && response.workspaces)
          .filter(function (w) { return w.provider_org_id === active.provider_org_id; })[0];
        if (!fresh || fresh.role !== active.role || fresh.operating_branch_id !== active.operating_branch_id ||
            JSON.stringify(fresh.scopes.slice().sort()) !== JSON.stringify(active.scopes.slice().sort()) ||
            fresh.default_currency !== active.default_currency || fresh.timezone !== active.timezone) {
          expireActive();
        }
      }).catch(function (error) {
        handleError(error, token, active.provider_org_id);
      }).finally(function () { if (checking === token) checking = null; });
    }

    var app = {
      core: core, state: state, rootNode: rootNode, tr: tr, esc: esc, api: api,
      hasScope: hasScope, isCurrent: isCurrent, setStatus: setStatus,
      handleError: handleError, updateUrl: updateUrl, fillControls: fillControls,
      fillSwitcher: fillSwitcher, applyScopeVisibility: applyScopeVisibility,
      resolveWorkspace: resolveWorkspace, renderOverview: renderOverview,
      renderOnboarding: renderOnboarding, renderCustomers: renderCustomers,
      renderDetail: renderDetail, renderProducts: renderProducts,
      renderBilling: renderBilling, renderGrants: renderGrants
    };
    actions = Actions.create(app);

    if (typeof window !== "undefined") {
      window.addEventListener("popstate", onPopState);
      window.addEventListener("focus", recheckAccess);
      window.addEventListener("pageshow", function (event) { if (event.persisted) recheckAccess(); });
      window.setInterval(recheckAccess, 60000);
      window.addEventListener("localeChanged", function () {
        if (!state.active) return;
        fillSwitcher();
        renderWorkspaceMeta();
        if (state.cache.overview) renderOverview(state.cache.overview);
        if (state.cache.onboarding) renderOnboarding(state.cache.onboarding);
        if (state.cache.customers) renderCustomers(state.cache.customers);
        if (state.cache.detail) renderDetail();
        if (state.cache.products || state.cache.offers) renderProducts();
        if (state.cache.invoices || state.cache.quotes) renderBilling();
        renderGrants();
      });
    }
    rootNode.hidden = true;
    loadWorkspaces(false);
    return { state: state, mount: mount };
  }

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount);
    else mount();
  }
  return { mount: mount, resetUnavailableSelection: resetUnavailableSelection };
});
