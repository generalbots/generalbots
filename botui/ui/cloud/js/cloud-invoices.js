const API_BASE = '/api/cloud';

document.addEventListener('DOMContentLoaded', async () => {
  const token = requireAuth();
  document.getElementById('user-email').textContent = localStorage.getItem('management_email') || '';
  await loadInvoices(token);
});

async function loadInvoices(token) {
  try {
    const res = await fetch(`${API_BASE}/invoices`, {
      headers: { 'Authorization': `Bearer ${token}` },
    });
    if (!res.ok) { showError(gbT('cloud-invoices-load-failed', 'Failed to load invoices')); return; }
    const data = await res.json();
    renderInvoices(data.invoices || []);
  } catch (err) {
    showError(gbT('cloud-error-prefix', 'Error:') + ' ' + err.message);
  }
}

function renderInvoices(invoices) {
  const container = document.getElementById('invoices-list');
  if (invoices.length === 0) {
    container.innerHTML = '<div class="saas-loading">' + escapeHtml(gbT('cloud-invoices-empty', 'No invoices yet.')) + '</div>';
    return;
  }
  container.innerHTML = invoices.map(inv => `
    <div class="invoice-card">
      <div class="invoice-info">
        <h3>${escapeHtml(inv.number || 'Invoice')}</h3>
        <p>${typeof gbFormatDate === 'function' ? gbFormatDate(inv.created_at) : new Intl.DateTimeFormat(undefined, { year: 'numeric', month: '2-digit', day: '2-digit' }).format(new Date(inv.created_at))} · <span class="invoice-status ${inv.status}">${inv.status}</span></p>
      </div>
      <div style="text-align:right">
        <div class="invoice-amount">$${((inv.amount || 0) / 100).toFixed(2)}</div>
        ${inv.status === 'open' || inv.status === 'overdue' ? `<a href="${inv.pay_url || '#'}" class="btn-primary" style="margin-top:0.25rem;font-size:0.75rem;padding:0.25rem 0.75rem">Pay Now</a>` : ''}
      </div>
    </div>
  `).join('');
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
  document.getElementById('invoices-list').innerHTML = '<div class="saas-loading" style="color:var(--id-danger)">' + escapeHtml(msg) + '</div>';
}
