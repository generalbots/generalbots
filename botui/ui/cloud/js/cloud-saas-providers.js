/* #4224 — Cloud SaaS provider administration page. */
(function () {
  'use strict';
  var API = '/api/cloud/admin/saas-providers';
  var state = { providers: [], grants: [], installationId: null, selected: null, previewAction: null, branchOrg: null, branchId: null, transferOrg: null, transferBranch: null };

  function t(key, fallback, params) {
    var text = typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback;
    if (!text) text = fallback;
    if (params && typeof params === 'object') {
      Object.keys(params).forEach(function (name) {
        text = String(text)
          .split('{' + name + '}').join(String(params[name]))
          .split('{$' + name + '}').join(String(params[name]));
      });
    }
    return text;
  }
  function el(id) { return document.getElementById(id); }
  function esc(value) {
    if (window.escapeHtml) return window.escapeHtml(value == null ? '' : value);
    return String(value == null ? '' : value).replace(/[&<>"']/g, function (ch) {
      return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[ch];
    });
  }
  var Render = (typeof window !== 'undefined' && window.GBSaasProviderRender) || null;
  function renderHelpers() { return { t: t, esc: esc }; }
  function status(message, tone) {
    var node = el('saas-status');
    if (!node) return;
    node.textContent = message || '';
    node.dataset.tone = tone || 'info';
  }
  function csrfToken() {
    if (window.GBSecurity && typeof window.GBSecurity.csrfToken === 'function') {
      var live = window.GBSecurity.csrfToken();
      if (live) return live;
    }
    try {
      var match = String(document.cookie || '').match(/(?:^|;\s*)csrf_token=([^;]+)/);
      return match ? decodeURIComponent(match[1]) : '';
    } catch (_) { return ''; }
  }
  function headers(extra) {
    var out = { 'Accept': 'application/json' };
    try {
      var token = localStorage.getItem('management_token') || localStorage.getItem('gb-access-token') || '';
      if (!token && typeof window.getGBAccessToken === 'function') token = window.getGBAccessToken() || '';
      if (token) out.Authorization = 'Bearer ' + token;
    } catch (_) { /* storage unavailable */ }
    return Object.assign(out, extra || {});
  }
  function parseBody(res) {
    return res.text().then(function (text) {
      if (!text) return {};
      try { return JSON.parse(text); } catch (_) { return { message: text }; }
    });
  }
  function api(path, options) {
    var opts = options || {};
    var method = (opts.method || 'GET').toUpperCase();
    var init = { method: method, credentials: 'include', headers: headers(opts.headers) };
    if (method !== 'GET' && method !== 'HEAD' && method !== 'OPTIONS') {
      var csrf = csrfToken();
      if (csrf) init.headers['X-CSRF-Token'] = csrf;
    }
    if (opts.body !== undefined) {
      init.headers['Content-Type'] = 'application/json';
      init.body = JSON.stringify(opts.body);
    }
    return fetch(API + path, init).then(function (res) {
      return parseBody(res).then(function (data) { return { ok: res.ok, status: res.status, data: data }; });
    });
  }
  function errorMessage(result) {
    var data = result && result.data || {};
    return String(data.message || data.error || data.detail || ('HTTP ' + (result && result.status)));
  }
  function renderConflict(data) {
    var box = el('saas-conflict');
    if (!box) return;
    if (!data || !Array.isArray(data.diff)) { box.hidden = true; box.innerHTML = ''; return; }
    var rows = data.diff.map(function (row) {
      return '<div class="conflict-row"><strong>' + esc(row.field) + '</strong><span>' +
        esc(t('cloud-saas-conflict-current', 'Current')) + ': ' + esc(row.current) + ' → ' +
        esc(t('cloud-saas-conflict-proposed', 'Proposed')) + ': ' + esc(row.proposed) + '</span></div>';
    }).join('');
    box.innerHTML = '<p>' + esc(t('cloud-saas-stale-reload', 'This provider changed elsewhere. Reload before saving.')) + '</p>' + rows;
    box.hidden = false;
  }
  function renderProviders() {
    var list = el('provider-list');
    if (!list || !Render) return;
    list.innerHTML = Render.renderProviders(state.providers, renderHelpers());
  }
  function selectProvider(provider, fillForm) {
    state.selected = provider;
    state.previewAction = null;
    state.transferOrg = null;
    state.transferBranch = null;
    ['transfer-org-id', 'transfer-branch-id'].forEach(function (id) {
      var node = el(id); if (node) node.value = '';
    });
    var transferBox = el('transfer-orgs');
    if (transferBox) renderTransferEligible(transferBox._organizations || []);
    var box = el('provider-actions');
    if (box) box.hidden = false;
    var title = el('action-provider-name');
    if (title) title.textContent = provider.display_name + ' · ' + t('cloud-saas-revision', 'Revision') + ' ' + provider.revision;
    clearGrants();
    loadGrants(provider.id);
    var preview = el('impact-preview');
    if (preview) preview.textContent = '';
    ['pause-btn', 'retire-btn'].forEach(function (id) { var b = el(id); if (b) b.disabled = true; });
    var conflict = el('saas-conflict');
    if (conflict) { conflict.hidden = true; conflict.innerHTML = ''; }
    if (!fillForm) return;
    var pid = el('provider-id'); if (pid) pid.value = provider.id;
    var rev = el('expected-revision'); if (rev) rev.value = String(provider.revision);
    var name = el('provider-display-name'); if (name) name.value = provider.display_name || '';
    var slug = el('provider-slug'); if (slug) slug.value = provider.slug || '';
    var st = el('provider-status'); if (st) st.value = provider.status || 'draft';
    var settle = el('provider-settlement'); if (settle) settle.value = provider.settlement_status || 'unconfigured';
    var def = el('provider-make-default'); if (def) def.checked = provider.is_default === true;
    var reason = el('provider-reason'); if (reason) reason.value = '';
  }
  function clearGrants() {
    state.grants = [];
    var list = el('grant-list');
    if (list) list.innerHTML = '';
  }
  function renderGrants() {
    var list = el('grant-list');
    if (!list) return;
    list.innerHTML = Render ? Render.renderGrants(state.grants, renderHelpers()) : '';
  }
  function loadGrants(providerId) {
    if (!providerId) { clearGrants(); return Promise.resolve(); }
    return api('/' + encodeURIComponent(providerId) + '/grants').then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return result; }
      if (!state.selected || state.selected.id !== providerId) return result;
      state.grants = (result.data && result.data.grants) || [];
      renderGrants();
      return result;
    });
  }
  function resetForm() {
    state.selected = null;
    state.previewAction = null;
    state.branchOrg = null;
    state.branchId = null;
    var form = el('provider-form');
    if (form) form.reset();
    ['provider-id', 'expected-revision', 'operating-org-id', 'commercial-branch-id', 'transfer-org-id', 'transfer-branch-id'].forEach(function (id) { var n = el(id); if (n) n.value = ''; });
    state.transferOrg = null;
    state.transferBranch = null;
    clearGrants();
    var eligibleBox = el('eligible-orgs');
    if (eligibleBox) renderEligible(eligibleBox._organizations || []);
    var box = el('provider-actions');
    if (box) box.hidden = true;
    var conflict = el('saas-conflict');
    if (conflict) { conflict.hidden = true; conflict.innerHTML = ''; }
  }
  function renderEligible(organizations) {
    var container = el('eligible-orgs');
    if (!container) return;
    container._organizations = organizations || [];
    var heading = '<h3 id="eligible-title">' + esc(t('cloud-saas-eligible-title', 'Eligible organizations')) + '</h3>';
    container.innerHTML = heading + (Render ?
      Render.renderEligible(organizations, { orgId: state.branchOrg, branchId: state.branchId }, renderHelpers()) : '');
  }
  function renderTransferEligible(organizations) {
    var container = el('transfer-orgs');
    if (!container) return;
    container._organizations = organizations || [];
    var heading = '<h3 id="transfer-eligible-title">' + esc(t('cloud-saas-transfer-eligible', 'Eligible target organizations')) + '</h3>';
    container.innerHTML = heading + (Render ?
      Render.renderEligible(organizations, { orgId: state.transferOrg, branchId: state.transferBranch }, renderHelpers(), 'transfer') : '');
  }
  function loadEligible(query) {
    var qs = query ? '?q=' + encodeURIComponent(query) : '';
    return api('/eligible-organizations' + qs).then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return; }
      renderEligible((result.data && result.data.organizations) || []);
    });
  }
  function loadTransferEligible(query) {
    var qs = query ? '?q=' + encodeURIComponent(query) : '';
    return api('/eligible-organizations' + qs).then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return; }
      renderTransferEligible((result.data && result.data.organizations) || []);
    });
  }
  function syncSelectedProvider() {
    if (!state.selected) return;
    var selectedId = state.selected.id;
    var fresh = state.providers.filter(function (p) { return p.id === selectedId; })[0] || null;
    state.selected = fresh;
    state.previewAction = null;
    var box = el('provider-actions');
    if (!fresh) { if (box) box.hidden = true; return; }
    var title = el('action-provider-name');
    if (title) title.textContent = fresh.display_name + ' · ' + t('cloud-saas-revision', 'Revision') + ' ' + fresh.revision;
    // Refresh actions only. The draft still belongs to the revision opened for editing.
    ['pause-btn', 'retire-btn'].forEach(function (id) { var b = el(id); if (b) b.disabled = true; });
  }
  function loadProviders() {
    return api('').then(function (result) {
      var denied = el('saas-denied');
      var area = el('saas-admin-area');
      if (!result.ok) {
        if (denied) denied.hidden = false;
        if (area) area.hidden = true;
        status(errorMessage(result), 'error');
        return result;
      }
      if (denied) denied.hidden = true;
      if (area) area.hidden = false;
      state.installationId = result.data.installation_id || null;
      state.providers = result.data.providers || [];
      syncSelectedProvider();
      renderProviders();
      var navLink = document.getElementById('nav-saas-providers');
      if (navLink) navLink.style.display = 'flex';
      status(t('cloud-saas-loaded', 'Providers loaded.'), 'info');
      return result;
    });
  }
  function submitProvider(event) {
    event.preventDefault();
    var providerId = (el('provider-id') || {}).value || '';
    var displayName = ((el('provider-display-name') || {}).value || '').trim();
    var slug = ((el('provider-slug') || {}).value || '').trim();
    var st = (el('provider-status') || {}).value || 'draft';
    var settlement = (el('provider-settlement') || {}).value || 'unconfigured';
    var reason = ((el('provider-reason') || {}).value || '').trim();
    var makeDefault = !!(el('provider-make-default') || {}).checked;
    if (!displayName || !slug) { status(t('cloud-saas-name-slug-required', 'Public name and slug are required.'), 'error'); return; }
    if (!providerId) {
      var orgId = (el('operating-org-id') || {}).value || '';
      var branchId = (el('commercial-branch-id') || {}).value || '';
      if (!orgId || !branchId) { status(t('cloud-saas-select-org', 'Choose an operating organization and branch.'), 'error'); return; }
      api('', { method: 'POST', body: { operating_org_id: orgId, commercial_branch_id: branchId, slug: slug, display_name: displayName, status: st, settlement_status: settlement, make_default: makeDefault, reason: reason || null } })
        .then(function (result) {
          if (!result.ok) { status(errorMessage(result), 'error'); renderConflict(result.data); return; }
          status(t('cloud-saas-created', 'Provider draft saved.'), 'success');
          resetForm();
          return loadProviders().then(function () { return loadEligible((el('org-find') || {}).value || ''); });
        });
      return;
    }
    var expected = Number((el('expected-revision') || {}).value || 0);
    api('/' + encodeURIComponent(providerId), { method: 'PUT', body: { expected_revision: expected, display_name: displayName, slug: slug, status: st, settlement_status: settlement, set_default: makeDefault, reason: reason || null } })
      .then(function (result) {
        if (!result.ok) {
          status(errorMessage(result), 'error');
          renderConflict(result.data);
          if (result.data && result.data.error === 'impact_confirmation_required') renderImpact(result.data.impact_preview);
          return;
        }
        // A follow-up list read may already include another administrator's edit.
        // Advance this draft only to the revision acknowledged for its own write.
        var saved = result.data && result.data.provider;
        var revision = el('expected-revision');
        if (saved && saved.id === providerId && Number(saved.revision) === expected + 1 &&
            (el('provider-id') || {}).value === providerId && revision && Number(revision.value) === expected) {
          revision.value = String(saved.revision);
        }
        status(t('cloud-saas-updated', 'Provider updated.'), 'success');
        return loadProviders();
      });
  }
  function renderImpact(preview) {
    var node = el('impact-preview');
    if (!node) return;
    if (!preview) { node.textContent = t('cloud-saas-no-impact', 'No impact preview available.'); return; }
    var totals = preview.currency_totals || {};
    var totalText = Object.keys(totals).map(function (k) { return k + ' ' + totals[k]; }).join(', ') || '0';
    node.innerHTML = '<strong>' + esc(t('cloud-saas-impact-title', 'Impact preview')) + ' (' + esc(preview.action) + ')</strong>' +
      '<div>' + esc(t('cloud-saas-impact-stops', 'Stops new sales')) + ': ' + esc(String(!!preview.stops_new_sales)) +
      ' · ' + esc(t('cloud-saas-impact-access', 'Preserves existing access')) + ': ' + esc(String(!!preview.preserves_existing_access)) +
      ' · ' + esc(t('cloud-saas-impact-reassign', 'Reassigns contracts')) + ': ' + esc(String(!!preview.reassigns_contracts)) + '</div>' +
      '<div>' + esc(t('cloud-saas-impact-customers', 'Active customers')) + ': ' + esc(preview.active_customer_accounts) +
      ' · ' + esc(t('cloud-saas-impact-bindings', 'Active services')) + ': ' + esc(preview.active_service_bindings) +
      ' · ' + esc(t('cloud-saas-impact-invoices', 'Invoices preserved')) + ': ' + esc(preview.existing_invoices_preserved) +
      ' · ' + esc(t('cloud-saas-impact-totals', 'Currency totals')) + ': ' + esc(totalText) + '</div>';
  }
  function previewImpact(action) {
    if (!state.selected) return;
    var id = state.selected.id;
    api('/' + encodeURIComponent(id) + '/impact?action=' + encodeURIComponent(action)).then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return; }
      state.previewAction = action;
      renderImpact(result.data && result.data.impact_preview);
      ['pause-btn', 'retire-btn'].forEach(function (btnId) { var b = el(btnId); if (b) b.disabled = true; });
      var btn = el(action === 'pause' ? 'pause-btn' : 'retire-btn');
      if (btn) btn.disabled = false;
      status(t('cloud-saas-impact-loaded', 'Impact preview loaded. Confirm to continue.'), 'info');
    });
  }
  function domainAction(kind) {
    if (!state.selected) return;
    var host = ((el('domain-host') || {}).value || '').trim();
    if (!host) { status(t('cloud-saas-domain-required', 'Enter a domain host.'), 'error'); return; }
    var body = { host: host, verify: kind === 'verify', revoke: kind === 'revoke', reason: ((el('action-reason') || {}).value || '').trim() || null };
    api('/' + encodeURIComponent(state.selected.id) + '/domains', { method: 'POST', body: body }).then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return; }
      status(t('cloud-saas-domain-updated', 'Domain updated.'), 'success');
      return loadProviders();
    });
  }
  function grantOperator() {
    if (!state.selected) return;
    var userId = ((el('grant-user-id') || {}).value || '').trim();
    var role = (el('grant-role') || {}).value || 'operator';
    var reason = ((el('grant-reason') || {}).value || '').trim();
    if (!userId) { status(t('cloud-saas-grants-required', 'Enter a user ID to grant access.'), 'error'); return; }
    api('/' + encodeURIComponent(state.selected.id) + '/grants', {
      method: 'POST',
      body: { grantee_user_id: userId, role: role, reason: reason || null }
    }).then(function (result) {
      if (!result.ok) { status(errorMessage(result), 'error'); return; }
      var userInput = el('grant-user-id'); if (userInput) userInput.value = '';
      var reasonInput = el('grant-reason'); if (reasonInput) reasonInput.value = '';
      status(t('cloud-saas-grants-updated', 'Operator grant saved.'), 'success');
      return loadGrants(state.selected && state.selected.id);
    });
  }
  function revokeGrant(grantId) {
    if (!state.selected || !grantId) return;
    api('/' + encodeURIComponent(state.selected.id) + '/grants/' + encodeURIComponent(grantId), { method: 'DELETE' })
      .then(function (result) {
        if (!result.ok) { status(errorMessage(result), 'error'); return; }
        status(t('cloud-saas-grants-revoked', 'Operator grant revoked.'), 'success');
        return loadGrants(state.selected && state.selected.id);
      });
  }
  function lifecycleAction(action) {
    if (!state.selected) return;
    if (state.previewAction !== action) { status(t('cloud-saas-preview-first', 'Preview impact before pausing or retiring.'), 'error'); return; }
    var reason = ((el('action-reason') || {}).value || '').trim();
    var disposition = ((el('action-disposition') || {}).value || '').trim();
    if (!reason) { status(t('cloud-saas-reason-required', 'A reason is required.'), 'error'); return; }
    if (action === 'retire' && !disposition) { status(t('cloud-saas-disposition-required', 'A customer disposition is required for retirement.'), 'error'); return; }
    var body = { expected_revision: state.selected.revision, status: action === 'pause' ? 'paused' : 'retired', reason: reason, confirm_impact: true, customer_disposition: action === 'retire' ? disposition : null };
    api('/' + encodeURIComponent(state.selected.id), { method: 'PUT', body: body }).then(function (result) {
      if (!result.ok) {
        status(errorMessage(result), 'error');
        renderConflict(result.data);
        if (result.data && result.data.error === 'impact_confirmation_required') renderImpact(result.data.impact_preview);
        return;
      }
      status(action === 'pause' ? t('cloud-saas-paused', 'Provider paused.') : t('cloud-saas-retired', 'Provider retired.'), 'success');
      if (result.data && result.data.impact_preview) renderImpact(result.data.impact_preview);
      return loadProviders();
    });
  }
  function transferProvider() {
    if (!state.selected) return;
    var orgId = state.transferOrg || ((el('transfer-org-id') || {}).value || '').trim();
    var branchId = state.transferBranch || ((el('transfer-branch-id') || {}).value || '').trim();
    var reason = ((el('transfer-reason') || {}).value || '').trim();
    if (!orgId || !branchId || !reason) { status(t('cloud-saas-transfer-required', 'Target organization, branch and reason are required.'), 'error'); return; }
    api('/' + encodeURIComponent(state.selected.id) + '/transfer', { method: 'POST', body: { expected_revision: state.selected.revision, operating_org_id: orgId, commercial_branch_id: branchId, reason: reason } })
      .then(function (result) {
        if (!result.ok) { status(errorMessage(result), 'error'); renderConflict(result.data); return; }
        status(t('cloud-saas-transferred', 'Provider transferred.'), 'success');
        state.transferOrg = null;
        state.transferBranch = null;
        return loadProviders().then(function () {
          return loadTransferEligible(((el('transfer-org-find') || {}).value || '').trim());
        });
      });
  }
  function bind() {
    var form = el('provider-form'); if (form) form.addEventListener('submit', submitProvider);
    var reset = el('provider-reset'); if (reset) reset.addEventListener('click', resetForm);
    var reload = el('reload-providers-btn'); if (reload) reload.addEventListener('click', function () {
      loadProviders().then(function (result) {
        if (!result || !result.ok) return;
        loadEligible(((el('org-find') || {}).value || '').trim());
        loadTransferEligible(((el('transfer-org-find') || {}).value || '').trim());
      });
    });
    var list = el('provider-list');
    if (list) list.addEventListener('click', function (event) {
      var target = event.target;
      var domainButton = target && target.closest ? target.closest('[data-domain-host]') : null;
      if (domainButton) {
        var owner = state.providers.filter(function (p) { return p.id === domainButton.dataset.providerId; })[0];
        if (owner) selectProvider(owner, false);
        var host = el('domain-host'); if (host) host.value = domainButton.dataset.domainHost || '';
        return;
      }
      var button = target && target.closest ? target.closest('[data-provider-action]') : null;
      if (!button) return;
      var provider = state.providers.filter(function (p) { return p.id === button.dataset.id; })[0];
      if (!provider) return;
      selectProvider(provider, button.dataset.providerAction === 'edit');
    });
    var eligible = el('eligible-orgs');
    if (eligible) eligible.addEventListener('click', function (event) {
      var button = event.target && event.target.closest ? event.target.closest('.branch-option') : null;
      if (!button) return;
      state.branchOrg = button.dataset.orgId;
      state.branchId = button.dataset.branchId;
      var org = el('operating-org-id'); if (org) org.value = state.branchOrg;
      var branch = el('commercial-branch-id'); if (branch) branch.value = state.branchId;
      Array.prototype.forEach.call(eligible.querySelectorAll('.branch-option'), function (b) { b.setAttribute('aria-pressed', b === button ? 'true' : 'false'); });
      status(t('cloud-saas-org-selected', 'Selected {org} · {branch}', { org: button.dataset.orgLabel, branch: button.dataset.branchLabel }), 'info');
      var name = el('provider-display-name');
      if (name && !name.value) name.value = button.dataset.orgLabel || '';
      var slug = el('provider-slug');
      if (slug && !slug.value) slug.value = String(button.dataset.orgLabel || '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
    });
    var transferOrgs = el('transfer-orgs');
    if (transferOrgs) transferOrgs.addEventListener('click', function (event) {
      var button = event.target && event.target.closest ? event.target.closest('.transfer-branch-option') : null;
      if (!button) return;
      state.transferOrg = button.dataset.orgId;
      state.transferBranch = button.dataset.branchId;
      var org = el('transfer-org-id'); if (org) org.value = state.transferOrg;
      var branch = el('transfer-branch-id'); if (branch) branch.value = state.transferBranch;
      Array.prototype.forEach.call(transferOrgs.querySelectorAll('.transfer-branch-option'), function (b) {
        b.setAttribute('aria-pressed', b === button ? 'true' : 'false');
      });
      status(t('cloud-saas-transfer-selected', 'Selected {org} · {branch}', {
        org: button.dataset.orgLabel, branch: button.dataset.branchLabel
      }), 'info');
    });
    var hasHtmx = !!(window.htmx && typeof window.htmx.ajax === 'function');
    var transferSearch = el('transfer-org-find');
    if (transferSearch && !hasHtmx) {
      var transferTimer = null;
      transferSearch.addEventListener('input', function () {
        clearTimeout(transferTimer);
        transferTimer = setTimeout(function () {
          loadTransferEligible(transferSearch.value.trim());
        }, 250);
      });
    }
    var search = el('org-find');
    if (search && !hasHtmx) {
      var timer = null;
      search.addEventListener('input', function () {
        clearTimeout(timer);
        timer = setTimeout(function () { loadEligible(search.value.trim()); }, 250);
      });
    }
    var grantList = el('grant-list');
    if (grantList) grantList.addEventListener('click', function (event) {
      var button = event.target && event.target.closest ? event.target.closest('[data-revoke-grant]') : null;
      if (!button) return;
      revokeGrant(button.dataset.revokeGrant);
    });
    var bindClick = function (id, handler) { var n = el(id); if (n) n.addEventListener('click', handler); };
    bindClick('domain-add-btn', function () { domainAction('add'); });
    bindClick('domain-verify-btn', function () { domainAction('verify'); });
    bindClick('domain-revoke-btn', function () { domainAction('revoke'); });
    bindClick('preview-pause-btn', function () { previewImpact('pause'); });
    bindClick('preview-retire-btn', function () { previewImpact('retire'); });
    bindClick('pause-btn', function () { lifecycleAction('pause'); });
    bindClick('retire-btn', function () { lifecycleAction('retire'); });
    bindClick('transfer-btn', transferProvider);
    bindClick('grant-btn', grantOperator);
  }
  document.addEventListener('DOMContentLoaded', function () {
    bind();
    loadProviders().then(function (result) {
      if (!result || !result.ok) return null;
      return loadEligible('').then(function () { return loadTransferEligible(''); });
    });
  });
})();
