document.addEventListener('DOMContentLoaded', async () => {
  const token = getToken();
  await loadPlans(token);
});

let allPlans = {};
let catalogProducts = [];
let publishedOffers = [];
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

    renderPlans(currentPeriod);
    renderFeatureMatrix();
    injectCatalogJsonLd();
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

function renderPlans(period) {
  const grid = document.getElementById('plans-grid');
  const entries = Object.entries(allPlans);
  const Q = window.GBCloudQuote;
  const status = document.getElementById('plans-status');
  if (status && !entries.length) status.textContent = '';

  grid.innerHTML = entries.map(([id, plan]) => {
    const isFree = plan.price.type === 'free';
    const isCustom = plan.price.type === 'custom';
    const periodLabel = period === 'yearly' ? gbT('cloud-plans-period-year', '/yr') : gbT('cloud-plans-period-month', '/mo');
    // Paid plans can only start checkout from a published server offer; the
    // price shown is the offer revision price, never local arithmetic (#4233).
    const offer = isFree || isCustom || !Q ? null : Q.selectPublishedOffer(publishedOffers, id, period);
    let priceHtml;
    if (isFree) {
      priceHtml = gbT('cloud-price-free', 'Free');
    } else if (isCustom) {
      priceHtml = gbT('cloud-price-custom', 'Custom');
    } else if (offer) {
      priceHtml = (Q ? Q.formatMoney(offer.unit_amount_minor, offer.currency) : '$' + (offer.unit_amount_minor / 100).toFixed(2)) +
        '<span class="price-period">' + periodLabel + '</span>';
    } else {
      priceHtml = escapeHtml(gbT('cloud-plans-unavailable', 'Unavailable'));
    }
    const trialDays = offer ? offer.trial_days : (isFree ? 0 : plan.trial_days);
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
        <button class="btn-primary btn-block" ${disabled ? 'disabled aria-disabled="true"' : ''} onclick="selectPlan('${id}')">
          ${isFree ? gbT('cloud-plans-cta-start', 'Get Started') : isCustom ? gbT('cloud-plans-cta-contact', 'Contact Us') : disabled ? gbT('cloud-plans-cta-unavailable', 'Unavailable') : gbT('cloud-plans-cta-choose', 'Choose Plan')}
        </button>
      </div>
    `;
  }).join('');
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
        const val = p.limits ? p.limits[limit] : null;
        return '<td>' + (val === null ? '∞' : formatLimit(val)) + '</td>';
      }).join('') + '</tr>';
  });
}

function toggleBillingPeriod() {
  currentPeriod = document.getElementById('period-toggle').checked ? 'yearly' : 'monthly';
  renderPlans(currentPeriod);
}

function selectPlan(planId) {
  const plan = allPlans[planId];
  if (!plan) return;
  if (plan.price.type === 'custom') {
    window.location.href = CLOUD_CONFIG.contactUrl;
    return;
  }
  const isFree = plan.price.type === 'free';
  if (isFree) {
    window.location.href = (window.GB_LOGIN_URL || '/login') + '/signup?plan=free';
    return;
  }
  const Q = window.GBCloudQuote;
  const offer = Q ? Q.selectPublishedOffer(publishedOffers, planId, currentPeriod) : null;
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
  if (val === null || val === undefined) return '∞';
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

function doLogout() {
  localStorage.removeItem('management_token');
  localStorage.removeItem('management_email');
  window.location.href = '/';
}

