if (window.GBAppLifecycle) GBAppLifecycle.begin("fraud");
(function() {
'use strict';
const API_BASE = '/api/fraud';
const state = { transactions: [], rules: [], blocklist: [], reports: [], events: [] };
const pendingBlocklistRemovals = new Set();

// #3673 — several app windows share one document. Resolve the window that
// owns an element so tab and modal work never reaches into a sibling window.
function appScope(el) {
  return (el && el.closest &&
    (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
}

const fraudRoot = appScope(document.currentScript);

fraudRoot.querySelectorAll('.tab').forEach(tab => {
  tab.addEventListener('click', () => {
    fraudRoot.querySelectorAll('.tab').forEach(t => t.classList.remove('active'));
    fraudRoot.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
    tab.classList.add('active');
    const panel = fraudRoot.querySelector(`#panel-${tab.dataset.tab}`);
    if (panel) panel.classList.add('active');
  });
});

fraudRoot.querySelectorAll('[data-close]').forEach(btn => {
  btn.addEventListener('click', () => {
    const modal = fraudRoot.querySelector(`#${btn.dataset.close}`);
    if (modal) modal.classList.remove('active');
  });
});

fraudRoot.querySelectorAll('.modal-overlay').forEach(overlay => {
  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) overlay.classList.remove('active');
  });
});

function t(key, fallback) {
  return window.gbT ? window.gbT(key, fallback) : fallback;
}

function showToast(message, type = 'success') {
  const toast = document.getElementById('toast');
  toast.textContent = message;
  toast.className = `toast ${type} show`;
  setTimeout(() => toast.classList.remove('show'), 3000);
}

function formatCurrency(value) {
  return gbFormatCurrency(value, 'BRL', 'pt-BR');
}

function formatDateTime(dateStr) {
  if (!dateStr) return '-';
  return gbFormatDateTime(new Date(dateStr), { locale: 'pt-BR' });
}

function getRiskClass(score) {
  if (score >= 70) return 'high';
  if (score >= 40) return 'medium';
  return 'low';
}

function getStatusBadge(status) {
  const map = { approved: 'approved', aprovado: 'approved', review: 'review', revisao: 'review', blocked: 'blocked', bloqueado: 'blocked' };
  const cls = map[status] || 'review';
  const label = { approved: t('fraud-status-approved', 'Approved'), review: t('fraud-status-review', 'Review'), blocked: t('fraud-status-blocked', 'Blocked') };
  return `<span class="status-badge ${cls}">${label[status] || status}</span>`;
}

function renderTransactions(data) {
  const container = document.getElementById('transactionsTableContainer');
  if (!data.length) {
    container.innerHTML = '<div class="empty-state"><span>' + escapeHtml(t('fraud-empty-transactions', 'No transactions found')) + '</span></div>';
    return;
  }
  container.innerHTML = `
    <table>
      <thead>
        <tr>
          <th>${escapeHtml(t('fraud-col-id','ID'))}</th>
          <th>${escapeHtml(t('fraud-col-value','Value'))}</th>
          <th>${escapeHtml(t('fraud-col-risk','Risk'))}</th>
          <th>${escapeHtml(t('fraud-col-status','Status'))}</th>
          <th>${escapeHtml(t('fraud-col-date','Date'))}</th>
        </tr>
      </thead>
      <tbody>
        ${data.map(t => `
          <tr>
            <td>${t.id || '-'}</td>
            <td>${formatCurrency(t.amount || t.valor)}</td>
            <td>
              <div class="risk-bar">
                <div class="risk-fill ${getRiskClass(t.risk_score || t.score || 0)}" style="width:${t.risk_score || t.score || 0}%"></div>
              </div>
              <span class="risk-text">${t.risk_score || t.score || 0}</span>
            </td>
            <td>${getStatusBadge(t.status)}</td>
            <td>${formatDateTime(t.timestamp || t.created_at)}</td>
          </tr>
        `).join('')}
      </tbody>
    </table>
  `;
}

function renderRules(data) {
  const container = document.getElementById('rulesTableContainer');
  if (!data.length) {
    container.innerHTML = '<div class="empty-state"><span>' + escapeHtml(t('fraud-empty-rules', 'No rules configured')) + '</span></div>';
    return;
  }
  container.innerHTML = `
    <table>
      <thead>
        <tr>
          <th>${escapeHtml(t('fraud-col-name','Name'))}</th>
          <th>${escapeHtml(t('fraud-col-condition','Condition'))}</th>
          <th>${escapeHtml(t('fraud-col-action','Action'))}</th>
          <th>${escapeHtml(t('fraud-col-priority','Priority'))}</th>
          <th>${escapeHtml(t('fraud-col-active','Active'))}</th>
        </tr>
      </thead>
      <tbody>
        ${data.map(r => `
          <tr>
            <td>${r.name || r.nome || '-'}</td>
            <td><code style="font-size: var(--id-text-xs);background:var(--bg-primary);padding:2px 6px;border-radius: var(--id-radius-sm);">${r.condition || r.condicao || '-'}</code></td>
            <td>${r.action || r.acao || '-'}</td>
            <td>${r.priority || r.prioridade || '-'}</td>
            <td>
              <label class="toggle-switch">
                <input type="checkbox" ${r.enabled !== false ? 'checked' : ''} data-rule-id="${r.id}" class="rule-toggle">
                <span class="toggle-slider"></span>
              </label>
            </td>
          </tr>
        `).join('')}
      </tbody>
    </table>
  `;

  container.querySelectorAll('.rule-toggle').forEach(toggle => {
    toggle.addEventListener('change', async (e) => {
      const ruleId = e.target.dataset.ruleId;
      try {
        // The registered endpoint is PUT /api/fraud/rules/{id}; it flips the
        // stored flag, so the list is reloaded to show the persisted state.
        const resp = await fetch(`${API_BASE}/rules/${ruleId}`, { method: 'PUT' });
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        loadRules();
      } catch (err) {
        showToast(t('fraud-error-update-rule', 'Error updating rule'), 'error');
        loadRules();
      }
    });
  });
}

function renderBlocklist(data) {
  const container = document.getElementById('blocklistTableContainer');
  if (!data.length) {
    container.innerHTML = '<div class="empty-state" tabindex="-1"><span>' + escapeHtml(t('fraud-empty-blocklist', 'Blocklist is empty')) + '</span></div>';
    return;
  }
  container.innerHTML = `
    <table>
      <thead>
        <tr>
          <th>${escapeHtml(t('fraud-col-type','Type'))}</th>
          <th>${escapeHtml(t('fraud-col-value','Value'))}</th>
          <th>${escapeHtml(t('fraud-col-reason','Reason'))}</th>
          <th>${escapeHtml(t('fraud-col-date','Date'))}</th>
          <th>${escapeHtml(t('fraud-col-actions','Actions'))}</th>
        </tr>
      </thead>
      <tbody>
        ${data.map(b => {
          const blockId = String(b.id);
          const pending = pendingBlocklistRemovals.has(blockId);
          return `
          <tr data-blocklist-row="${escapeHtml(blockId)}">
            <td>${b.type || b.tipo || '-'}</td>
            <td>${b.value || b.valor || '-'}</td>
            <td>${b.reason || b.motivo || '-'}</td>
            <td>${formatDateTime(b.created_at || b.timestamp)}</td>
            <td>
              <button class="btn btn-danger btn-sm" data-delete-block="${escapeHtml(blockId)}"${pending ? ' disabled aria-busy="true"' : ''}>${escapeHtml(t('fraud-remove','Remove'))}</button>
            </td>
          </tr>
        `;
        }).join('')}
      </tbody>
    </table>
  `;

  container.querySelectorAll('[data-delete-block]').forEach(btn => {
    btn.addEventListener('click', async () => {
      const blockId = btn.dataset.deleteBlock;
      if (pendingBlocklistRemovals.has(blockId)) return;
      const originalIndex = state.blocklist.findIndex(item => String(item.id) === blockId);
      pendingBlocklistRemovals.add(blockId);
      renderBlocklist(state.blocklist);
      try {
        const response = await fetch(API_BASE + '/blocklist/' + blockId, { method: 'DELETE' });
        if (!response.ok) throw new Error('HTTP ' + response.status);
        state.blocklist = state.blocklist.filter(item => String(item.id) !== blockId);
        showToast(t('fraud-item-removed', 'Item removed from list'));
        await loadBlocklist({ focusIndex: originalIndex, notifyRefreshFailure: true });
      } catch (err) {
        showToast(t('fraud-error-remove-item', 'Error removing item'), 'error');
        renderBlocklist(state.blocklist);
        focusBlocklistAction(blockId, originalIndex);
      } finally {
        pendingBlocklistRemovals.delete(blockId);
      }
    });
  });
}

function focusBlocklistAction(blockId, index) {
  const container = document.getElementById('blocklistTableContainer');
  if (!container) return;
  const buttons = Array.from(container.querySelectorAll('[data-delete-block]'));
  const target = buttons.find(button => button.dataset.deleteBlock === String(blockId)) ||
    (Number.isInteger(index) ? buttons[index] : null) ||
    container.querySelector('.empty-state');
  if (target) target.focus();
}

function renderReports(data) {
  const container = document.getElementById('reportsContainer');
  if (!data.length) {
    container.innerHTML = '<div class="empty-state"><span>' + escapeHtml(t('fraud-empty-reports', 'No reports generated')) + '</span></div>';
    return;
  }
  container.innerHTML = `
    <table>
      <thead>
        <tr>
          <th>${escapeHtml(t('fraud-col-period','Period'))}</th>
          <th>${escapeHtml(t('fraud-col-transactions','Transactions'))}</th>
          <th>${escapeHtml(t('fraud-col-blocked','Blocked'))}</th>
          <th>${escapeHtml(t('fraud-col-review','Review'))}</th>
          <th>${escapeHtml(t('fraud-col-false-positive','False Positive'))}</th>
          <th>${escapeHtml(t('fraud-col-actions','Actions'))}</th>
        </tr>
      </thead>
      <tbody>
        ${data.map(r => `
          <tr>
            <td>${r.period || r.periodo || '-'}</td>
            <td>${r.total_transactions || r.total || 0}</td>
            <td>${r.blocked || r.bloqueadas || 0}</td>
            <td>${r.review || r.revisao || 0}</td>
            <td>${r.false_positive_rate || r.falso_positivo || '0%'}</td>
            <td>
              <button class="btn btn-secondary btn-sm" data-download-report="${r.id}">${escapeHtml(t('action-download','Download'))}</button>
            </td>
          </tr>
        `).join('')}
      </tbody>
    </table>
  `;

  container.querySelectorAll('[data-download-report]').forEach(btn => {
    btn.addEventListener('click', async () => {
      const reportId = btn.dataset.downloadReport;
      try {
        // Only the report catalogue route is registered; render the CSV from
        // its rows instead of calling a non-existent /download path.
        const resp = await fetch(`${API_BASE}/reports`);
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
        const payload = await resp.json();
        const rows = Array.isArray(payload) ? payload : (payload.items || []);
        const report = rows.find((row) => String(row.id) === String(reportId)) || rows[0];
        if (!report) {
          showToast(t('fraud-no-report-data', 'No report data available'), 'error');
          return;
        }
        const headers = Object.keys(report);
        const lines = [headers.join(',')].concat(
          headers.map((key) => csvCell(report[key])).join(',')
        );
        const blob = new Blob([lines.join('\n')], { type: 'text/csv;charset=utf-8' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = `fraud_report_${reportId}.csv`;
        a.click();
        URL.revokeObjectURL(url);
      } catch (err) {
        showToast(t('fraud-error-download-report', 'Error downloading report'), 'error');
      }
    });
  });
}

function csvCell(value) {
  const text = value == null ? '' : String(value);
  return '"' + text.replace(/"/g, '""') + '"';
}

function updateStats() {
  const blocked = state.transactions.filter(t => t.status === 'blocked' || t.status === 'bloqueado').length;
  const review = state.transactions.filter(t => t.status === 'review' || t.status === 'revisao').length;
  const total = state.transactions.length;
  const falsePositives = state.transactions.filter(t => t.false_positive || t.falso_positivo).length;
  const fpRate = total > 0 ? ((falsePositives / total) * 100).toFixed(1) : '0';

  document.getElementById('statBlocked').textContent = blocked;
  document.getElementById('statReview').textContent = review;
  document.getElementById('statFalsePositive').textContent = `${fpRate}%`;
  document.getElementById('statAnalyzed').textContent = total;
}

async function requestData(endpoint) {
  const resp = await fetch(`${API_BASE}/${endpoint}`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
  const data = await resp.json();
  return Array.isArray(data) ? data : (data.items || data.data || []);
}

async function fetchData(endpoint, stateKey) {
  try {
    state[stateKey] = await requestData(endpoint);
  } catch (err) {
    console.error(`Erro ao carregar ${endpoint}:`, err);
    state[stateKey] = [];
  }
  return state[stateKey];
}

/* Signals feed the review queue; a silent [] would read as "nothing flagged". */
let eventsError = "";

async function loadEvents() {
  try {
    state.events = await requestData('events');
    eventsError = "";
  } catch (err) {
    console.error('Erro ao carregar events:', err);
    eventsError = t('fraud-queue-error', 'Signals are unavailable. Flagged transactions could not be loaded.');
    showToast(eventsError, 'error');
  }
  if (window.GBFraudReview && window.GBFraudReview.reload) window.GBFraudReview.reload(state.events, { error: eventsError, retry: loadEvents });
}

async function loadAll() {
  const [transactions, rules, blocklist, reports] = await Promise.all([
    fetchData('transactions', 'transactions'),
    fetchData('rules', 'rules'),
    fetchData('blocklist', 'blocklist'),
    fetchData('reports', 'reports')
  ]);
  renderTransactions(transactions);
  renderRules(rules);
  renderBlocklist(blocklist);
  renderReports(reports);
  updateStats();
  await loadEvents();
}

async function loadRules() {
  await fetchData('rules', 'rules');
  renderRules(state.rules);
}

async function loadBlocklist({ focusIndex, notifyRefreshFailure = false } = {}) {
  const previous = state.blocklist;
  try {
    state.blocklist = await requestData('blocklist');
  } catch (err) {
    state.blocklist = previous;
    renderBlocklist(state.blocklist);
    if (notifyRefreshFailure) {
      showToast(t('fraud-error-refresh-blocklist', 'Item removed, but the blocklist could not be refreshed'), 'error');
    }
    return false;
  }
  renderBlocklist(state.blocklist);
  focusBlocklistAction(null, focusIndex);
  return true;
}

async function saveRule() {
  const payload = {
    name: document.getElementById('ruleName').value,
    condition: document.getElementById('ruleCondition').value,
    action: document.getElementById('ruleAction').value,
    priority: document.getElementById('rulePriority').value,
    enabled: true
  };

  if (!payload.name || !payload.condition) {
    showToast(t('fraud-name-condition-required', 'Name and condition are required'), 'error');
    return;
  }

  try {
    const resp = await fetch(`${API_BASE}/rules`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    showToast(t('fraud-rule-saved', 'Rule saved successfully'));
    document.getElementById('ruleModal').classList.remove('active');
    document.getElementById('ruleName').value = '';
    document.getElementById('ruleCondition').value = '';
    loadRules();
  } catch (err) {
    showToast(t('fraud-error-save-rule', 'Error saving rule') + ': ' + err.message, 'error');
  }
}

async function saveBlocklist() {
  const payload = {
    type: document.getElementById('blocklistType').value,
    value: document.getElementById('blocklistValue').value,
    reason: document.getElementById('blocklistReason').value
  };

  if (!payload.value) {
    showToast(t('fraud-value-required', 'Value is required'), 'error');
    return;
  }

  try {
    const resp = await fetch(`${API_BASE}/blocklist`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    showToast(t('fraud-item-added-blocklist', 'Item added to blocklist'));
    document.getElementById('blocklistModal').classList.remove('active');
    document.getElementById('blocklistValue').value = '';
    document.getElementById('blocklistReason').value = '';
    loadBlocklist();
  } catch (err) {
    showToast(t('fraud-error-add-item', 'Error adding item') + ': ' + err.message, 'error');
  }
}

async function gerarRelatorio() {
  try {
    const resp = await fetch(`${API_BASE}/reports`, { method: 'POST' });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    showToast(t('fraud-report-generated', 'Report generated successfully'));
    loadAll();
  } catch (err) {
    showToast(t('fraud-error-generate-report', 'Error generating report') + ': ' + err.message, 'error');
  }
}

document.getElementById('filterStatus').addEventListener('change', (e) => {
  const filter = e.target.value;
  const filtered = filter ? state.transactions.filter(t => t.status === filter) : state.transactions;
  renderTransactions(filtered);
});

document.getElementById('btnAddRule').addEventListener('click', () => {
  document.getElementById('ruleModalTitle').textContent = t('fraud-new-rule', 'New Rule');
  document.getElementById('ruleModal').classList.add('active');
});

document.getElementById('btnAddRule2').addEventListener('click', () => {
  document.getElementById('ruleModalTitle').textContent = t('fraud-new-rule', 'New Rule');
  document.getElementById('ruleModal').classList.add('active');
});

document.getElementById('btnAddBlocklist').addEventListener('click', () => {
  document.getElementById('blocklistModal').classList.add('active');
});

document.getElementById('btnSaveRule').addEventListener('click', saveRule);
document.getElementById('btnSaveBlocklist').addEventListener('click', saveBlocklist);
document.getElementById('btnGerarRelatorio').addEventListener('click', gerarRelatorio);

loadAll();

var fraudAssistantHost = document.getElementById('fraudAssistant');
if (window.GBFraudReview && typeof window.GBFraudReview.mount === 'function') {
  window.GBFraudReview.mount(fraudAssistantHost);
}
if (window.GBEntityChat && fraudAssistantHost) {
  window.__fraudAssistant = window.GBEntityChat.attach(fraudAssistantHost, {
    entity: { type: 'app', id: 'fraud', name: t('fraud-workflow-stage', 'Review stage') },
    context: t('fraud-review-state-pending', 'Pending review'),
    question: t('fraud-assistant-question', 'Explain the review procedure for this stage')
  });
}
})();
