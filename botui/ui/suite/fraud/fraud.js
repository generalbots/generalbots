if (window.GBAppLifecycle) GBAppLifecycle.begin("fraud");
(function() {
'use strict';
const API_BASE = '/api/fraud';
const state = { transactions: [], rules: [], blocklist: [], reports: [], events: [] };
const errors = Object.create(null);
const pendingBlocklistRemovals = new Set();
let reportsAvailable = false;
let reportRevision = 0;
let reportBranch = "";
const reportActions = window.GBFraudActions;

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

function dismissFraudDialog(modal) {
  if (!modal || !modal.classList.contains('active')) return;
  modal.classList.remove('active');
  const trigger = modal.returnFocus;
  modal.returnFocus = null;
  if (trigger && trigger.isConnected) trigger.focus();
}

fraudRoot.querySelectorAll('[data-close]').forEach(btn => {
  btn.addEventListener('click', () => {
    const modal = fraudRoot.querySelector(`#${btn.dataset.close}`);
    dismissFraudDialog(modal);
  });
});

fraudRoot.querySelectorAll('.modal-overlay').forEach(overlay => {
  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) dismissFraudDialog(overlay);
  });
  overlay.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.stopPropagation();
      dismissFraudDialog(overlay);
    }
    if (e.key !== 'Tab') return;
    const controls = overlay.querySelectorAll('button:enabled, input:enabled, select:enabled, textarea:enabled');
    const first = controls[0], last = controls[controls.length - 1];
    if (first && e.target === (e.shiftKey ? first : last)) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    }
  });
});

function t(key, fallback) {
  return window.gbT ? window.gbT(key, fallback) : fallback;
}

const states = window.GBFraudStates || null;

/* #3674 — tables share the suite loading/empty/denied contract. */
function tableFailure(container, key, retry, shape) {
  const error = errors[key];
  if (!error || !container) return false;
  if (states) {
    if (error.denied) states.denied(container, retry, shape);
    else states.error(container, retry, shape);
  } else {
    container.innerHTML = '<div class="empty-state" role="alert" aria-live="assertive"><span>' +
      escapeHtml(t('gb-state-error-title', 'Could not load this content')) + '</span></div>';
  }
  return true;
}

function emptyTable(container, key, fallback) {
  if (!container) return;
  if (states) {
    states.empty(container, { titleKey: key, titleFallback: fallback });
    return;
  }
  container.innerHTML = '<div class="empty-state"><span>' + escapeHtml(t(key, fallback)) + '</span></div>';
}

function showLoading(id, shape) {
  if (states) states.loading(document.getElementById(id), shape || 'table');
}

function tableHtml(headers, rows) {
  return '<table><thead><tr>' + headers.map(head => '<th>' + escapeHtml(head) + '</th>').join('') +
    '</tr></thead><tbody>' + rows.join('') + '</tbody></table>';
}

function showToast(message, type = 'success') {
  const toast = fraudRoot.querySelector('#toast');
  if (!toast || !toast.isConnected) return;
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
  if (!container) return;
  if (tableFailure(container, 'transactions', loadTransactions, 'table')) return;
  const activeFilter = document.getElementById('filterStatus');
  if (!data.length) {
    if (activeFilter && activeFilter.value && state.transactions.length) {
      if (states) {
        states.filtered(container, {
          onAction: function () {
            activeFilter.value = '';
            renderTransactions(state.transactions);
          }
        });
      } else {
        emptyTable(container, 'gb-state-filtered-title', 'No matching results');
      }
    } else {
      emptyTable(container, 'fraud-empty-transactions', 'No transactions found');
    }
    return;
  }
  container.innerHTML = tableHtml(
    [t('fraud-col-id', 'ID'), t('fraud-col-value', 'Value'), t('fraud-col-risk', 'Risk'),
      t('fraud-col-status', 'Status'), t('fraud-col-date', 'Date')],
    data.map(row => '<tr>'
      + '<td>' + (row.id || '-') + '</td>'
      + '<td>' + formatCurrency(row.amount || row.valor) + '</td>'
      + '<td><div class="risk-bar"><div class="risk-fill ' + getRiskClass(row.risk_score || row.score || 0) +
        '" style="width:' + (row.risk_score || row.score || 0) + '%"></div></div>' +
        '<span class="risk-text">' + (row.risk_score || row.score || 0) + '</span></td>'
      + '<td>' + getStatusBadge(row.status) + '</td>'
      + '<td>' + formatDateTime(row.timestamp || row.created_at) + '</td>'
      + '</tr>')
  );
}

function renderRules(data) {
  const container = document.getElementById('rulesTableContainer');
  if (!container) return;
  if (tableFailure(container, 'rules', loadRules, 'table')) return;
  if (!data.length) {
    emptyTable(container, 'fraud-empty-rules', 'No rules configured');
    return;
  }
  container.innerHTML = tableHtml(
    [t('fraud-col-name', 'Name'), t('fraud-col-condition', 'Condition'), t('fraud-col-action', 'Action'),
      t('fraud-col-priority', 'Priority'), t('fraud-col-active', 'Active')],
    data.map(rule => '<tr>'
      + '<td>' + (rule.name || rule.nome || '-') + '</td>'
      + '<td><code style="font-size: var(--id-text-xs);background:var(--bg-primary);padding:2px 6px;border-radius: var(--id-radius-sm);">' +
        (rule.condition || rule.condicao || '-') + '</code></td>'
      + '<td>' + (rule.action || rule.acao || '-') + '</td>'
      + '<td>' + (rule.priority || rule.prioridade || '-') + '</td>'
      + '<td><label class="toggle-switch"><input type="checkbox" ' + (rule.enabled !== false ? 'checked' : '') +
        ' data-rule-id="' + rule.id + '" class="rule-toggle"><span class="toggle-slider"></span></label></td>'
      + '</tr>')
  );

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
  if (!container) return;
  if (tableFailure(container, 'blocklist', loadBlocklist, 'table')) return;
  if (!data.length) {
    emptyTable(container, 'fraud-empty-blocklist', 'Blocklist is empty');
    return;
  }
  container.innerHTML = tableHtml(
    [t('fraud-col-type', 'Type'), t('fraud-col-value', 'Value'), t('fraud-col-reason', 'Reason'),
      t('fraud-col-date', 'Date'), t('fraud-col-actions', 'Actions')],
    data.map(item => {
      const blockId = String(item.id);
      const pending = pendingBlocklistRemovals.has(blockId);
      return '<tr data-blocklist-row="' + escapeHtml(blockId) + '">'
        + '<td>' + (item.type || item.tipo || '-') + '</td>'
        + '<td>' + (item.value || item.valor || '-') + '</td>'
        + '<td>' + (item.reason || item.motivo || '-') + '</td>'
        + '<td>' + formatDateTime(item.created_at || item.timestamp) + '</td>'
        + '<td><button class="btn btn-danger btn-sm" data-delete-block="' + escapeHtml(blockId) + '"' +
          (pending ? ' disabled aria-busy="true"' : '') + '>' + escapeHtml(t('fraud-remove', 'Remove')) + '</button></td>'
        + '</tr>';
    })
  );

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
  const container = fraudRoot.querySelector('#reportsContainer');
  if (!container) return;
  const generateButton = fraudRoot.querySelector('#btnGerarRelatorio');
  if (generateButton) {
    generateButton.disabled = !reportsAvailable || !!errors.reports;
    generateButton.setAttribute('aria-disabled', String(generateButton.disabled));
    generateButton.title = reportsAvailable
      ? ''
      : t('fraud-reports-unavailable', 'Report generation is unavailable in this build');
  }
  if (!data.length && tableFailure(container, 'reports', loadReports, 'table')) return;
  if (!reportsAvailable) {
    if (states) {
      states.empty(container, {
        titleKey: 'fraud-reports-unavailable',
        titleFallback: 'Report generation is unavailable in this build'
      });
    } else {
      container.innerHTML = '<div class="empty-state" role="status"><span>' +
        escapeHtml(t('fraud-reports-unavailable', 'Report generation is unavailable in this build')) +
        '</span></div>';
    }
    return;
  }
  if (!data.length) {
    emptyTable(container, 'fraud-empty-reports', 'No reports generated');
    return;
  }
  const staleBanner = errors.reports
    ? '<div class="empty-state" role="status"><span>' +
      escapeHtml(t('fraud-error-refresh-reports', 'Reports could not be refreshed; showing the last loaded report list')) +
      '</span></div>'
    : '';
  container.innerHTML = staleBanner + tableHtml(
    [t('fraud-col-period', 'Period'), t('fraud-col-transactions', 'Transactions'), t('fraud-col-blocked', 'Blocked'),
      t('fraud-col-review', 'Review'), t('fraud-col-false-positive', 'False Positive'), t('fraud-col-actions', 'Actions')],
    data.map(report => '<tr>'
      + '<td>' + escapeHtml(String(report.period ?? report.periodo)) + '</td>'
      + '<td>' + escapeHtml(String(report.total_transactions ?? report.total)) + '</td>'
      + '<td>' + escapeHtml(String(report.blocked ?? report.bloqueadas ?? '—')) + '</td>'
      + '<td>' + escapeHtml(String(report.review ?? report.revisao ?? '—')) + '</td>'
      + '<td>' + escapeHtml(String(report.false_positive_rate ?? report.falso_positivo ?? '—')) + '</td>'
      + '<td><button class="btn btn-secondary btn-sm" data-download-report="' + escapeHtml(String(report.id)) + '">' +
        escapeHtml(t('action-download', 'Download')) + '</button></td>'
      + '</tr>')
  );

  container.querySelectorAll('[data-download-report]').forEach(btn => {
    btn.addEventListener('click', () => {
      if (reportActions && typeof reportActions.downloadReport === 'function') {
        reportActions.downloadReport(btn.dataset.downloadReport, btn);
      }
    });
  });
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
  if (!resp.ok) {
    const error = new Error(`HTTP ${resp.status}`);
    error.status = resp.status;
    throw error;
  }
  const data = await resp.json();
  return Array.isArray(data) ? data : (data.items || data.data || []);
}

async function fetchData(endpoint, stateKey) {
  try {
    state[stateKey] = await requestData(endpoint);
    delete errors[stateKey];
  } catch (err) {
    console.error(`Erro ao carregar ${endpoint}:`, err);
    state[stateKey] = [];
    errors[stateKey] = { status: err.status || 0, denied: err.status === 401 || err.status === 403 };
  }
  return state[stateKey];
}

/* Signals feed the review queue; a silent [] would read as "nothing flagged". */
let eventsError = "";

async function loadEvents() {
  if (window.GBFraudReview && typeof window.GBFraudReview.loading === 'function') {
    window.GBFraudReview.loading();
  }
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
  showLoading('transactionsTableContainer', 'table');
  showLoading('rulesTableContainer', 'table');
  showLoading('blocklistTableContainer', 'table');
  const [transactions, rules, blocklist] = await Promise.all([
    fetchData('transactions', 'transactions'),
    fetchData('rules', 'rules'),
    fetchData('blocklist', 'blocklist')
  ]);
  renderTransactions(transactions);
  renderRules(rules);
  renderBlocklist(blocklist);
  await loadReports();
  updateStats();
  await loadEvents();
}

async function loadTransactions() {
  showLoading('transactionsTableContainer', 'table');
  await fetchData('transactions', 'transactions');
  renderTransactions(state.transactions);
  updateStats();
}

async function loadRules() {
  showLoading('rulesTableContainer', 'table');
  await fetchData('rules', 'rules');
  renderRules(state.rules);
}

async function readReportCatalog() {
  const resp = await fetch(`${API_BASE}/reports`);
  if (!resp.ok) throw Object.assign(new Error("Report catalog unavailable"), { status: resp.status });
  const payload = await resp.json();
  const branch = String(payload?.branch_id || "");
  if (reportBranch && reportBranch !== branch) throw Object.assign(new Error("Report scope changed"), { status: 403 });
  if (payload?.available === false || payload?.error === 'report_generation_unavailable') {
    return { available: false, items: [], branch };
  }
  const items = Array.isArray(payload) ? payload : (payload?.items ?? payload?.data);
  if (payload?.success === false || payload?.error || !Array.isArray(items) ||
      !items.every(reportActions.readableReport)) throw new Error("Invalid report catalog");
  return { available: true, items, branch };
}

async function loadReports() {
  const revision = ++reportRevision;
  const container = fraudRoot.querySelector('#reportsContainer');
  if (!container) return false;
  if (!state.reports.length && states) states.loading(container, 'table');
  try {
    const catalog = await readReportCatalog();
    if (revision !== reportRevision || !container.isConnected) return false;
    reportBranch = catalog.branch;
    reportsAvailable = catalog.available;
    state.reports = catalog.items;
    delete errors.reports;
    renderReports(state.reports);
    return reportsAvailable;
  } catch (err) {
    if (revision !== reportRevision || !container.isConnected) return false;
    errors.reports = { status: err.status || 0, denied: err.status === 401 || err.status === 403 };
    if (errors.reports.denied) state.reports = [];
    renderReports(state.reports);
    return false;
  }
}

async function loadBlocklist({ focusIndex, notifyRefreshFailure = false } = {}) {
  const previous = state.blocklist;
  showLoading('blocklistTableContainer', 'table');
  try {
    state.blocklist = await requestData('blocklist');
    delete errors.blocklist;
  } catch (err) {
    state.blocklist = previous;
    errors.blocklist = { status: err.status || 0, denied: err.status === 401 || err.status === 403 };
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

document.getElementById('filterStatus').addEventListener('change', (e) => {
  const filter = e.target.value;
  const filtered = filter ? state.transactions.filter(t => t.status === filter) : state.transactions;
  renderTransactions(filtered);
});

/* Rule/blocklist/report authoring lives in fraud-actions.js (#3674 split). */
if (window.GBFraudActions && typeof window.GBFraudActions.init === 'function') {
  window.GBFraudActions.init({
    apiBase: API_BASE,
    root: fraudRoot,
    loadReports,
    readReportCatalog,
    reportRevision: () => reportRevision,
    reportBranch: () => reportBranch,
    t: t,
    state: state,
    showToast: showToast,
    requestData: requestData,
    loadRules: loadRules,
    loadBlocklist: loadBlocklist,
    loadAll: loadAll
  });
}

window._fraudApp = {
  state: state,
  errors: errors,
  loadAll: loadAll,
  loadTransactions: loadTransactions,
  loadRules: loadRules,
  loadBlocklist: loadBlocklist,
  loadReports: loadReports,
  loadEvents: loadEvents,
  renderTransactions: renderTransactions,
  renderRules: renderRules,
  renderBlocklist: renderBlocklist,
  renderReports: renderReports,
  updateStats: updateStats
};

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
