const API_BASE = '/api/cloud';

const CLOUD_CONFIG = {
  baseUrl: 'https://generalbots.org',
  contactUrl: 'https://generalbots.org/contact',
  docsUrl: 'https://docs.generalbots.org',
};

function hasCloudUiSession() {
  try { return /(?:^|;\s*)gb-auth=1(?:;|$)/.test(document.cookie || ''); } catch (_) { return false; }
}
var GB_SSO_KEY = 'gb_sso_state';
function gbConsumeSso(state, ts) {
  var raw = null, h = location.hostname;
  try { document.cookie.split(';').forEach(function (c) { c = c.trim(); if (c.indexOf(GB_SSO_KEY + '=') === 0) raw = c.slice(GB_SSO_KEY.length + 1); }); } catch (_) {}
  var d = h === 'localhost' || h === '127.0.0.1' ? '' : (h.split('.').length > 2 ? '.' + h.split('.').slice(1).join('.') : '');
  document.cookie = GB_SSO_KEY + '=; Path=/; SameSite=Lax; Max-Age=-1' + (d ? '; Domain=' + d : '') + (location.protocol === 'https:' ? '; Secure' : '');
  if (!raw || !state || !/^\d{10,15}$/.test(String(ts))) return false;
  var t = Number(ts), now = Date.now();
  if (now - t > 60000 || t - now > 5000) return false;
  try { var p = decodeURIComponent(raw).split('.'); return p.length === 2 && p[0] === state && p[1] === String(ts); } catch (_) { return false; }
}
(function () {
  var u = new URL(window.location.href), f = new URLSearchParams(u.hash.replace(/^#/, ''));
  var tok = f.get('gb_token'), changed = false;
  if (tok && (!f.get('gb_state') || !gbConsumeSso(f.get('gb_state'), f.get('gb_ts')))) tok = '';
  if (tok) {
    try { localStorage.setItem('management_token', tok); localStorage.setItem('management_email', f.get('email') || ''); localStorage.setItem('management_name', f.get('name') || ''); } catch (_) {}
    changed = true;
  }
  ['token', 'email', 'name', 'gb_token', 'gb_state', 'gb_ts'].forEach(function (k) { if (u.searchParams.has(k)) { u.searchParams.delete(k); changed = true; } });
  if (u.hash) { u.hash = ''; changed = true; }
  if (changed) window.history.replaceState({}, '', u.pathname + u.search);
})();

const SVG = {
  robot: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="4" y="7" width="16" height="13" rx="3"/><circle cx="9" cy="11" r="1.5" fill="currentColor"/><circle cx="15" cy="11" r="1.5" fill="currentColor"/><path d="M9 16c1.5 1.5 4.5 1.5 6 0"/><path d="M8 7V4M16 7V4"/></svg>',
  dashboard: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="3" y="3" width="8" height="8" rx="2"/><rect x="13" y="3" width="8" height="5" rx="2"/><rect x="3" y="13" width="8" height="8" rx="2"/><rect x="13" y="10" width="8" height="11" rx="2"/></svg>',
  vps: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="5" y="3" width="14" height="18" rx="2"/><path d="M9 7h6M9 11h6M9 15h6"/><path d="M9 19h6"/></svg>',
  gpu: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="4" y="6" width="16" height="12" rx="2"/><circle cx="10" cy="12" r="2"/><circle cx="17" cy="11" r="1"/><path d="M10 16v2M14 16v2"/></svg>',
  storage: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v6c0 1.66 3.58 3 8 3s8-1.34 8-3V6"/><path d="M4 12v6c0 1.66 3.58 3 8 3s8-1.34 8-3v-6"/></svg>',
  phone: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M22 16.92v3a2 2 0 01-2.18 2 19.8 19.8 0 01-8.63-3.07 19.5 19.5 0 01-6-6 19.8 19.8 0 01-3.07-8.67A2 2 0 014.11 2h3a2 2 0 012 1.72c.127.96.362 1.903.7 2.81a2 2 0 01-.45 2.11L8.09 9.91a16 16 0 006 6l1.27-1.27a2 2 0 012.11-.45c.907.338 1.85.573 2.81.7A2 2 0 0122 16.92z"/></svg>',
  appstore: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>',
  services: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M20 7l-8-4-8 4v10l8 4 8-4V7z"/><path d="M12 11v6"/><path d="M8 9v2"/><path d="M16 9v2"/></svg>',
  invoices: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M14 2H6a2 2 0 00-2 2v16a2 2 0 002 2h12a2 2 0 002-2V8l-6-6z"/><path d="M14 2v6h6"/><path d="M16 13H8"/><path d="M16 17H8"/><path d="M10 9H8"/></svg>',
  cards: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="1" y="6" width="22" height="12" rx="2"/><path d="M1 10h22"/><circle cx="7" cy="14" r="1"/><circle cx="11" cy="14" r="1"/></svg>',
  profile: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="12" cy="8" r="4"/><path d="M4 20c0-4 3.58-7 8-7s8 3 8 7"/></svg>',
  orgs: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M17 21v-2a4 4 0 00-4-4H5a4 4 0 00-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 00-3-3.87"/><path d="M16 3.13a4 4 0 010 7.75"/></svg>',
  offers: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>',
  llm: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>',
  settings: '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-2 2 2 2 0 01-2-2v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83 0 2 2 0 010-2.83l.06-.06A1.65 1.65 0 004.68 15a1.65 1.65 0 00-1.51-1H3a2 2 0 01-2-2 2 2 0 012-2h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 010-2.83 2 2 0 012.83 0l.06.06A1.65 1.65 0 009 4.68a1.65 1.65 0 001-1.51V3a2 2 0 012-2 2 2 0 012 2v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 0 2 2 0 010 2.83l-.06.06A1.65 1.65 0 0019.32 9a1.65 1.65 0 001.51 1H21a2 2 0 012 2 2 2 0 01-2 2h-.09a1.65 1.65 0 00-1.51 1z"/></svg>',
  logout: '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M9 21H5a2 2 0 01-2-2V5a2 2 0 012-2h4"/><path d="M16 17l5-5-5-5"/><path d="M21 12H9"/></svg>',
};


(function gbCloudCookieFetch() {
  if (window.__gbCloudFetchWrapped) return;
  window.__gbCloudFetchWrapped = true;
  var nativeFetch = window.fetch.bind(window);
  window.fetch = function (input, init) {
    try {
      var opts = init ? Object.assign({}, init) : {};
      var headers = opts.headers;
      if (headers && typeof headers === 'object' &&
          !(typeof Headers !== 'undefined' && headers instanceof Headers)) {
        var copy = {};
        Object.keys(headers).forEach(function (key) { copy[key] = headers[key]; });
        if (copy.Authorization === 'Bearer cookie' || copy.Authorization === 'Bearer undefined' ||
            copy.Authorization === 'Bearer null') {
          delete copy.Authorization;
        }
        if (copy.authorization === 'Bearer cookie') delete copy.authorization;
        opts.headers = copy;
      }
      var url = typeof input === 'string' ? input : ((input && input.url) || '');
      if (url.indexOf('/api/') === 0) opts.credentials = opts.credentials || 'same-origin';
      return nativeFetch(input, opts);
    } catch (_) {
      return nativeFetch(input, init);
    }
  };
})();

async function initCloudShell() {
  if (window.GBCloudShell && typeof window.GBCloudShell.init === 'function') {
    try { await window.GBCloudShell.init(); } catch (_) { /* shell failure keeps page usable */ }
  }
}

document.addEventListener('DOMContentLoaded', async () => {
  document.querySelectorAll("a[data-cloud-contact]").forEach(link => {
    link.href = CLOUD_CONFIG.contactUrl;
  });
  const token = requireAuth();
  const authenticated = !!token;

  await initCloudShell();

  if (authenticated) {
    const email = localStorage.getItem('management_email') || '';
    const isAdmin = localStorage.getItem('management_is_admin') === 'true';

    const emailEl = document.getElementById('sidebar-email');
    if (emailEl) emailEl.textContent = email;

    const avatarEl = document.getElementById('sidebar-avatar');
    if (avatarEl && email) {
      avatarEl.textContent = email[0].toUpperCase();
      avatarEl.title = email;
    }

    const userEmail = document.getElementById('user-email');
    if (userEmail) userEmail.textContent = email;

    const logoutBtn = document.getElementById('sidebar-logout');
    if (logoutBtn) logoutBtn.style.display = '';
    const signupBtn = document.getElementById('sidebar-signup');
    if (signupBtn) signupBtn.style.display = 'none';

    try { loadDashboardOrgs(token).catch(() => {}); } catch (_) { window.gbLogError ? gbLogError(_, "initNavActive") : console.error("initNavActive", _); }
    try { loadDashboardPlans(token).catch(() => {}); } catch (_) { window.gbLogError ? gbLogError(_, "initNavActive") : console.error("initNavActive", _); }

    try {
      const res = await fetch(`${API_BASE}/organizations`, {
        headers: { 'Authorization': `Bearer ${token}` },
      });
      if (res.ok) {
        const data = await res.json();
        const isAdmin = data.is_admin === true;
        localStorage.setItem('management_is_admin', isAdmin ? 'true' : 'false');
        if (window.GBCloudShell && typeof window.GBCloudShell.setWorkspaces === 'function') {
          const raw = Array.isArray(data) ? data : (data && (data.organizations || data.workspaces)) || [];
          window.GBCloudShell.setWorkspaces(raw);
        }
        if (isAdmin) {
          const navVouchers = document.getElementById('nav-vouchers');
          if (navVouchers) navVouchers.style.display = 'flex';
          const avatarEl = document.getElementById('sidebar-avatar');
          if (avatarEl) avatarEl.title = gbT('cloud-role-super-admin', 'Super Admin');
        }
      }
    } catch (_) { window.gbLogError ? gbLogError(_, "initNavActive") : console.error("initNavActive", _); }

    try {
      const saasNav = document.getElementById('nav-saas-providers');
      if (saasNav) {
        const probe = await fetch(`${API_BASE}/admin/saas-providers`, {
          credentials: 'include',
          headers: { 'Authorization': `Bearer ${token}`, 'Accept': 'application/json' },
        });
        if (probe.ok) saasNav.style.display = 'flex';
      }
    } catch (_) { /* capability probe is best-effort */ }

    try {
      const authNav = document.getElementById('nav-auth-providers');
      if (authNav) {
        const probe = await fetch(`${API_BASE}/admin/auth-providers`, {
          credentials: 'include',
          headers: { 'Authorization': `Bearer ${token}`, 'Accept': 'application/json' },
        });
        if (probe.ok) {
          authNav.style.display = 'flex';
          const group = document.getElementById('nav-group-admin');
          if (group) group.style.display = 'grid';
        }
      }
    } catch (_) { /* capability probe is best-effort */ }

    try {
      const providerNav = document.getElementById('nav-provider-workspace');
      if (providerNav) {
        const probe = await fetch(`${API_BASE}/provider/workspaces`, {
          credentials: 'include',
          headers: { 'Authorization': `Bearer ${token}`, 'Accept': 'application/json' },
        });
        if (probe.ok) {
          const body = await probe.json();
          if (Array.isArray(body.workspaces) && body.workspaces.length > 0) providerNav.style.display = 'flex';
        }
      }
    } catch (_) { /* provider workspace probe is best-effort */ }
  } else {
    const emailEl = document.getElementById('sidebar-email');
    if (emailEl) emailEl.textContent = gbT('cloud-anon-browse', 'Browse anonymously');
    const avatarEl = document.getElementById('sidebar-avatar');
    if (avatarEl) avatarEl.textContent = '?';
    const logoutBtn = document.getElementById('sidebar-logout');
    if (logoutBtn) logoutBtn.style.display = 'none';
    const signupBtn = document.getElementById('sidebar-signup');
    if (signupBtn) signupBtn.style.display = '';

    const isAccountPage = location.pathname.match(/^\/(dashboard|services|invoices|payment-cards|profile|settings|organizations|machines|print3d|llm|domains|admin)(\/|$)/);
    if (isAccountPage) {
      const main = document.querySelector('.mgmt-main');
      if (main && !main.querySelector('.anon-cta-banner')) {
        const banner = document.createElement('div');
        banner.className = 'anon-cta-banner';
        const loginBase = (window.GB_LOGIN_URL || '').replace(/\/login\/?$/, '').replace(/\/$/, '');
        const authSearch = window.GBCloudHx ? window.GBCloudHx.publicAuthSearch(location.search) : '';
        const signInUrl = window.GBCloudHx ? window.GBCloudHx.sessionSignInUrl() : loginBase + '/login';
        banner.innerHTML = '<div class="anon-cta-content">' +
          '<span>' + escapeHtml(gbT('cloud-anon-banner', 'Browse freely — <strong>create a free account</strong> to manage bots, domains and services.')) + '</span>' +
          '<a href="' + escapeHtml(signInUrl) + '" class="anon-cta-btn">' + escapeHtml(gbT('cloud-signin', 'Sign In')) + '</a>' +
          '<a href="' + loginBase + '/signup' + authSearch + '" class="anon-cta-btn" style="background:var(--accent2, var(--palette-00d4aa));color:var(--palette-052e1c)">' + escapeHtml(gbT('cloud-create-free-account', 'Create Free Account')) + '</a>' +
          '</div>';
        main.insertBefore(banner, main.firstChild);
      }
    }
  }
});


async function loadDashboardOrgs(token) {
  const container = document.getElementById('orgs-list');
  if (!container) return;
  try {
    const res = await fetch(`${API_BASE}/organizations`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) { container.innerHTML = '<p>' + escapeHtml(gbT('cloud-error-load-orgs', 'Failed to load organizations')) + '</p>'; return; }
    const orgs = await res.json();
    renderDashboardOrgs(orgs);
  } catch (err) {
    container.innerHTML = `<p>${escapeHtml(gbT('cloud-error-prefix', 'Error:'))} ${err.message}</p>`;
  }
}

function renderDashboardOrgs(orgs) {
  const container = document.getElementById('orgs-list');
  if (!container || !orgs || orgs.length === 0) {
    if (container) container.innerHTML = '<div class="saas-loading"><p>' + escapeHtml(gbT('cloud-orgs-empty', 'No organizations yet.')) + '</p><button onclick="showNewOrgModal()" class="btn-primary">' + escapeHtml(gbT('cloud-dashboard-create-first-org', 'Create Your First Organization')) + '</button></div>';
    return;
  }
  container.innerHTML = orgs.map(o => `
    <div class="saas-org-card">
      <div class="saas-org-info">
        <h3>${escapeHtml(o.name)}</h3>
        <p>${o.plan} <span class="saas-org-badge ${o.status}">${o.status}</span></p>
        ${o.vps_address ? `<p>VPS: ${o.vps_address}</p>` : ''}
      </div>
      <div class="saas-org-actions">
        <a href="${o.vps_address ? 'https://' + o.vps_address : '#'}" class="btn-secondary" ${o.vps_address ? 'target="_blank" rel="noopener noreferrer"' : 'disabled'}>${escapeHtml(gbT('cloud-open', 'Open'))}</a>
        <button onclick="openBilling('${o.id}')" class="btn-text">${escapeHtml(gbT('cloud-billing', 'Billing'))}</button>
      </div>
    </div>
  `).join('');
}

async function loadDashboardPlans(token) {
  const grid = document.getElementById('plans-grid');
  if (!grid) return;
  try {
    const res = await fetch(`${API_BASE}/plans`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) return;
    const data = await res.json();
    renderDashboardPlans(data.plans);
  } catch (err) {
    console.error('Failed to load plans:', err);
  }
}

function renderDashboardPlans(plans) {
  const grid = document.getElementById('plans-grid');
  if (!grid || !plans) return;
  grid.innerHTML = Object.entries(plans).map(([id, plan]) => {
    const isFree = plan.price.type === 'free';
    const isCustom = plan.price.type === 'custom';
    const monthlyAmount = isFree ? 0 : ((plan.price.amount_cents != null ? plan.price.amount_cents : (plan.price.amount || 0)) / 100);
    const periodLabel = plan.price.period || 'mo';
    return `
    <div class="saas-plan-card">
      <h3>${escapeHtml(plan.name)}</h3>
      <div class="price">${isFree ? gbT('cloud-price-free', 'Free') : isCustom ? gbT('cloud-price-custom', 'Custom') : '$' + monthlyAmount.toFixed(2) + '/' + periodLabel}</div>
      <ul>
        ${(plan.features || []).map(f => `<li>${escapeHtml(f)}</li>`).join('')}
      </ul>
    </div>
  `}).join('');

  const select = document.getElementById('org-plan');
  if (select) {
    select.innerHTML = Object.entries(plans).map(([id, plan]) =>
      `<option value="${id}">${escapeHtml(plan.name)}</option>`
    ).join('');
  }
}

async function createOrgFromDashboard(e) {
  e.preventDefault();
  const token = requireAuth();
  const name = document.getElementById('org-name').value;
  const plan = document.getElementById('org-plan').value;
  const period = document.getElementById('org-period').value;
  const storage = parseFloat(document.getElementById('org-storage').value) || 0;
  try {
    const res = await fetch(`${API_BASE}/organizations`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'Authorization': `Bearer ${token}` },
      body: JSON.stringify({ name, plan, period, storage_gb: storage, ai_addons: [] }),
    });
    if (!res.ok) { const err = await res.json(); await gbAlert(err.detail || gbT('cloud-error-failed', 'Failed')); return; }
    const data = await res.json();
    if (data.checkout_url) window.location.href = data.checkout_url;
    else { hideNewOrgModal(); await loadDashboardOrgs(token); }
  } catch (err) { await gbAlert(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message); }
}

async function openBilling(orgId) {
  const token = requireAuth();
  try {
    const res = await fetch(`${API_BASE}/organizations/${orgId}/billing`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) { await gbAlert(gbT('cloud-error-billing-portal', 'Failed to open billing portal')); return; }
    const data = await res.json();
    if (data.url) window.GBOpen.external(data.url);
  } catch (err) { await gbAlert(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message); }
}

function showNewOrgModal() { const m = document.getElementById('new-org-modal'); if (m) m.style.display = 'flex'; }
function hideNewOrgModal() { const m = document.getElementById('new-org-modal'); if (m) m.style.display = 'none'; }
function doLogout() {
  try {
    localStorage.removeItem('management_token');
    localStorage.removeItem('management_email');
    localStorage.removeItem('management_name');
    localStorage.removeItem('management_is_admin');
    sessionStorage.setItem('gb-signed-out', 'true');
    document.cookie = 'gb-auth=; Path=/; Max-Age=0; SameSite=Lax; Secure';
  } catch (_) {}
  var leave = function () { window.location.href = '/'; };
  try {
    fetch('/api/auth/logout', { method: 'POST', credentials: 'same-origin' })
      .catch(function () {}).then(leave);
  } catch (_) { leave(); }
}
function getToken() { return localStorage.getItem('management_token'); }
function isAuthenticated() {
  return !!getToken() || hasCloudUiSession();
}

function requireAuth() {
  let t = getToken();
  if (!t && hasCloudUiSession()) return 'cookie';
  if (!t) {
    if (location.hostname === 'localhost' || location.hostname === '127.0.0.1') {
      if (sessionStorage.getItem('gb-signed-out') !== 'true') {
        devAutoLogin();
      }
    }
  }
  return t;
}

async function devAutoLogin() {
  if (location.hostname !== 'localhost' && location.hostname !== '127.0.0.1') return;
  try {
    const res = await fetch('/api/cloud/auth/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email: 'admin@localhost', password: 'dev' })
    });
    if (!res.ok) return;
    const data = await res.json();
    if (data.token) {
      localStorage.setItem('management_token', data.token);
      localStorage.setItem('management_email', data.email || 'admin@localhost');
    }
  } catch (_) {   }
}

async function cloudFetch(url, options) {
  options = options || {};
  const attempt = async (allowRetry) => {
    const hadToken = !!getToken();
    let token = getToken();
    if (!token) {
      await devAutoLogin();
      token = getToken();
    }
    const headers = Object.assign({}, options.headers || {});
    if (token) headers['Authorization'] = 'Bearer ' + token;
    const res = await fetch(url, Object.assign({ credentials: 'same-origin' }, options, { headers }));
    if (res.status === 401 && allowRetry) {
      localStorage.removeItem('management_token');
      if (location.hostname === 'localhost' || location.hostname === '127.0.0.1') {
        await devAutoLogin();
        token = getToken();
        if (token) return attempt(false);
      } else if (hadToken) {
        const loginUrl = window.GBCloudHx ? window.GBCloudHx.sessionSignInUrl() : (window.GB_LOGIN_URL || '/login');
        window.location.href = loginUrl;
        return res;
      }
    }
    return res;
  };
  return attempt(true);
}

function openCalculator() {
  var p = window.location.pathname;
  if (p === '/store' || p.indexOf('/store/') === 0) {
    var panel = document.getElementById('calc-panel');
    if (panel) { panel.scrollIntoView({ behavior: 'smooth', block: 'start' }); return; }
  }
  window.location.href = '/store';
}
function calcUpdate() {   }
function submitCalculator() {   }

function showToast(message, type) {
  type = type || 'info';
  let container = document.getElementById('cloud-toast');
  if (!container) {
    container = document.createElement('div');
    container.id = 'cloud-toast';
    document.body.appendChild(container);
  }
  const item = document.createElement('div');
  item.className = 'cloud-toast-item ' + type;
  const icons = {
    success: '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="var(--palette-00d4aa)" stroke-width="2"><path d="M22 11.08V12a10 10 0 11-5.93-9.14"/><polyline points="22 4 12 14.01 9 11.01"/></svg>',
    error:   '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="var(--palette-ff6b6b)" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="15" y1="9" x2="9" y2="15"/><line x1="9" y1="9" x2="15" y2="15"/></svg>',
    info:    '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="var(--palette-6366f1)" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>'
  };
  item.innerHTML = (icons[type] || icons.info) + '<span>' + escapeHtml(message) + '</span>';
  container.appendChild(item);
  setTimeout(() => {
    item.style.opacity = '0';
    item.style.transform = 'translateX(20px)';
    item.style.transition = 'all .3s ease';
    setTimeout(() => item.remove(), 320);
  }, 3500);
}
