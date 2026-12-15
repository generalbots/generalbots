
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
const request = Object.assign({}, opts, { headers, credentials: 'same-origin' });
const res = url === '/dashboard' && window.GBSession
  ? await window.GBSession.fetch(API_BASE + url, request)
  : await fetch(API_BASE + url, request);
if (res.status === 401 && url !== '/dashboard') {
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

Object.assign(app, { fetchApi, nameParts, showFeedback, openModal, closeModal, esc, escAttr });
})(window.__gbHr = window.__gbHr || {});
