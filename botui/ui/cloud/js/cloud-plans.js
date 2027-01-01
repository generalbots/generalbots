document.addEventListener('DOMContentLoaded', async () => {
  const token = getToken();
  await loadPlans(token);
});

let allPlans = {};
let catalogProducts = [];
let publishedOffers = [];
let privateCloudOffers = [];
let currentPeriod = 'monthly';

async function loadPlans(token) {
  try {
    const [plansRes, catalogRes, offersRes] = await Promise.all([
      fetch(`${API_BASE}/plans`, {
        headers: { 'Authorization': `Bearer ${token}` },
      }),
      fetch('/api/catalog/plans'),
      fetch(`${API_BASE}/offers`, { headers: { 'Accept': 'application/json' } }).catch(() => null),
    ]);

    if (plansRes.ok) {
      const data = await plansRes.json();
      allPlans = data.plans || {};
      privateCloudOffers = Array.isArray(data.private_cloud_offers) ? data.private_cloud_offers : [];
    } else {
      showError(gbT('cloud-plans-load-failed', 'Failed to load plans'));
      return;
    }

    if (catalogRes.ok) {
      catalogProducts = await catalogRes.json();
    }

    if (offersRes && offersRes.ok) {
      try {
        const offerData = await offersRes.json();
        publishedOffers = window.GBCloudQuote ? window.GBCloudQuote.publishedOffers(offerData) : [];
      } catch (_) {
        publishedOffers = [];
      }
    }

    setupPeriodControl();
    renderPlans(currentPeriod);
    renderFeatureMatrix();
    updatePlanInvite();
    injectCatalogJsonLd();
    maybeOpenFromQuery();
  } catch (err) {
    showError(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message);
  }
}

function injectCatalogJsonLd() {
  if (catalogProducts.length === 0) return;
  const items = catalogProducts.map((p, i) => ({
    '@type': 'ListItem',
    position: i + 1,
    item: {
      '@type': 'Product',
      name: p.name,
      description: p.description || '',
      sku: p.sku || '',
      offers: {
        '@type': 'Offer',
        price: p.price_usd.toFixed(2),
        priceCurrency: p.currency,
        availability: 'https://schema.org/InStock',
      },
    },
  }));
  const schema = {
    '@context': 'https://schema.org',
    '@type': 'ItemList',
    itemListElement: items,
  };
  const existing = document.getElementById('catalog-schema');
  if (existing) existing.remove();
  const el = document.createElement('script');
  el.type = 'application/ld+json';
  el.id = 'catalog-schema';
  el.textContent = JSON.stringify(schema);
  document.head.appendChild(el);
}

function canonicalPlanId(value) {
  if (window.GBPlanCompare && typeof window.GBPlanCompare.canonicalPlanId === 'function') {
    return window.GBPlanCompare.canonicalPlanId(value) || '';
  }
  const raw = String(value || '').trim().toLowerCase().replace(/_/g, '-');
  if (raw === 'standard' || raw === 'shared') return 'shared';
  return raw;
}

function planKey(planId) {
  const canonical = canonicalPlanId(planId);
  if (allPlans[planId]) return planId;
  if (allPlans[canonical]) return canonical;
  return planId;
}

function hasPublishedYearlyOffer() {
  return !!selectPlanOffer('shared', 'yearly');
}

function selectPlanOffer(planId, period) {
  const quote = window.GBCloudQuote;
  return quote ? quote.selectPublishedOffer(publishedOffers, planId, period) : null;
}

function setupPeriodControl() {
  const control = document.getElementById('period-control');
  const trust = document.getElementById('trust-annual');
  const yearly = hasPublishedYearlyOffer();
  if (control) control.hidden = !yearly;
  if (trust) trust.hidden = !yearly;
  if (!yearly) {
    currentPeriod = 'monthly';
    const toggle = document.getElementById('period-toggle');
    if (toggle) toggle.checked = false;
  }
}

window.togglePeriod = function togglePeriod() {
  toggleBillingPeriod();
};

function renderPlans(period) {
  const grid = document.getElementById('plans-grid');
  const entries = Object.entries(allPlans);
  const Q = window.GBCloudQuote;
  const status = document.getElementById('plans-status');
  if (status && !entries.length) status.textContent = '';
  const compareIcon = '';

  grid.innerHTML = entries.map(([id, plan]) => {
    const isFree = plan.price.type === 'free';
    const isCustom = plan.price.type === 'custom';
    const periodLabel = period === 'yearly' ? gbT('cloud-plans-period-year', '/yr') : gbT('cloud-plans-period-month', '/mo');
    // Paid plans can only start checkout from a published server offer; the
    // price shown is the offer revision price, never local arithmetic (#4233).
    const offer = isFree || isCustom || !Q ? null : selectPlanOffer(id, period);
    let priceHtml;
    if (isFree) {
      priceHtml = gbT('cloud-price-free', 'Free');
    } else if (isCustom) {
      priceHtml = canonicalPlanId(id) === 'private-cloud' && privateCloudOffers.length &&
        window.GBPrivateCloudDelivery
        ? escapeHtml(window.GBPrivateCloudDelivery.priceText(privateCloudOffers[0]))
        : gbT('cloud-price-custom', 'Custom');
    } else if (offer) {
      priceHtml = (Q ? Q.formatMoney(offer.unit_amount_minor, offer.currency) : '$' + (offer.unit_amount_minor / 100).toFixed(2)) +
        '<span class="price-period">' + periodLabel + '</span>';
    } else {
      priceHtml = escapeHtml(gbT('cloud-plans-unavailable', 'Unavailable'));
    }
    const trialDays = offer ? offer.trial_days : 0;
    const disabled = !isFree && !isCustom && !offer;

    return `
      <div class="saas-plan-card">
        <h3>${escapeHtml(plan.name)}</h3>
        <div class="plan-subtitle">${escapeHtml(plan.description || '')}</div>
        <div class="price">
          ${priceHtml}
        </div>
        ${trialDays ? `<div class="plan-trial">${gbT('cloud-plans-trial', '{days}-day free trial — no credit card required', { days: trialDays })}</div>` : ''}
        ${disabled ? `<div class="plan-unavailable">${escapeHtml(gbT('cloud-plans-offer-unavailable', 'Checkout is unavailable for this offer right now.'))}</div>` : ''}
        <ul class="plan-features">
          ${(plan.features || []).map(f => '<li>' + featureLabel(f) + '</li>').join('')}
        </ul>
        <div class="plan-limits">
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-messages-day', 'Messages/day'))}</span><span>${formatLimit(plan.limits.messages_per_day)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-storage', 'Storage'))}</span><span>${formatStorage(plan.limits.storage_mb)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-bots', 'Bots'))}</span><span>${formatLimit(plan.limits.bots)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-users', 'Users'))}</span><span>${formatLimit(plan.limits.users)}</span></div>
        </div>
        <button class="btn-primary btn-block" ${disabled ? 'disabled aria-disabled="true"' : ''} onclick="selectPlan('${escapeHtml(id)}')">
          ${isFree ? gbT('cloud-plans-cta-start', 'Get Started') : isCustom ? (canonicalPlanId(id) === 'private-cloud' ? gbT('cloud-private-cloud-cta', 'Request pricing') : gbT('cloud-plans-cta-contact', 'Contact Us')) : disabled ? gbT('cloud-plans-cta-unavailable', 'Unavailable') : gbT('cloud-plans-cta-choose', 'Choose Plan')}
        </button>
        ${canonicalPlanId(id) === 'shared' ? `<button type="button" class="btn-secondary btn-block plan-compare-btn"
          data-plan-compare="${escapeHtml(id)}"
          hx-get="/cloud/partials/plans/standard/compare"
          hx-target="#plan-review" hx-sync="this:replace"
          aria-controls="plan-review" aria-expanded="false"
          data-i18n="cloud-compare-standard">${escapeHtml(gbT('cloud-compare-standard', 'Compare Standard'))}</button>` : ''}
      </div>
    `;
  }).join('');
}

function updatePlanInvite() {
  const summary = document.getElementById('plan-invite-summary');
  const plan = allPlans.shared;
  if (!summary || !plan) return;
  const Q = window.GBCloudQuote;
  const offer = Q ? selectPlanOffer('shared', currentPeriod) : null;
  const snippets = [];
  if (offer && Q) {
    snippets.push(Q.formatMoney(offer.unit_amount_minor, offer.currency) +
      (offer.trial_days ? ' · ' + gbT('cloud-quote-trial', '{days}-day trial', { days: offer.trial_days }) : ''));
  }
  if (plan.limits) {
    snippets.push(gbT('cloud-plan-review-bots', 'Bots') + ': ' + formatLimit(plan.limits.bots));
    snippets.push(gbT('cloud-plan-review-storage', 'Storage') + ': ' + formatStorage(plan.limits.storage_mb));
    snippets.push(gbT('cloud-plan-review-users', 'Users') + ': ' + formatLimit(plan.limits.users));
  }
  summary.textContent = snippets.join(' · ');
}

function renderFeatureMatrix() {
  const thead = document.getElementById('features-header');
  const tbody = document.getElementById('features-body');
  const entries = Object.entries(allPlans);

  thead.innerHTML = '<th>' + escapeHtml(gbT('cloud-plans-feature', 'Feature')) + '</th>' + entries.map(([id, p]) => '<th>' + escapeHtml(p.name) + '</th>').join('');

  const allFeatures = [...new Set(entries.flatMap(([_, p]) => p.features || []))];
  const allLimits = ['messages_per_day', 'storage_mb', 'bots', 'users', 'api_calls_per_day', 'kb_documents', 'apps'];

  tbody.innerHTML = '';

  allFeatures.forEach(feat => {
    tbody.innerHTML += '<tr><td class="feature-name">' + featureLabel(feat) + '</td>' +
      entries.map(([_, p]) => '<td class="' + ((p.features || []).includes(feat) ? 'check' : 'cross') + '">' +
        ((p.features || []).includes(feat) ? '✓' : '—') + '</td>').join('') + '</tr>';
  });

  tbody.innerHTML += '<tr class="section-divider"><td colspan="' + (entries.length + 1) + '">' + escapeHtml(gbT('cloud-plans-limits', 'Limits')) + '</td></tr>';

  allLimits.forEach(limit => {
    tbody.innerHTML += '<tr><td class="feature-name">' + limitLabel(limit) + '</td>' +
      entries.map(([_, p]) => {
        const hasLimit = p.limits && Object.prototype.hasOwnProperty.call(p.limits, limit);
        const val = hasLimit ? p.limits[limit] : undefined;
        const cell = val === null ? '∞' : (val === undefined || val === '' ? '—' : formatLimit(val));
        return '<td>' + escapeHtml(cell) + '</td>';
      }).join('') + '</tr>';
  });
}

function toggleBillingPeriod() {
  currentPeriod = document.getElementById('period-toggle').checked ? 'yearly' : 'monthly';
  if (currentPeriod === 'yearly' && !hasPublishedYearlyOffer()) currentPeriod = 'monthly';
  renderPlans(currentPeriod);
  updatePlanInvite();
}

function selectPlan(planId) {
  const key = planKey(planId);
  const plan = allPlans[key] || allPlans[planId];
  if (!plan) return;
  if (plan.price.type === 'custom') {
    if (canonicalPlanId(planId) === 'private-cloud') {
      window.location.href = '/private-cloud?plan=private-cloud';
      return;
    }
    window.location.href = '/private-cloud';
    return;
  }
  const isFree = plan.price.type === 'free';
  if (isFree) {
    window.location.href = (window.GB_LOGIN_URL || '/login') + '/signup?plan=free';
    return;
  }
  const Q = window.GBCloudQuote;
  const canonical = canonicalPlanId(planId);
  const offer = Q ? selectPlanOffer(canonical, currentPeriod) : null;
  const status = document.getElementById('plans-status');
  if (!offer) {
    if (status) {
      status.textContent = gbT('cloud-plans-offer-unavailable', 'Checkout is unavailable for this offer right now.');
      status.dataset.state = 'error';
    }
    return;
  }
  window.location.href = Q.quoteCheckoutUrl(offer);
}

function featureLabel(f) {
  const labels = {
    basic_chat: 'Basic Chat',
    file_upload: 'File Upload',
    email_support: 'Email Support',
    priority_support: 'Priority Support',
    custom_branding: 'Custom Branding',
    api_access: 'API Access',
    analytics: 'Analytics',
    sso_saml: 'SSO / SAML',
    sla_guarantee: 'SLA Guarantee',
    dedicated_support: 'Dedicated Support',
    on_premise: 'On-Premise Option',
    audit_logs: 'Audit Logs',
  };
  return gbT('cloud-plans-feature-' + f.replace(/_/g, '-'), labels[f] || f.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase()));
}

function limitLabel(l) {
  const labels = {
    messages_per_day: 'Messages / Day',
    storage_mb: 'Storage',
    bots: 'Bots',
    users: 'Users',
    api_calls_per_day: 'API Calls / Day',
    kb_documents: 'KB Documents',
    apps: 'Apps',
  };
  return gbT('cloud-plans-limit-' + l.replace(/_/g, '-'), labels[l] || l.replace(/_/g, ' ').replace(/\b\w/g, c => c.toUpperCase()));
}

function formatLimit(val) {
  if (val === null) return '∞';
  if (val === undefined || val === '') return '—';
  if (val >= 1000000) return (val / 1000000).toFixed(0) + 'M';
  if (val >= 1000) return (val / 1000).toFixed(0) + 'k';
  return val.toString();
}

function formatStorage(mb) {
  if (mb === null || mb === undefined) return '∞';
  if (mb >= 1024 * 1024) return (mb / 1024 / 1024).toFixed(0) + 'TB';
  if (mb >= 1024) return (mb / 1024).toFixed(0) + 'GB';
  return mb + 'MB';
}

function showError(msg) {
  document.getElementById('plans-grid').innerHTML = '<div class="saas-loading" style="color:var(--id-danger)">' + escapeHtml(msg) + '</div>';
}

function openCompare(planId, trigger, period) {
  if (canonicalPlanId(planId) !== 'shared') return Promise.resolve(null);
  const mount = document.getElementById('plan-review');
  if (!mount || !window.GBPlanCompare) return Promise.resolve(null);
  const invite = document.getElementById('plan-invite');
  if (trigger && trigger.setAttribute) trigger.setAttribute('aria-expanded', 'true');
  return window.GBPlanCompare.openPanel({
    mount: mount,
    trigger: trigger,
    period: period || currentPeriod,
    plans: allPlans,
    offers: publishedOffers,
    locale: (document.documentElement && document.documentElement.lang) || 'en',
    onClose: function () {
      if (trigger && trigger.setAttribute) trigger.setAttribute('aria-expanded', 'false');
      if (invite) invite.hidden = false;
    }
  });
}

function maybeOpenFromQuery() {
  try {
    const params = new URLSearchParams(window.location.search || '');
    const requested = params.get('plan');
    const compare = params.get('compare');
    if (!requested && !compare) return;
    const canonical = canonicalPlanId(requested || compare);
    if (canonical === 'shared' || requested === 'standard' || requested === 'shared' || compare === '1') {
      openCompare('shared', document.querySelector('[data-plan-compare="shared"]'), currentPeriod);
    }
  } catch (_) { /* keep plans page usable */ }
}

if (typeof document !== 'undefined' && document.addEventListener) {
  document.addEventListener('click', function (event) {
    const target = event.target && event.target.closest ? event.target.closest('[data-plan-compare]') : null;
    if (!target) return;
    if (!window.GBPlanCompare) return;
    event.preventDefault();
    openCompare(target.getAttribute('data-plan-compare'), target, currentPeriod);
  });
  // The interactive controller owns the panel when available. Its fallback
  // fragment must not replace a live review or reopen a dismissed dialog.
  document.addEventListener('htmx:beforeRequest', function (event) {
    const element = event.detail && event.detail.elt;
    if (window.GBPlanCompare && element && element.matches &&
        element.matches('[data-plan-compare]') && event.detail.target === document.getElementById('plan-review')) {
      event.preventDefault();
    }
  });
  document.addEventListener('htmx:afterSwap', function (event) {
    const target = event && event.target;
    if (!target || !target.querySelector) return;
    if (target.id !== 'plan-review' && !target.querySelector('#plan-review')) return;
    if (target.querySelector('[data-plan-compare-fragment]')) {
      openCompare('shared', document.querySelector('[data-plan-compare="shared"]'), currentPeriod);
    }
  });
}

function doLogout() {
  localStorage.removeItem('management_token');
  localStorage.removeItem('management_email');
  window.location.href = '/';
}

