/* #4224 — Pure rendering helpers for the Cloud SaaS provider admin page. */
(function (global) {
  'use strict';
  var REQUIREMENTS = {
    offer_not_published: ['cloud-saas-requirement-offer', 'Published offer'],
    domain_unverified: ['cloud-saas-requirement-domain', 'Verified custom domain'],
    settlement_unconfigured: ['cloud-saas-requirement-settlement', 'Valid settlement configuration'],
    provider_not_active: ['cloud-saas-requirement-active', 'Active provider'],
    provider_paused: ['cloud-saas-requirement-paused', 'Provider is paused'],
    provider_retired: ['cloud-saas-requirement-retired', 'Provider is retired']
  };
  var PROVIDER_STATUS = {
    draft: ['cloud-saas-status-draft', 'Draft'],
    active: ['cloud-saas-status-active', 'Active'],
    paused: ['cloud-saas-status-paused', 'Paused'],
    retired: ['cloud-saas-status-retired', 'Retired']
  };
  var SETTLEMENT_STATUS = {
    unconfigured: ['cloud-saas-settlement-unconfigured', 'Unconfigured'],
    pending: ['cloud-saas-settlement-pending', 'Pending'],
    configured: ['cloud-saas-settlement-configured', 'Configured'],
    suspended: ['cloud-saas-settlement-suspended', 'Suspended']
  };
  var GRANT_ROLES = {
    operator: ['cloud-saas-grants-role-operator', 'Operator'],
    admin: ['cloud-saas-grants-role-admin', 'Admin']
  };

  function requirementLabel(code, h) {
    var entry = REQUIREMENTS[code];
    return entry ? h.t(entry[0], entry[1]) : String(code || '');
  }

  function enumLabel(value, table, h) {
    var entry = table[value];
    return entry ? h.t(entry[0], entry[1]) : String(value == null ? '' : value);
  }

  function statusLabel(value, h) { return enumLabel(value, PROVIDER_STATUS, h); }
  function settlementLabel(value, h) { return enumLabel(value, SETTLEMENT_STATUS, h); }
  function roleLabel(value, h) { return enumLabel(value, GRANT_ROLES, h); }

  function renderRequirements(codes, h) {
    if (!codes || !codes.length) return '';
    return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-readiness-missing', 'Missing requirements')) +
      ': ' + codes.map(function (code) { return h.esc(requirementLabel(code, h)); }).join(', ') + '</p>';
  }

  function renderDomains(provider, h) {
    var domains = provider.domains || [];
    if (!domains.length) return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-no-domain', 'None')) + '</p>';
    return domains.map(function (domain) {
      var statusKey = domain.revoked ? 'cloud-saas-domain-revoked' :
        (domain.verified ? 'cloud-saas-domain-verified' : 'cloud-saas-domain-pending');
      var fallback = domain.revoked ? 'Revoked' : (domain.verified ? 'Verified' : 'Pending verification');
      return '<button type="button" class="btn btn-outline btn-sm domain-option" data-provider-id="' +
        h.esc(provider.id) + '" data-domain-host="' + h.esc(domain.host) + '">' +
        h.esc(domain.host) + ' · ' + h.esc(h.t(statusKey, fallback)) + '</button>';
    }).join(' ');
  }

  function renderOffers(provider, h) {
    var offers = provider.offers || [];
    if (!offers.length) {
      return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-offers-empty', 'No offers yet.')) + '</p>';
    }
    return offers.map(function (offer) {
      var price = String(offer.price_cents || 0);
      var host = offer.delivery_host ? offer.delivery_host :
        h.t('cloud-saas-offer-platform', 'Platform URL');
      var ready = offer.sale_ready ? h.t('cloud-saas-ready', 'Offer ready') :
        h.t('cloud-saas-not-ready', 'Offer not ready');
      return '<div class="provider-meta">' +
        '<strong>' + h.esc(offer.display_name) + '</strong>' +
        '<span>' + h.esc(offer.status) + '</span>' +
        '<span>' + h.esc(price + ' ' + (offer.currency || '')) + '</span>' +
        '<span>' + h.esc(host) + '</span>' +
        '<span>' + h.esc(ready) + '</span>' +
        '</div>' + renderRequirements(offer.missing, h);
    }).join('');
  }

  function renderProviders(providers, h) {
    if (!providers.length) {
      return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-empty', 'No SaaS providers registered on this installation yet.')) + '</p>';
    }
    return providers.map(function (provider) {
      var domains = (provider.verified_domains || []).length ?
        provider.verified_domains.join(', ') : h.t('cloud-saas-no-domain', 'None');
      var readyText = provider.offer_ready ?
        h.t('cloud-saas-ready', 'Offer ready') : h.t('cloud-saas-not-ready', 'Offer not ready');
      var missing = provider.readiness ? provider.readiness.missing : [];
      return '<article class="provider-item" role="listitem" data-provider-id="' + h.esc(provider.id) + '">' +
        '<h3 class="provider-title">' + h.esc(provider.display_name) +
        (provider.is_default ? ' <span class="badge">' + h.esc(h.t('cloud-saas-default-badge', 'Default')) + '</span>' : '') +
        '</h3>' +
        '<div class="provider-meta">' +
          '<span>' + h.esc(h.t('cloud-saas-slug', 'Public slug')) + ': ' + h.esc(provider.slug) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-org', 'Organization')) + ': ' + h.esc(provider.operating_org_name || provider.operating_org_id) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-branch', 'Branch')) + ': ' + h.esc(provider.commercial_branch_name || provider.commercial_branch_id) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-status', 'Status')) + ': ' + h.esc(statusLabel(provider.status, h)) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-settlement', 'Settlement')) + ': ' + h.esc(settlementLabel(provider.settlement_status, h)) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-revision', 'Revision')) + ': ' + h.esc(provider.revision) + '</span>' +
        '</div>' +
        '<div class="provider-meta">' +
          '<span>' + h.esc(h.t('cloud-saas-domains', 'Verified domains')) + ': ' + h.esc(domains) + '</span>' +
          '<span class="badge ' + (provider.offer_ready ? 'badge-ready' : 'badge-blocked') + '">' + h.esc(readyText) + '</span>' +
          '<a href="' + h.esc(provider.preview_url || '/store') + '" target="_blank" rel="noopener noreferrer">' +
            h.esc(h.t('cloud-saas-preview', 'Preview storefront')) + '</a>' +
        '</div>' +
        renderRequirements(missing, h) +
        '<div class="provider-meta"><strong>' + h.esc(h.t('cloud-saas-domain-list', 'Domains')) +
          '</strong></div><div class="seller-actions">' + renderDomains(provider, h) + '</div>' +
        '<div class="provider-meta"><strong>' + h.esc(h.t('cloud-saas-offers-title', 'Offers')) +
          '</strong></div>' + renderOffers(provider, h) +
        '<div class="seller-actions">' +
          '<button type="button" class="btn btn-outline btn-sm" data-provider-action="manage" data-id="' + h.esc(provider.id) + '">' +
            h.esc(h.t('cloud-saas-manage', 'Manage')) + '</button>' +
          '<button type="button" class="btn btn-outline btn-sm" data-provider-action="edit" data-id="' + h.esc(provider.id) + '">' +
            h.esc(h.t('cloud-saas-edit', 'Edit')) + '</button>' +
        '</div>' +
      '</article>';
    }).join('');
  }

  function renderGrants(grants, h) {
    if (!grants || !grants.length) {
      return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-grants-empty', 'No active operator grants.')) + '</p>';
    }
    return grants.map(function (grant) {
      var id = grant.id || '';
      var userLabel = grant.email || grant.username || grant.grantee_user_id || '';
      return '<div class="grant-item" data-grant-id="' + h.esc(id) + '">' +
        '<div class="provider-meta">' +
          '<strong>' + h.esc(userLabel) + '</strong>' +
          '<span>' + h.esc(grant.grantee_user_id || '') + '</span>' +
          '<span>' + h.esc(roleLabel(grant.role, h)) + '</span>' +
          '<span>' + h.esc(h.t('cloud-saas-revision', 'Revision')) + ': ' + h.esc(String(grant.revision || 1)) + '</span>' +
        '</div>' +
        '<div class="seller-actions">' +
          '<button type="button" class="btn btn-outline btn-sm" data-revoke-grant="' + h.esc(id) + '" data-provider-id="' + h.esc(grant.provider_id || '') + '">' +
            h.esc(h.t('cloud-saas-grants-revoke', 'Revoke access')) +
          '</button>' +
        '</div>' +
      '</div>';
    }).join('');
  }

  function renderEligible(organizations, selected, h, mode) {
    var cssClass = mode === 'transfer' ? 'transfer-branch-option' : 'branch-option';
    if (!organizations.length) {
      return '<p class="seller-hint">' + h.esc(h.t('cloud-saas-no-eligible', 'No eligible organizations found.')) + '</p>';
    }
    return organizations.map(function (org) {
      var branches = (org.branches || []).map(function (branch) {
        var pressed = selected.orgId === org.id && selected.branchId === branch.id;
        return '<button type="button" class="btn btn-outline btn-sm ' + cssClass +
          '" data-org-id="' + h.esc(org.id) + '" data-branch-id="' + h.esc(branch.id) +
          '" data-org-label="' + h.esc(org.name) + '" data-branch-label="' + h.esc(branch.name) +
          '" aria-pressed="' + (pressed ? 'true' : 'false') + '">' +
          h.esc(branch.name) + ' (' + h.esc(branch.slug) + ')</button>';
      }).join('');
      return '<fieldset class="org-option"><legend>' + h.esc(org.name) + ' (' + h.esc(org.slug) +
        ')</legend><div class="seller-actions">' + branches + '</div></fieldset>';
    }).join('');
  }

  var api = {
    renderProviders: renderProviders,
    renderEligible: renderEligible,
    renderDomains: renderDomains,
    renderOffers: renderOffers,
    renderGrants: renderGrants,
    requirementLabel: requirementLabel,
    statusLabel: statusLabel,
    settlementLabel: settlementLabel,
    roleLabel: roleLabel
  };
  if (typeof module !== 'undefined' && module.exports) module.exports = api;
  if (global) global.GBSaasProviderRender = api;
})(typeof window !== 'undefined' ? window : null);
