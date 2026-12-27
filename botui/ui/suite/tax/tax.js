(function() {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("tax");
const API_BASE = '/api/tax';
const state = {
  nfe: [], nfse: [], cte: [],
  drafts: {}
};

// #3673 — several app windows share one document. Resolve the window that
// owns an element so tab and modal work never reaches into a sibling window.
function appScope(el) {
  return (el && el.closest &&
    (el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
}

const taxScope = appScope(document.currentScript);
const taxRoot = taxScope.querySelector('[data-gb-app="tax"]') || taxScope;

/* Standalone tax.html does not load gb-datetime/gb-shared. Keep formatting
   usable there while still using the shared helpers whenever the shell
   provides them. */
function safeFormatDate(value, opts) {
  const options = Object.assign({}, opts || {});
  const locale = options.locale || 'pt-BR';
  delete options.locale;
  try {
    if (typeof window.gbFormatDate === 'function') return window.gbFormatDate(value, opts);
    return new Intl.DateTimeFormat(locale, options).format(value instanceof Date ? value : new Date(value));
  } catch (error) {
    return value instanceof Date ? value.toLocaleDateString(locale) : String(value == null ? '' : value);
  }
}

function safeFormatDateTime(value, opts) {
  const options = Object.assign({}, opts || {});
  const locale = options.locale || 'pt-BR';
  delete options.locale;
  const date = value instanceof Date ? value : new Date(value);
  if (isNaN(date.getTime())) return '';
  try {
    if (typeof window.gbFormatDateTime === 'function') return window.gbFormatDateTime(date, opts);
    return new Intl.DateTimeFormat(locale, Object.keys(options).length ? options : { dateStyle: 'short', timeStyle: 'short' }).format(date);
  } catch (error) {
    return date.toLocaleString(locale);
  }
}

function safeFormatCurrency(value, currency, locale) {
  const amount = Number(value);
  try {
    if (typeof window.gbFormatCurrency === 'function') return window.gbFormatCurrency(amount, currency, locale);
    return new Intl.NumberFormat(locale || 'pt-BR', { style: 'currency', currency: currency || 'BRL' }).format(Number.isFinite(amount) ? amount : 0);
  } catch (error) {
    return String(amount);
  }
}

const currentDate = taxRoot.querySelector('#currentDate');
if (currentDate) {
  currentDate.textContent = safeFormatDate(new Date(), { locale: 'pt-BR',
    weekday: 'long', year: 'numeric', month: 'long', day: 'numeric'
  });
}

function activateTab(name, origin) {
  const root = origin ? appScope(origin) : taxRoot;
  const tab = root.querySelector(`.tab[data-tab="${name}"]`);
  if (!tab) return false;
  const previousPanel = root.querySelector('.tab-panel.active');
  const previous = previousPanel ? previousPanel.id.replace('panel-', '') : null;
  if (previous && window.GBTaxValidation) {
    state.drafts[previous] = window.GBTaxValidation.snapshot(previous);
  }
  root.querySelectorAll('.tab').forEach(t => t.classList.remove('active'));
  root.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
  tab.classList.add('active');
  if (TaxValidation?.syncTabs) TaxValidation.syncTabs(tab);
  const panel = root.querySelector(`#panel-${name}`);
  if (panel) panel.classList.add('active');
  if (window.GBTaxValidation) {
    if (state.drafts[name]) window.GBTaxValidation.restore(name, state.drafts[name]);
    window.GBTaxValidation.activate(name);
    window.GBTaxValidation.clearErrors();
  }
  return true;
}

function tabFromDeepLink() {
  const p = window.__gbAppParams__ || {};
  const raw = String(p.tab || p.view || p.filter || p.document || '').toLowerCase();
  if (!raw) return null;
  const key = raw.replace(/[\s_]+/g, '-');
  if (/nfse|nfs-e|servi/.test(key)) return 'nfse';
  if (/cte|ct-e|conhecimento|transporte/.test(key)) return 'cte';
  if (/sped/.test(key)) return 'sped';
  if (/nfe|nf-e|eletr/.test(key)) return 'nfe';
  return null;
}

taxRoot.querySelectorAll('.tabs .tab').forEach(tab => {
  tab.addEventListener('click', () => activateTab(tab.dataset.tab, tab));
  if (window.GBTaxValidation) tab.addEventListener('keydown', window.GBTaxValidation.navigateTabs);
});

window.GBTaxActivateTab = activateTab;

function t(key, fallback, params) {
  return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

var TaxValidation = window.GBTaxValidation || {};

// The shared validation module owns the messages, but tax.js is also loaded on
// its own by the offline checks. Fall back to the same catalog keys instead of
// calling a member that may not be there.
function spedFallback(name, key, fallback, status) {
  if (typeof TaxValidation[name] === 'function') {
    return status === undefined ? TaxValidation[name]() : TaxValidation[name](status);
  }
  return t(key, fallback, status === undefined ? undefined : { status: String(status) });
}

function spedUnavailableReason() {
  return spedFallback('spedUnavailableReason', 'tax-sped-readonly-reason',
    'This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file.');
}

function spedNoPeriods() {
  return spedFallback('spedNoPeriods', 'tax-sped-no-periods',
    'No SPED period recorded — this server cannot generate the file.');
}

function spedRequestError(status) {
  const denied = status === 401 || status === 403;
  return spedFallback('spedRequestError',
    denied ? 'tax-sped-auth-error' : 'tax-sped-endpoint-error',
    denied ? 'SPED records unavailable: sign in with permission to read tax data (HTTP {status}).'
      : 'SPED records unavailable: the server has no working SPED list route (HTTP {status}).',
    status);
}

// The server exposes exactly one SPED route: `GET /api/tax/sped` lists the
// recorded periods. There is no generation route and no file to download, so
// both actions stay disabled instead of promising a save that cannot happen.
var SPED_SUPPORT = { generate: false, download: false, listRoute: '/api/tax/sped' };

// #3668 — the fixed legacy toast node and its 3s timer are gone; tax shares
// GBToasts, which dedupes identical messages and keeps errors persistent.
function showToast(message, type = 'success') {
  const kind = type === 'danger' ? 'error' : type;
  if (window.GBToasts && typeof window.GBToasts.show === 'function') {
    window.GBToasts.show(t('app-tax-name', 'Tax'), String(message), kind);
    return;
  }
  if (window.console && typeof window.console.error === 'function') {
    window.console.error('tax.showToast: GBToasts is unavailable', message);
  }
}

function formatCurrency(value) { return safeFormatCurrency(Number(value), 'BRL', 'pt-BR'); }

function formatDateTime(dateStr) {
  if (!dateStr) return '-';
  return safeFormatDateTime(new Date(dateStr), { locale: 'pt-BR' });
}

function getStatusBadge(status) {
  const map = {
    authorized: 'autorizada', autorizada: 'autorizada', autorizado: 'autorizada',
    pending: 'pendente', pendente: 'pendente', aguardando: 'pendente',
    rejected: 'rejeitada', rejeitada: 'rejeitada', refused: 'rejeitada',
    denied: 'rejeitada', cancelled: 'rejeitada', canceled: 'rejeitada', erro: 'rejeitada',
    enviada: 'enviada', processando: 'enviada', processing: 'enviada'
  };
  const cls = map[String(status || '').toLowerCase()] || 'pendente';
  return `<span class="badge ${cls}">${escapeHtml(String(status || 'pending'))}</span>`;
}

function renderTable(containerId, emptyKey, emptyFallback, icon, columns, rows) {
  const container = taxRoot.querySelector("#" + containerId);
  if (!rows.length) {
    container.innerHTML = '<div class="empty-state"><span class="icon" aria-hidden="true">' +
      (window.GBIcons ? window.GBIcons.html(icon, 16) : '') + '</span><span>' +
      escapeHtml(t(emptyKey, emptyFallback)) + '</span></div>';
    return;
  }
  container.innerHTML = '<table><thead><tr>' + columns.map(c => `<th scope="col">${escapeHtml(c)}</th>`).join('') +
    '</tr></thead><tbody>' + rows.map(cells => '<tr>' + cells.map(cell => `<td>${cell}</td>`).join('') +
      '</tr>').join('') + '</tbody></table>';
}

function escapeHtml(value) {
  const span = document.createElement('span');
  span.textContent = value == null || value === '' ? '-' : String(value);
  return span.innerHTML;
}

function documentCells(fields, amount, status) {
  return [...fields.map(escapeHtml), escapeHtml(amount == null || amount === '' ? '-' : formatCurrency(amount)), getStatusBadge(status)];
}

function renderNfeTable(data) {
  renderTable('nfeTableContainer', 'tax-empty-nfe', 'No NF-e found', 'file',
    [t('billing-col-number', 'Número'), t('tax-recipient-label', 'Destinatário'), t('label-date', 'Data'), t('tax-value-label', 'Valor'), t('label-status', 'Status')],
    data.map(n => documentCells([n.number || n.numero, n.recipient_cnpj || n.destinatario,
      formatDateTime(n.created_at || n.data_emissao)], n.total ?? n.valor, n.status)));
}

function renderNfseTable(data) {
  const customer = data.some(n => n.tomador);
  renderTable('nfseTableContainer', 'tax-empty-nfse', 'No NFS-e found', 'clipboard',
    [t('billing-col-number', 'Número'), t('integrations-source-col-provider', 'Prestador') + ' · CNPJ',
      ...(customer ? [t('xrm-col-customer', 'Tomador')] : []), t('label-description', 'Descrição'),
      t('tax-value-label', 'Valor'), t('label-status', 'Status')],
    data.map(n => documentCells([n.number || n.numero, n.provider_cnpj, ...(customer ? [n.tomador] : []),
      n.descricao || n.service_code], n.total ?? n.valor, n.status)));
}

function renderCteTable(data) {
  const route = data.some(c => c.cidade_origem || c.cidade_destino);
  renderTable('cteTableContainer', 'tax-empty-cte', 'No CT-e found', 'truck',
    [t('billing-col-number', 'Número'), t('tax-sender-label', 'Remetente'), t('tax-recipient-label', 'Destinatário'),
      ...(route ? [t('tax-origin-city-label', 'Origem'), t('tax-destination-city-label', 'Destino')] : []),
      t('tax-mode-label', 'Modalidade'), t('tax-value-label', 'Valor'), t('label-status', 'Status')],
    data.map(c => documentCells([c.number || c.numero, c.sender_cnpj || c.remetente,
      c.recipient_cnpj || c.destinatario, ...(route ? [c.cidade_origem, c.cidade_destino] : []),
      c.modality || c.modalidade], c.total ?? c.valor_frete, c.status)));
}

function updateStats(nfeAvailable, nfseAvailable, cteAvailable) {
  const today = new Date().toDateString();
  const status = row => String(row.status || '').trim().toLowerCase();
  const nfeHoje = state.nfe.filter(n => {
    const issued = n.authorized_at || n.data_emissao;
    if (!issued || (n.status && !['authorized', 'autorizada', 'autorizado'].includes(status(n)))) return false;
    return new Date(issued).toDateString() === today;
  }).length;
  const valorTotal = state.nfe.reduce((sum, n) => sum + Number(n.total ?? n.valor ?? NaN), 0);
  const nfsePendentes = state.nfse.filter(n => ['pending', 'pendente', 'aguardando', 'processing', 'processando'].includes(status(n))).length;
  const erros = [...state.nfe, ...state.nfse, ...state.cte].filter(n =>
    ['rejected', 'rejeitada', 'refused', 'denied', 'error', 'erro'].includes(status(n))).length;
  const unavailable = t('status-unavailable', 'Unavailable');
  taxRoot.querySelector('#statNfeHoje').textContent = nfeAvailable ? nfeHoje : unavailable;
  taxRoot.querySelector('#statValorTotal').textContent = nfeAvailable && Number.isFinite(valorTotal) ? formatCurrency(valorTotal) : unavailable;
  taxRoot.querySelector('#statNfsePendentes').textContent = nfseAvailable ? nfsePendentes : unavailable;
  taxRoot.querySelector('#statErros').textContent = nfeAvailable && nfseAvailable && cteAvailable ? erros : unavailable;
}

async function fetchData(endpoint) {
  try {
    const resp = await fetch(`${API_BASE}/${endpoint}`, { cache: "no-store" });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    const rows = Array.isArray(data) ? data : data && (data.items || data.data);
    return Array.isArray(rows) && rows.every(row => row && typeof row === 'object' && !Array.isArray(row))
      ? rows : null;
  } catch (err) {
    console.error(`Erro ao carregar ${endpoint}:`, err);
    return null;
  }
}

let invoiceLoad = 0;
async function loadAll() {
  const request = ++invoiceLoad;
  const [nfe, nfse, cte] = await Promise.all([
    fetchData('nfe'),
    fetchData('nfse'),
    fetchData('cte')
  ]);
  if (request !== invoiceLoad) return;
  for (const [key, rows, render] of [
    ['nfe', nfe, renderNfeTable], ['nfse', nfse, renderNfseTable], ['cte', cte, renderCteTable]
  ]) {
    if (rows !== null) {
      state[key] = rows;
      render(rows);
      continue;
    }
    state[key] = [];
    const container = taxRoot.querySelector('#' + key + 'TableContainer');
    if (!container) continue;
    const notice = document.createElement('p');
    notice.setAttribute('role', 'status');
    notice.setAttribute('aria-live', 'polite');
    notice.textContent = t('app-service-unavailable', 'Service unavailable');
    const retry = document.createElement('button');
    retry.type = 'button';
    retry.className = 'btn btn-secondary';
    retry.textContent = t('action-retry', 'Retry');
    retry.addEventListener('click', loadAll, { once: true });
    container.replaceChildren(notice, retry);
  }
  updateStats(nfe !== null, nfse !== null, cte !== null);
}

function setSpedStatus(node, text, state) {
  if (!node) return;
  node.textContent = text;
  node.dataset.gbSpedState = state;
}

function setSpedRetry(visible) {
  const retry = document.getElementById('btnRetrySped');
  if (retry) retry.hidden = !visible;
}

async function loadSpedStatus() {
  const contribStatus = document.getElementById('spedContribStatus');
  const fiscalStatus = document.getElementById('spedFiscalStatus');
  setSpedRetry(false);
  setSpedStatus(contribStatus, spedUnavailableReason(), 'readonly');
  setSpedStatus(fiscalStatus, spedUnavailableReason(), 'readonly');
  try {
    const resp = await fetch(`${API_BASE}/sped`);
    if (!resp.ok) throw Object.assign(new Error(`HTTP ${resp.status}`), { status: resp.status });
    const data = await resp.json();
    const rows = Array.isArray(data) ? data : (data && Array.isArray(data.items) ? data.items : []);
    const latest = (kind) => rows.filter((row) => row && row.kind === kind)
      .sort((a, b) => String(b.created_at || '').localeCompare(String(a.created_at || '')))[0];
    const describe = (kind) => {
      const row = latest(kind);
      if (!row) return spedNoPeriods();
      const status = row.status || t('tax-sped-status-unknown', 'Unknown status');
      return t('tax-sped-last-period',
        'Last period {period}: {status} — generation not supported.',
        { period: row.period || '-', status: status });
    };
    setSpedStatus(contribStatus, describe('contribuicoes'), rows.length ? 'listed' : 'empty');
    setSpedStatus(fiscalStatus, describe('fiscal'), rows.length ? 'listed' : 'empty');
  } catch (err) {
    const status = err && err.status ? err.status : 0;
    console.error('Failed to load SPED:', err);
    const message = status ? spedRequestError(status) : spedUnavailableReason();
    setSpedStatus(contribStatus, message, 'error');
    setSpedStatus(fiscalStatus, message, 'error');
    setSpedRetry(true);
  }
}
function setSubmitState(state, detail) {
  if (!window.GBTaxValidation) return;
  TaxValidation.setState(state, detail || '');
}

async function postNfe() {
  const produtos = [];
  document.querySelectorAll('#nfeProdutos .form-row').forEach(row => {
    const desc = row.querySelector('.produto-desc').value;
    const valor = row.querySelector('.produto-valor').value;
    if (desc && valor) produtos.push({ descricao: desc, valor: parseFloat(valor) });
  });

  const payload = {
    destinatario: document.getElementById('nfeDestinatario').value,
    cfop: document.getElementById('nfeCfop').value,
    produtos,
    impostos: {
      icms: parseFloat(document.getElementById('nfeIcms').value) || 0,
      ipi: parseFloat(document.getElementById('nfeIpi').value) || 0,
      pis: parseFloat(document.getElementById('nfePis').value) || 0,
      cofins: parseFloat(document.getElementById('nfeCofins').value) || 0
    }
  };

  if (!TaxValidation.guard('nfe')) return;
  try {
    setSubmitState('checking');
    setSubmitState('submitting');
    const resp = await fetch(`${API_BASE}/nfe`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const created = await resp.json().catch(() => null);
    if (!created || typeof created !== 'object' || !created.id) {
      throw new Error(t('tax-nfe-invalid-response', 'The server did not confirm the NF-e'));
    }
    const status = String(created.status || '').trim().toLowerCase();
    if (status === 'authorized' || status === 'autorizada' || status === 'autorizado') {
      setSubmitState('accepted', t('tax-nfe-issued', 'NF-e issued successfully'));
      showToast(t('tax-nfe-issued', 'NF-e issued successfully'));
    } else if (status === 'pending' || status === 'pendente' || status === 'aguardando' || status === 'processing' || status === 'processando') {
      const pendingMessage = t('tax-nfe-pending', 'NF-e saved as pending — authorization is unavailable in this build');
      setSubmitState('pending', pendingMessage);
      showToast(pendingMessage, 'warning');
    } else {
      throw new Error(t('tax-nfe-invalid-response', 'The server did not confirm the NF-e'));
    }
    TaxValidation.closeDialog(taxRoot.querySelector('#nfeModal'));
    loadAll();
  } catch (err) {
    setSubmitState('rejected');
    if (window.GBTaxValidation) window.GBTaxValidation.offerStatusCheck(loadAll);
    showToast(t('tax-error-emit-nfe', 'Error issuing NF-e') + ': ' + err.message, 'error');
  }
}

async function postNfse() {
  const payload = {
    tomador: document.getElementById('nfseTomador').value,
    descricao: document.getElementById('nfseDescricao').value,
    valor: parseFloat(document.getElementById('nfseValor').value) || 0,
    codigo_servico: document.getElementById('nfseCodigoServico').value,
    iss: parseFloat(document.getElementById('nfseIss').value) || 0
  };

  try {
    if (!TaxValidation.guard('nfse')) return;
    setSubmitState('checking');
    setSubmitState('submitting');
    const resp = await fetch(`${API_BASE}/nfse`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    await TaxValidation.reportCreation(resp, t('tax-nfse-issued', 'NFS-e issued successfully'), showToast);
    TaxValidation.closeDialog(taxRoot.querySelector('#nfseModal'));
    loadAll();
  } catch (err) {
    setSubmitState('rejected');
    if (window.GBTaxValidation) window.GBTaxValidation.offerStatusCheck(loadAll);
    showToast(t('tax-error-emit-nfse', 'Error issuing NFS-e') + ': ' + err.message, 'error');
  }
}

async function postCte() {
  const payload = {
    remetente: document.getElementById('cteRemetente').value,
    destinatario: document.getElementById('cteDestinatario').value,
    cidade_origem: document.getElementById('cteOrigem').value,
    cidade_destino: document.getElementById('cteDestino').value,
    peso: parseFloat(document.getElementById('ctePeso').value) || 0,
    valor_frete: parseFloat(document.getElementById('cteValorFrete').value) || 0,
    modalidade: parseInt(document.getElementById('cteModalidade').value)
  };

  try {
    if (!TaxValidation.guard('cte')) return;
    setSubmitState('checking');
    setSubmitState('submitting');
    const resp = await fetch(`${API_BASE}/cte`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(payload)
    });
    await TaxValidation.reportCreation(resp, t('tax-cte-issued', 'CT-e issued successfully'), showToast);
    TaxValidation.closeDialog(taxRoot.querySelector('#cteModal'));
    loadAll();
  } catch (err) {
    setSubmitState('rejected');
    if (window.GBTaxValidation) window.GBTaxValidation.offerStatusCheck(loadAll);
    showToast(t('tax-error-emit-cte', 'Error issuing CT-e') + ': ' + err.message, 'error');
  }
}

if (TaxValidation.bindDialogs) TaxValidation.bindDialogs(taxRoot);
document.getElementById('btnSalvarNfe').addEventListener('click', postNfe);
document.getElementById('btnSalvarNfse').addEventListener('click', postNfse);
document.getElementById('btnSalvarCte').addEventListener('click', postCte);

document.getElementById('btnAddProduto').addEventListener('click', () => {
  const container = document.getElementById('nfeProdutos');
  const row = TaxValidation.appendProductRow(container);
  row.querySelector('.produto-desc').focus();
});
const spedRetry = document.getElementById('btnRetrySped');
if (spedRetry) spedRetry.addEventListener('click', loadSpedStatus);

loadAll();
loadSpedStatus();

window.GBTax = {
  spedSupport: SPED_SUPPORT,
  spedUnavailableReason: spedUnavailableReason,
  formatSpedLabel: function (row) {
    if (!row) return spedNoPeriods();
    return (row.period || '-') + ': ' + (row.status || 'unknown');
  }
};

const deepTab = tabFromDeepLink();
if (deepTab) activateTab(deepTab);
else if (window.GBTaxValidation) window.GBTaxValidation.activate('nfe');

if (window.GBTaxValidation) {
  window.__taxAssistant = window.GBTaxValidation.mountAssistant(document.getElementById('taxAssistant'));
}
})();
