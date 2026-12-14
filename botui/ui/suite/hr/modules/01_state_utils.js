
(function (app) {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("hr");
const API_BASE = '/api/hr';

async function fetchApi(url, options) {
const opts = options || {};
const headers = Object.assign({}, opts.headers || {});
const method = String(opts.method || 'GET').toUpperCase();
if (method !== 'GET' && method !== 'HEAD') {
  try {
    const match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
    if (match) headers['X-CSRF-Token'] = decodeURIComponent(match[1]);
  } catch (e) { /* cookie access can be blocked in some shells */ }
}
const res = await fetch(API_BASE + url, Object.assign({}, opts, { headers }));
if (res.status === 401) {
let tok = null;
try {
tok = (window.getGBAccessToken ? window.getGBAccessToken() : null) ||
localStorage.getItem('gb-access-token') || localStorage.getItem('management_token');
} catch (e) { tok = null; }
if (!tok) {
const loginUrl = window.GB_LOGIN_URL || '/login';
window.location.href = loginUrl + '?redirect=' + encodeURIComponent(window.location.href);
throw new Error('Not authenticated');
}
}
if (!res.ok) {
const error = new Error('API error: ' + res.status);
error.status = res.status;
throw error;
}
return res.json();
}

function nameParts(name) {
const parts = (name || '').trim().split(/\s+/);
return { first: parts[0] || '', last: parts.slice(1).join(' ') };
}

function showFeedback(msg, type) {
  let el = document.getElementById('hr-feedback');
  if (!el) { el = document.createElement('div'); el.id = 'hr-feedback'; el.style.cssText = 'position:fixed;top:16px;right:16px;padding:10px 16px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);color:var(--id-surface-solid);transition:opacity .3s'; document.body.appendChild(el); }
  el.textContent = msg;
  el.style.background = type === 'error' ? 'var(--id-danger-icon)' : 'var(--id-success)';
  el.style.opacity = '1';
  setTimeout(() => { el.style.opacity = '0'; }, 3000);
}

function openModal(id) {
document.getElementById(id).classList.add('open');
}

function closeModal(id) {
document.getElementById(id).classList.remove('open');
}

function esc(str) {
if (str === null || str === undefined) return '';
const div = document.createElement('div');
div.textContent = String(str);
return div.innerHTML;
}

// Text escaping is not attribute escaping: a double quote survives textContent.
function escAttr(str) {
  return String(str === null || str === undefined ? '' : str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

// #3676 — review-cycle and source-freshness helpers. The cycle comes from the
// scoped /performance payload or explicit deployment configuration; the time
// comes from a service timestamp, never from the browser clock.
function hrTr(key, fallback) {
  try { if (typeof window.gbT === 'function') return window.gbT(key, fallback) || fallback; } catch (e) {}
  return fallback;
}

function normalizeCycle(value) {
  if (!value) return null;
  if (typeof value === 'string') return value.trim() ? { name: value.trim() } : null;
  if (value.cycle || value.reviewCycle || value.activeCycle) {
    return normalizeCycle(value.cycle || value.reviewCycle || value.activeCycle);
  }
  const name = value.name || value.label || value.title || '';
  const start = value.start_date || value.startDate || value.start || '';
  const end = value.end_date || value.endDate || value.end || '';
  if (!name && !start && !end) return null;
  return { id: value.id || '', name: name, start_date: start, end_date: end,
    status: value.status || '', completed: value.completed, total: value.total };
}

function configuredCycle() {
  const configs = [window.__GB_HR_CONFIG__, window.__gbHrConfig];
  for (let i = 0; i < configs.length; i += 1) {
    const config = configs[i];
    if (!config) continue;
    const cycle = normalizeCycle(config.reviewCycle || config.review_cycle ||
      config.activeCycle || config.active_cycle || config.cycle || config.cycleName);
    if (cycle) return cycle;
  }
  const root = document.querySelector('[data-gb-app="hr"]');
  if (root && root.getAttribute('data-hr-cycle')) {
    return normalizeCycle({
      name: root.getAttribute('data-hr-cycle'),
      start_date: root.getAttribute('data-hr-cycle-start') || '',
      end_date: root.getAttribute('data-hr-cycle-end') || '',
      status: root.getAttribute('data-hr-cycle-status') || ''
    });
  }
  return null;
}

function cycleFromPerformance(data) {
  if (!data) return null;
  const declared = data.current_cycle || data.currentCycle ||
    data.active_cycle || data.activeCycle || data.cycle;
  if (declared) return normalizeCycle(declared);
  const cycles = Array.isArray(data.review_cycles) ? data.review_cycles : [];
  return normalizeCycle(cycles.find(c => String((c && c.status) || '').toLowerCase() === 'active'));
}

function cycleLabel(cycle) {
  const unconfigured = 'No active review cycle (not configured)';
  if (!cycle) return hrTr('hr-cycle-unconfigured', unconfigured);
  if (cycle.name) return cycle.name;
  return [cycle.start_date, cycle.end_date].filter(Boolean).join(' – ') ||
    hrTr('hr-cycle-unconfigured', unconfigured);
}

function readTime(source, keys) {
  if (!source || typeof source !== 'object') return null;
  for (let i = 0; i < keys.length; i += 1) {
    const value = source[keys[i]];
    if (value === null || value === undefined || value === '') continue;
    const parsed = value instanceof Date ? value.getTime() : Date.parse(String(value));
    if (Number.isFinite(parsed)) return parsed;
  }
  return null;
}

const SOURCE_META_KEYS = ['source_updated_at', 'sourceUpdatedAt', 'data_updated_at',
  'dataUpdatedAt', 'updated_at', 'updatedAt', 'generated_at', 'generatedAt', 'as_of', 'asOf'];
const SOURCE_ITEM_KEYS = ['source_updated_at', 'sourceUpdatedAt', 'updated_at',
  'updatedAt', 'created_at', 'createdAt', 'opened_at', 'openedAt', 'hired_at',
  'hiredAt', 'reviewed_at', 'reviewedAt'];

function newest(current, value) {
  return value === null ? current : (current === null || value > current ? value : current);
}

// A top-level timestamp is the service saying when the payload was produced.
// Row timestamps are only a fallback so a page never invents "now" for data.
function sourceTimeFromResults(results) {
  let declared = null;
  let rows = null;
  (results || []).forEach(result => {
    if (!result || result.status !== 'fulfilled') return;
    const body = result.value || {};
    declared = newest(declared, readTime(body, SOURCE_META_KEYS));
    declared = newest(declared, readTime(body.meta || body.source || {}, SOURCE_META_KEYS));
    ['items', 'review_cycles', 'goals', 'data', 'rows'].forEach(key => {
      (Array.isArray(body[key]) ? body[key] : []).forEach(row => {
        rows = newest(rows, readTime(row, SOURCE_ITEM_KEYS));
      });
    });
  });
  return declared !== null ? declared : rows;
}

function formatSourceTime(value) {
  if (value === null || value === undefined || value === '') return '--';
  const date = value instanceof Date ? value : new Date(value);
  if (!Number.isFinite(date.getTime())) return '--';
  try { return gbFormatDateTime(date); } catch (e) { return date.toISOString(); }
}

Object.assign(app, { fetchApi, nameParts, showFeedback, openModal, closeModal, esc, escAttr,
  hrTr, normalizeCycle, configuredCycle, cycleFromPerformance, cycleLabel,
  sourceTimeFromResults, formatSourceTime });
})(window.__gbHr = window.__gbHr || {});
