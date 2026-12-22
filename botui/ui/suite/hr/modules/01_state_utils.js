
(function (app) {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("hr");
const API_BASE = '/api/hr';

async function fetchApi(url, options) {
const opts = options || {};
const path = String(url || '').startsWith('/') ? String(url) : '/' + String(url || '');
let headers = Object.assign({}, opts.headers || {});
if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === 'function') {
  headers = window.GBSecurity.buildAuthHeaders(headers);
} else {
  const method = String(opts.method || 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') {
    try {
      const match = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers['X-CSRF-Token'] = decodeURIComponent(match[1]);
    } catch (e) { /* cookie access can be blocked in some shells */ }
  }
}
const request = Object.assign({}, opts, { headers, credentials: 'same-origin' });
const useSession = path === '/dashboard' || path === '/employees' || path.startsWith('/employees/');
const res = useSession && typeof window.GBSession?.fetch === 'function'
  ? await window.GBSession.fetch(API_BASE + path, request)
  : await fetch(API_BASE + path, request);
if (res.status === 401 && path !== '/dashboard') {
let authenticated = false;
try {
  authenticated = !!(
    (window.GBSecurity && typeof window.GBSecurity.getToken === 'function' && window.GBSecurity.getToken()) ||
    (window.GBSession && typeof window.GBSession.isAuthenticated === 'function' && window.GBSession.isAuthenticated())
  );
} catch (e) { authenticated = false; }
if (!authenticated) {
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

function get(id) {
  return document.getElementById(id);
}

function t(key, fallback, params) {
  let text = typeof window.gbT === 'function' ? window.gbT(key, fallback, params) : fallback;
  if (!params) return text;
  return Object.keys(params).reduce(
    (value, name) => value.split('{' + name + '}').join(String(params[name])),
    text
  );
}

function empty() {
  return t('status-empty', 'No data');
}

function list(value) {
  return Array.isArray(value) ? value : [];
}

function live() {
  return true;
}

function badge(text, cls) {
  return '<span class="badge ' + escAttr(cls || String(text || '')) + '">' + esc(text) + '</span>';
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

/* #4096 — the new-cycle suggestion follows the local calendar, never the
 * one-based month number. A quarter is floor(monthIndex / 3) + 1, so January
 * is Q1 and December is Q4. The organization may declare its own cycle period
 * (start month + months per period) and label through `app.cycleSettings`
 * (`{ timeZone, startMonth, monthsPerPeriod, label, name }`); when it does not,
 * a calendar quarter applies. The whole default name is rendered through the
 * catalogue, and the caller can still edit it in the prompt. */
const REVIEW_PERIOD_MONTHS = [1, 2, 3, 4, 6, 12];

function reviewText(key, fallback, params) {
  let text = fallback;
  if (typeof window.gbT === 'function') {
    const localized = window.gbT(key, fallback, params);
    if (typeof localized === 'string' && localized) text = localized;
  }
  if (!params) return text;
  return Object.keys(params).reduce(
    (value, name) => value.split('{' + name + '}').join(String(params[name])),
    text
  );
}

function reviewTemplate(template, tokens) {
  return Object.keys(tokens).reduce(
    (value, name) => value.split('{' + name + '}').join(String(tokens[name])),
    template
  );
}

function reviewCycleSettings() {
  const candidates = [app.cycleSettings, window.__gbHrCycleSettings];
  let configured = null;
  for (const candidate of candidates) {
    if (candidate && typeof candidate === 'object') {
      configured = candidate;
      break;
    }
  }
  const settings = Object.assign({}, configured || {});
  if (!settings.timeZone) {
    // The suite-wide time zone preference (Settings › Appearance) keeps the
    // local date right when the organization works outside the host zone.
    try {
      settings.timeZone = window.localStorage.getItem('gb-timezone') || null;
    } catch (error) {
      settings.timeZone = null;
    }
  }
  return settings;
}

function reviewIsDate(value) {
  return !!value && typeof value.getTime === 'function' && Number.isFinite(value.getTime());
}

function reviewCycleNow() {
  const provided = typeof app.cycleNow === 'function' ? app.cycleNow() : null;
  return reviewIsDate(provided) ? provided : new Date();
}

// Reads year/month/day in the organization's time zone (browser local when the
// zone is not declared), so 23:30 in São Paulo is still December 31.
function reviewLocalDate(date, timeZone) {
  const fallback = { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() };
  if (!timeZone || typeof Intl === 'undefined' || !Intl.DateTimeFormat) return fallback;
  try {
    const parts = new Intl.DateTimeFormat('en-US', {
      timeZone,
      year: 'numeric',
      month: 'numeric',
      day: 'numeric'
    }).formatToParts(date);
    const pick = (type) => {
      const entry = parts.find((part) => part.type === type);
      return entry ? Number(entry.value) : NaN;
    };
    const local = { year: pick('year'), month: pick('month'), day: pick('day') };
    return [local.year, local.month, local.day].every(Number.isFinite) ? local : fallback;
  } catch (error) {
    console.warn('hr: review cycle time zone ignored', timeZone, error);
    return fallback;
  }
}

function reviewIsoDay(year, monthIndex, day) {
  return new Date(Date.UTC(year, monthIndex, day)).toISOString().slice(0, 10);
}

function reviewCycleDraft(now) {
  const settings = reviewCycleSettings();
  const local = reviewLocalDate(
    reviewIsDate(now) ? now : reviewCycleNow(),
    settings.timeZone
  );
  const startMonth = Number.isInteger(settings.startMonth)
    && settings.startMonth >= 1 && settings.startMonth <= 12
    ? settings.startMonth - 1
    : 0;
  const monthsPerPeriod = REVIEW_PERIOD_MONTHS.indexOf(settings.monthsPerPeriod) === -1
    ? 3
    : settings.monthsPerPeriod;
  const monthIndex = local.month - 1;
  const period = Math.floor((monthIndex - startMonth + 12) % 12 / monthsPerPeriod) + 1;
  const fiscalYear = monthIndex < startMonth ? local.year - 1 : local.year;
  let periodYear = fiscalYear;
  let periodMonth = startMonth + (period - 1) * monthsPerPeriod;
  if (periodMonth >= 12) {
    periodMonth -= 12;
    periodYear += 1;
  }
  const startDate = reviewIsoDay(periodYear, periodMonth, 1);
  const endDate = reviewIsoDay(periodYear, periodMonth + monthsPerPeriod, 0);
  const tokens = { year: fiscalYear, quarter: period, period };
  let name;
  if (typeof settings.name === 'string' && settings.name.trim()) {
    name = settings.name.trim();
  } else if (typeof settings.label === 'string' && settings.label.trim()) {
    name = reviewTemplate(settings.label.trim(), tokens);
  } else {
    const quarter = reviewText('hr-review-quarter-label', 'Q{number}', { number: period });
    name = reviewText('hr-review-suggestion', '{quarter} {year} review', { quarter, year: fiscalYear });
  }
  return { name, startDate, endDate, quarter: period, year: fiscalYear };
}

function reviewCyclePromptLabel() {
  return reviewText('hr-review-cycle-name-prompt', 'Review cycle name:');
}

function reviewCycleStartedMessage() {
  return reviewText('hr-review-started', 'Review cycle started');
}

function reviewCycleStartFailedMessage() {
  return reviewText('hr-review-start-failed', 'Failed to start review');
}

Object.assign(app, {
  fetchApi, nameParts, showFeedback, openModal, closeModal, esc, escAttr,
  get, t, empty, list, live, badge,
  reviewCycleDraft, reviewCyclePromptLabel, reviewCycleStartedMessage, reviewCycleStartFailedMessage,
});
})(window.__gbHr = window.__gbHr || {});
