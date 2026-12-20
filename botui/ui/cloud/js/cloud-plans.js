document.addEventListener('DOMContentLoaded', async () => {
  const token = getToken();
  await loadPlans(token);
});

let allPlans = {};
let catalogProducts = [];
let currentPeriod = 'monthly';

async function loadPlans(token) {
  try {
    const [plansRes, catalogRes] = await Promise.all([
      fetch(`${API_BASE}/plans`, {
        headers: { 'Authorization': `Bearer ${token}` },
      }),
      fetch('/api/catalog/plans'),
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

  grid.innerHTML = entries.map(([id, plan]) => {
    const isFree = plan.price.type === 'free';
    const isCustom = plan.price.type === 'custom';
    const monthlyAmount = isFree ? 0 : ((plan.price.amount_cents != null ? plan.price.amount_cents : (plan.price.amount || 0)) / 100);
    const yearlyAmount = monthlyAmount * 12 * 0.8;
    const displayAmount = period === 'yearly' ? yearlyAmount : monthlyAmount;
    const periodLabel = period === 'yearly' ? gbT('cloud-plans-period-year', '/yr') : gbT('cloud-plans-period-month', '/mo');

    return `
      <div class="saas-plan-card">
        <h3>${escapeHtml(plan.name)}</h3>
        <div class="plan-subtitle">${escapeHtml(plan.description || '')}</div>
        <div class="price">
          ${isFree ? gbT('cloud-price-free', 'Free') : isCustom ? gbT('cloud-price-custom', 'Custom') : '$' + displayAmount.toFixed(2) + '<span class="price-period">' + periodLabel + '</span>'}
        </div>
        ${plan.trial_days ? `<div class="plan-trial">${gbT('cloud-plans-trial', '{days}-day free trial — no credit card required', { days: plan.trial_days })}</div>` : ''}
        <ul class="plan-features">
          ${(plan.features || []).map(f => '<li>' + featureLabel(f) + '</li>').join('')}
        </ul>
        <div class="plan-limits">
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-messages-day', 'Messages/day'))}</span><span>${formatLimit(plan.limits.messages_per_day)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-storage', 'Storage'))}</span><span>${formatStorage(plan.limits.storage_mb)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-bots', 'Bots'))}</span><span>${formatLimit(plan.limits.bots)}</span></div>
          <div class="limit-row"><span>${escapeHtml(gbT('cloud-plans-limit-users', 'Users'))}</span><span>${formatLimit(plan.limits.users)}</span></div>
        </div>
        <button class="btn-primary btn-block" onclick="selectPlan('${id}')">
          ${isFree ? gbT('cloud-plans-cta-start', 'Get Started') : isCustom ? gbT('cloud-plans-cta-contact', 'Contact Us') : gbT('cloud-plans-cta-choose', 'Choose Plan')}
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
  const payload = encodeURIComponent(JSON.stringify({
    plan: planId,
    period: currentPeriod,
    storage: 5,
    ai: [],
    total: currentPeriod === 'yearly' ? (((plan.price.amount_cents != null ? plan.price.amount_cents : (plan.price.amount || 0)) / 100) * 12 * 0.8) : ((plan.price.amount_cents != null ? plan.price.amount_cents : (plan.price.amount || 0)) / 100),
    currency: 'usd',
  }));
  window.location.href = '/checkout?payload=' + payload;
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

