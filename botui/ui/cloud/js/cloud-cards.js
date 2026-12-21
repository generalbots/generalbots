const API_BASE = '/api/cloud';

document.addEventListener('DOMContentLoaded', async () => {
  const token = requireAuth();
  document.getElementById('user-email').textContent = localStorage.getItem('management_email') || '';
  await loadCards(token);
});

async function loadCards(token) {
  try {
    const res = await fetch(`${API_BASE}/payment-cards`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) { showError(gbT('cloud-cards-load-failed', 'Failed to load cards')); return; }
    const data = await res.json();
    renderCards(data.cards || []);
  } catch (err) {
    showError(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message);
  }
}

function renderCards(cards) {
  const container = document.getElementById('cards-list');
  if (cards.length === 0) {
    container.innerHTML = '<div class="saas-loading">' + escapeHtml(gbT('cloud-cards-empty', 'No payment cards saved.')) + ' <a href="#" onclick="openBillingPortal()">' + escapeHtml(gbT('cloud-cards-add-stripe', 'Add one in Stripe')) + '</a>.</div>';
    return;
  }
  container.innerHTML = cards.map(card => `
    <div class="card-item">
      <div class="card-info">
        <div class="card-brand">${card.brand === 'visa' ? '💳' : card.brand === 'mastercard' ? '💳' : '💳'}</div>
        <div class="card-details">
          <h4>${escapeHtml(card.brand || 'Card')} ···· ${escapeHtml(card.last4 || '')}</h4>
          <p>Expires ${card.exp_month}/${card.exp_year}${card.is_default ? ' · <span class="card-default">Default</span>' : ''}</p>
        </div>
      </div>
    </div>
  `).join('');
}

async function openBillingPortal() {
  const token = requireAuth();
  try {
    const res = await fetch(`${API_BASE}/billing-portal`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) { await gbAlert(gbT('cloud-cards-portal-failed', 'Failed to open billing portal')); return; }
    const data = await res.json();
    if (data.url) window.GBOpen.external(data.url);
  } catch (err) {
    await gbAlert(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message);
  }
}

function hasCloudUiSession() {
  try { return /(?:^|;\s*)gb-auth=1(?:;|$)/.test(document.cookie || ''); } catch (_) { return false; }
}
function requireAuth() {
  const token = localStorage.getItem('management_token');
  if (token) return token;
  if (hasCloudUiSession()) return 'cookie';
  window.location.href = (window.GB_LOGIN_URL || '/login');
  return null;
}

function doLogout() {
  localStorage.removeItem('management_token');
  localStorage.removeItem('management_email');
  window.location.href = '/';
}

function escapeHtml(value) {
  if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
  return String(value == null ? '' : value)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function showError(msg) {
  document.getElementById('cards-list').innerHTML = '<div class="saas-loading" style="color:var(--id-danger)">' + escapeHtml(msg) + '</div>';
}
