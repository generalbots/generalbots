/* Never keep credentials in the address bar or browser history. */
(function scrubCredentialQuery() {
  if (typeof window === 'undefined') return;
  try {
    var url = new URL(window.location.href), changed = false;
    ['email', 'password', 'passwd', 'pwd', 'pass', 'token', 'access_token', 'refresh_token', 'id_token', 'gb_token', 'code', 'state'].forEach(function (key) {
      if (url.searchParams.has(key)) { url.searchParams.delete(key); changed = true; }
    });
    if (changed && window.history && typeof window.history.replaceState === 'function') {
      window.history.replaceState(null, '', url.pathname + url.search + url.hash);
    }
  } catch (_) {}
})();

const API_BASE = '/api/cloud';

var SSO = (typeof window !== 'undefined' && window.GB_SSO_HANDOFF) || null;
if (!SSO && typeof module !== 'undefined' && module.exports) {
  SSO = require('./sso-handoff.js');
}


function isAuthTarget(u) {
  return /\/(login|signup)\/?$/.test(u.pathname);
}

function isAllowedOrigin(u, origin, baseUrlOverride, cookieDomainOverride) {
  if (!u || (u.protocol !== 'http:' && u.protocol !== 'https:')) return false;
  if (u.username || u.password) return false;
  var allowed = [origin];
  try {
    var configured = baseUrlOverride;
    if (!configured && window.CLOUD_CONFIG) configured = window.CLOUD_CONFIG.baseUrl;
    if (configured) allowed.push(new URL(configured, origin).origin);
  } catch (_) {   }
  if (allowed.indexOf(u.origin) !== -1) return true;
  /* A destination on the same platform cookie domain is already authenticated
   * by the HttpOnly `gb-access-token` cookie, so it is a safe redirect target
   * even though it is a different origin (login.* -> suite host). */
  var domain = ssoCookieDomain(cookieDomainOverride);
  if (!domain || !SSO || !SSO.underDomain) return false;
  var here = '';
  try { here = new URL(origin).hostname; } catch (_) { return false; }
  return SSO.underDomain(here, domain) && SSO.underDomain(u.hostname, domain);
}

function ssoCookieDomain(override) {
  if (override) return String(override);
  try {
    if (typeof window !== 'undefined' && window.GB_SSO_COOKIE_DOMAIN) {
      return String(window.GB_SSO_COOKIE_DOMAIN);
    }
  } catch (_) {   }
  return '';
}

/* True when this host is inside the platform cookie domain: the login response
 * already set the HttpOnly `gb-access-token` cookie for every sibling host, so
 * the JWT must not also be copied into JavaScript storage. */
function hostUnderCookieDomain(host) {
  var domain = ssoCookieDomain();
  if (!domain || !SSO || typeof SSO.underDomain !== 'function') return false;
  return SSO.underDomain(String(host || ''), domain);
}

function canUseCookieSession(host) {
  return hostUnderCookieDomain(host || window.location.hostname);
}

function validateRedirect(raw, originOverride, baseUrlOverride, cookieDomainOverride) {
  if (!raw || typeof raw !== 'string') return null;
  if (/^\s*\/\//.test(raw)) return null;
  var origin = originOverride || window.location.origin;
  var u;
  try { u = new URL(raw, origin); } catch (_) { return null; }
  if (!isAllowedOrigin(u, origin, baseUrlOverride, cookieDomainOverride)) return null;
  if (isAuthTarget(u)) return null;
  return u;
}

function defaultDestination(path, originOverride) {
  var origin = originOverride || window.location.origin;
  var base = origin;
  try {
    if (window.CLOUD_CONFIG && window.CLOUD_CONFIG.baseUrl) {
      base = new URL(window.CLOUD_CONFIG.baseUrl, origin).origin;
    }
  } catch (_) {   }
  var u;
  try { u = new URL(path || '/dashboard', base); } catch (_) { u = new URL('/', origin); }
  return isAllowedOrigin(u, origin) ? u : new URL('/', origin);
}

function resolveRedirect(fallbackPath, workspaceBase) {
  var params = new URLSearchParams(window.location.search);
  var raw = params.get('redirect') || params.get('return_to');
  if (/^\/dashboard\/?(?:[?#]|$)/.test(raw || "")) return defaultDestination(raw);
  /* A workspace-relative `?redirect=/suite/desktop.html` means "this page on
   * the caller's workspace", not on the login host: resolve it against the
   * verified workspace URL before the allowlist check. */
  if (raw && workspaceBase && /^\/(?!\/)/.test(raw)) {
    try { raw = new URL(raw, workspaceBase).href; } catch (_) {   }
  }
  return validateRedirect(raw) || defaultDestination(fallbackPath);
}

function buildAuthDestination(dest, identity, handoff, originOverride, preferCookie, cookieDomainOverride) {
  var origin = originOverride || window.location.origin;
  var target = isAllowedOrigin(dest, origin, null, cookieDomainOverride)
    ? dest : defaultDestination('/dashboard', origin);
  try {
    var currentSearch = typeof window !== 'undefined' && window.location ? window.location.search : '';
    if (currentSearch && window.GB_AUTH_OFFER && typeof window.GB_AUTH_OFFER.carryPublicQuery === 'function') {
      target = window.GB_AUTH_OFFER.carryPublicQuery(target, currentSearch);
    }
  } catch (_) {   }
  var domain = ssoCookieDomain(cookieDomainOverride);
  var originHost = '';
  try { originHost = new URL(origin).hostname; } catch (_) { originHost = ''; }
  if (preferCookie && domain && SSO && SSO.underDomain &&
      SSO.underDomain(originHost, domain) && SSO.underDomain(target.hostname, domain)) {
    /* The cookie set by the login response already authenticates this host:
     * navigate to the clean destination and never put the JWT in the URL. */
    return SSO.directDestination(target, origin);
  }
  var state = handoff || SSO.create({ _host: window.location.hostname,
    _secure: window.location.protocol === 'https:' });
  return SSO.destination(target, identity, state, origin);
}

var PUBLIC_AUTH_KEYS = ["provider", "offer", "plan", "template", "locale", "embedded",
  "authRequestID", "authRequest", "redirect", "return_to", "ref", "campaign", "source", "app"];
function publicAuthReturn(value) {
  if (typeof window !== "undefined" && window.GBCloudHx && window.GBCloudHx.publicReturnPath) {
    return window.GBCloudHx.publicReturnPath(value);
  }
  return value.split(/[?#]/)[0];
}
function publicAuthQuery(search) {
  var source;
  try { source = new URLSearchParams(String(search || "")); } catch (_) { return ""; }
  var out = new URLSearchParams();
  PUBLIC_AUTH_KEYS.forEach(function (key) {
    if (!source.has(key)) return;
    var value = source.get(key) || "";
    if (!value || value.length > 512) return;
    if (/[\u0000-\u001f\u007f\\]/.test(value)) return;
    if (key === "redirect" || key === "return_to") {
      if (value.charAt(0) !== "/" || value.charAt(1) === "/") return;
      value = publicAuthReturn(value);
      if (!value) return;
    }
    out.set(key, value);
  });
  return out.toString();
}
function carryPublicQuery(target, sourceSearch) {
  var u = new URL(target.href || target, window.location.origin);
  var source = new URLSearchParams(String(sourceSearch || ""));
  PUBLIC_AUTH_KEYS.forEach(function (key) {
    if (!source.has(key) || u.searchParams.has(key)) return;
    var value = source.get(key) || "";
    if (!value || value.length > 512) return;
    if (/[\u0000-\u001f\u007f\\]/.test(value)) return;
    if (key === "redirect" || key === "return_to") {
      if (value.charAt(0) !== "/" || value.charAt(1) === "/") return;
      value = publicAuthReturn(value);
      if (!value) return;
    }
    u.searchParams.set(key, value);
  });
  return u;
}
function selectedOfferPayload() {
  try {
    var params = new URLSearchParams(window.location.search);
    var out = {};
    ["provider", "offer", "plan", "template"].forEach(function (key) {
      var value = params.get(key) || "";
      if (value && value.length <= 80 && /^[A-Za-z0-9._:-]+$/.test(value)) out[key] = value;
    });
    var selected = window.GB_SIGNUP_SELECTION;
    if (selected && typeof selected === "object") {
      ["provider", "offer"].forEach(function (key) {
        var value = selected[key] ? String(selected[key]) : "";
        if (value && value.length <= 120 && /^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$/.test(value)) out[key] = value;
      });
    }
    return out;
  } catch (_) { return {}; }
}

function cloudTargetOrigin() {
  var configured = (window.CLOUD_CONFIG && window.CLOUD_CONFIG.baseUrl) ||
    window.GB_CLOUD_URL || window.location.origin;
  return SSO.trustedOrigin(configured, window.location.origin) || window.location.origin;
}

if (typeof window !== 'undefined') {
  window.GB_AUTH_OFFER = { publicAuthQuery: publicAuthQuery, carryPublicQuery: carryPublicQuery, selectedOfferPayload: selectedOfferPayload };
}

function notifyParentSuccess(token, email, name, handoff) {
  try {
    if (window.self !== window.top) {
      window.parent.postMessage({
        type: 'GB_AUTH_SUCCESS',
        token: token,
        email: email || '',
        name: name || '',
        state: handoff ? handoff.state : '',
        ts: handoff ? handoff.ts : 0,
      }, cloudTargetOrigin());
    }
  } catch (_) {   }
}

function currentLocale() {
  try {
    return localStorage.getItem('gb-locale') || navigator.language || 'en';
  } catch (e) {
    return 'en';
  }
}

function _t(key, fallback, params) {
  return window.gbT ? window.gbT(key, fallback, params) : fallback;
}

function showBusy(btn, label) {
  if (!btn) return;
  btn.classList.add('is-busy');
  btn.setAttribute('aria-busy', 'true');
  btn.textContent = label;
}
function clearBusy(btn, label) {
  if (!btn) return;
  btn.classList.remove('is-busy');
  btn.removeAttribute('aria-busy');
  if (label) btn.textContent = label;
}
function announce(liveEl, msg) {
  if (liveEl) liveEl.textContent = msg || '';
}
function showFormError(errEl, liveEl, msg) {
  var text = msg == null ? '' : String(msg);
  if (errEl) {
    /* One visible error surface; #login-live is kept for progress only so
     * screen readers and sighted users do not get the failure twice. */
    errEl.textContent = text;
    errEl.style.display = text ? 'block' : 'none';
  }
  if (liveEl) liveEl.textContent = errEl ? '' : text;
}

function isBackendUnavailable(status, data) {
  if (status >= 500) return true;
  if (!data || typeof data !== 'object') return false;
  var code = String(data.error_code || data.code || data.error || '');
  if (/^(proxy_error|backend_unavailable|service_unavailable)$/i.test(code)) return true;
  var detail = String(data.detail || data.message || '');
  return /proxy error|error sending request|backend[_ ]unavailable|service[_ ]unavailable/i.test(detail) ||
    /\b(?:localhost|127\.0\.0\.1|\[::1\]):\d+\b/i.test(detail);
}

function authErrorMessage(status, data, fallbackKey, fallbackText) {
  if (isBackendUnavailable(status, data)) {
    var signup = fallbackKey === 'signup-error-failed';
    return _t(signup ? 'signup-error-service-unavailable' : 'login-error-service-unavailable',
      signup
        ? 'The account service is temporarily unavailable. Try again in a moment; if it persists, contact your administrator.'
        : 'The sign-in service is temporarily unavailable. Try again in a moment; if it persists, contact your administrator.');
  }
  var raw = data && typeof data === 'object' ? (data.detail || data.message || data.error || '') : '';
  if (typeof raw === 'string' && raw.trim()) return raw.trim();
  return _t(fallbackKey, fallbackText);
}

/* #4145 — a phone suspends a request when the app is backgrounded or the
 * keyboard dismisses. Without a deadline the button stayed disabled forever and
 * every later tap was a silent no-op. */
var AUTH_TIMEOUT_MS = 20000;
var loginBusy = false, signupBusy = false;

function loginInput(id) {
  var el = document.getElementById(id);
  return el && typeof el.value === 'string' ? el : null;
}

function authRequestPath(path, payload) {
  var controller = typeof AbortController === 'function' ? new AbortController() : null;
  var options = {
    method: 'POST',
    credentials: 'same-origin',
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  };
  var timer = 0;
  if (controller) {
    options.signal = controller.signal;
    timer = setTimeout(function () {
      try { controller.abort(); } catch (_) { /* already aborted */ }
    }, AUTH_TIMEOUT_MS);
  }
  function settled() {
    if (timer) { clearTimeout(timer); timer = 0; }
  }
  return fetch(path, options).then(function (response) {
    settled();
    return response;
  }, function (error) {
    settled();
    throw error;
  });
}

function isAbort(error) {
  return !!error && (error.name === 'AbortError' || error.code === 20);
}

async function handleLogin(e) {
  if (e && typeof e.preventDefault === 'function') e.preventDefault();
  /* A phone double tap fires submit twice; the first request owns the button. */
  if (loginBusy) return;
  const btn    = document.getElementById('login-btn');
  const errEl  = document.getElementById('login-error');
  const liveEl = document.getElementById('login-live');
  const emailInput = loginInput('login-email');
  const passwordInput = loginInput('login-password');
  const email = emailInput ? emailInput.value.trim() : '';
  const password = passwordInput ? passwordInput.value : '';
  var authParams = new URLSearchParams(window.location.search);
  var authRequest = authParams.get('authRequestID') || authParams.get('authRequest') || '';
  const signingIn = _t('login-signing-in', 'Signing in…');
  const progress  = _t('login-auth-progress', 'Signing in, please wait…');
  const submitLabel = _t('login-submit', 'Sign In');

  if (errEl) { errEl.textContent = ''; errEl.style.display = 'none'; }
  /* The form is `novalidate`: on a phone the keyboard leaves a trailing space
   * that fails native `type="email"` validation, and the submit event never
   * fires. Validate here instead of letting the tap die silently. */
  if (!email || !password) {
    showFormError(errEl, liveEl, _t('login-error-failed', 'Login failed. Check your credentials.'));
    if (!email && emailInput) emailInput.focus();
    else if (passwordInput) passwordInput.focus();
    return;
  }
  loginBusy = true;
  announce(liveEl, progress);
  if (btn) btn.disabled = true;
  showBusy(btn, signingIn);

  var succeeded = false;
  try {
    const attempt = (base) => authRequestPath(base + '/auth/login', {
      email,
      password,
      locale: currentLocale(),
      ...(authRequest ? { authRequest } : {}),
    });
    let res = await attempt(API_BASE);
    if (res.status === 404 && !authRequest) {
      res = await attempt('/api');
    }
    const text = await res.text();
    let data = {};
    try { data = JSON.parse(text); } catch (_) { data = { detail: text }; }
    if (!res.ok) {
      showFormError(errEl, liveEl, authErrorMessage(
        res.status, data, 'login-error-failed', 'Login failed. Check your credentials.'));
      return;
    }
    // Login can verify the identity while the first workspace is still
    // pending. The response sets a new HttpOnly resume cookie for this browser.
    if (data.setup_pending === true && data.signup) {
      var context = publicAuthQuery(window.location.search);
      window.location.assign("/signup" + (context ? "?" + context : ""));
      succeeded = true;
      return;
    }
    if (data.redirect) {
      if (!/^https:\/\//i.test(data.redirect)) {
        showFormError(errEl, liveEl, _t('login-error-failed', 'Login failed. Check your credentials.'));
        return;
      }
      window.location.assign(data.redirect);
      succeeded = true;
      return;
    }
    const token = data.token || data.access_token;
    var cookieHost = canUseCookieSession();
    if (!token && !cookieHost) {
      showFormError(errEl, liveEl, _t('login-error-no-token', 'Login succeeded but no session token was returned.'));
      return;
    }
    var handoff = SSO.create({ _host: window.location.hostname,
      _secure: window.location.protocol === 'https:' });
    /* Same cookie domain: the HttpOnly session cookie is the only credential.
     * Keep profile/state for the UI, never the JWT. */
    if (cookieHost) {
      try {
        localStorage.removeItem('management_token');
        localStorage.removeItem('gb-access-token');
      } catch (_) {   }
    } else {
      localStorage.setItem('management_token', token);
      localStorage.setItem('gb-access-token', token);
    }
    localStorage.setItem('management_email', data.email || email);
    localStorage.setItem('management_name',  data.name  || '');
    var embedded = window.self !== window.top;
    notifyParentSuccess(token || '', data.email || email, data.name || '', handoff);
    if (!embedded) {
      /* A successful login lands in the caller's own workspace: the backend
       * resolves `workspace_url` from the verified branch, never cloud. An
       * explicit ?redirect= still wins because resolveRedirect validates it
       * first and only falls back to this destination. */
      var workspace = data.workspace_url && validateRedirect(data.workspace_url)
        ? data.workspace_url : '';
      var dest = buildAuthDestination(
        resolveRedirect(workspace || '/dashboard', workspace || undefined),
        { token: token || '', email: data.email || email, name: data.name || '' },
        handoff,
        undefined,
        cookieHost
      );
      announce(liveEl, progress);
      window.location.href = dest;
    }
    succeeded = true;
  } catch (err) {
    showFormError(errEl, liveEl, isAbort(err)
      ? _t('login-error-timeout', 'The sign-in request timed out. Try again.')
      : _t('login-error-network', 'Network error: {error}', { error: err && err.message ? err.message : String(err) }));
  } finally {
    loginBusy = false;
    if (btn) btn.disabled = false;
    if (!succeeded) {
      clearBusy(btn, submitLabel);
      if (btn && typeof btn.focus === 'function') btn.focus();
    }
  }
}

async function doLogin(e) { return handleLogin(e); }

function signupSubmitLabel() {
  const checked = document.querySelector('input[name="plan"]:checked');
  const plan = checked ? checked.value : 'free';
  if (plan === 'private-cloud') return _t('signup-submit-quote', 'Get a Quote');
  return _t('signup-submit-free', 'Create Free Account');
}

async function handleSignup(e) {
  if (e && typeof e.preventDefault === 'function') e.preventDefault();
  if (signupBusy) return;
  if (window.GBSignupProgress && !window.GBSignupProgress.beginCreate()) return;
  signupBusy = true;
  const btn    = document.getElementById('signup-btn');
  const errEl  = document.getElementById('signup-error');
  const liveEl = document.getElementById('signup-live');
  const name  = document.getElementById('signup-name').value.trim();
  const email = document.getElementById('signup-email').value.trim();
  const password = document.getElementById('signup-password').value;
  const botName = document.getElementById('signup-botname').value.trim();
  const plan = document.querySelector('input[name="plan"]:checked')?.value || 'free';
  const templateSelect = document.getElementById('bot-template');
  const template = templateSelect ? templateSelect.value : '';
  const creating = _t('signup-creating', 'Creating account…');
  const progress = _t('signup-auth-progress', 'Creating your account, please wait…');

  if (errEl) { errEl.textContent = ''; errEl.style.display = 'none'; }
  announce(liveEl, progress);
  if (btn) btn.disabled = true;
  if (btn) showBusy(btn, creating);

  var succeeded = false;
  try {
    const res = await authRequestPath(`${API_BASE}/auth/signup`, {
      email, name, bot_name: botName, password, plan, template,
      locale: currentLocale(),
      ...(window.GB_AUTH_OFFER && typeof window.GB_AUTH_OFFER.selectedOfferPayload === 'function'
        ? window.GB_AUTH_OFFER.selectedOfferPayload() : {}),
    });
    const text = await res.text();
    let data = {};
    try { data = JSON.parse(text); } catch (_) { data = { detail: text }; }
    const signupState = window.GBSignupResume && typeof window.GBSignupResume.classify === 'function'
      ? window.GBSignupResume.classify(data) : null;
    const canCompleteSignup = res.ok && (signupState
      ? signupState.ready && typeof data.token === 'string' && data.token.length > 0
      : data.state === 'ready' && !data.verification_required && !data.setup_pending &&
        !data.quote_only && data.ready === true && typeof data.token === 'string' && data.token.length > 0);
    // Only a verified session can use the handoff. A quote stays on its receipt.
    if (!canCompleteSignup && window.GBSignupProgress && window.GBSignupProgress.render(data)) return;
    if (!res.ok) {
      showFormError(errEl, liveEl, authErrorMessage(
        res.status, data, 'signup-error-failed', 'Signup failed.'));
      return;
    }
    if (!canCompleteSignup) {
      if (signupState && signupState.verificationRequired) {
        showFormError(errEl, liveEl, _t(
          'auth-email-sent-to',
          'Your account was created. Check your email to verify the address before signing in.'
        ));
      } else {
        showFormError(errEl, liveEl, _t(
          'signup-auth-progress',
          'Your account is still being set up. Please try again shortly.'
        ));
      }
      return;
    }
    const token = data.token;
    const emailOut = data.account?.email || email;
    var cookieHost = canUseCookieSession();
    var handoff = SSO.create({ _host: window.location.hostname,
      _secure: window.location.protocol === 'https:' });
    /* Signup does not set the domain cookie; the `suite-sso` hop below does
     * set the host cookie. Either way the JWT stays out of JavaScript storage
     * on a cookie-domain host. */
    if (cookieHost) {
      try {
        localStorage.removeItem('management_token');
        localStorage.removeItem('gb-access-token');
      } catch (_) {   }
    } else if (token) {
      localStorage.setItem('management_token', token);
    }
    localStorage.setItem('management_email', emailOut);
    localStorage.setItem('management_name',  data.account?.name || name);
    localStorage.setItem('management_org_id', data.org_id || '');
    localStorage.setItem('management_bot_id', data.bot_id || '');
    localStorage.setItem('management_bot_name', botName);
    localStorage.setItem('management_plan', data.plan || 'free');
    var embedded = window.self !== window.top;
    notifyParentSuccess(token || '', emailOut, data.account?.name || name, handoff);
    if (!embedded) {
      var privateTarget = plan === 'private-cloud' ? '/private-cloud' : '/dashboard';
      if (plan === 'private-cloud') {
        var privateMode = document.querySelector('input[name="private_deployment_mode"]:checked');
        if (privateMode && /^(provider_managed|customer_managed)$/.test(privateMode.value)) {
          privateTarget += '?deployment_mode=' + encodeURIComponent(privateMode.value);
        }
      }
      var dest = buildAuthDestination(
        resolveRedirect(privateTarget),
        { token: token || '', email: emailOut, name: data.account?.name || name },
        handoff
      );
      announce(liveEl, progress);
      window.location.href = dest;
    }
    succeeded = true;
  } catch (err) {
    if (window.GBSignupProgress) {
      await window.GBSignupProgress.recover();
      if (document.getElementById("signup-form").hidden) return;
    }
    showFormError(errEl, liveEl, isAbort(err)
      ? _t('login-error-timeout', 'The sign-in request timed out. Try again.')
      : _t('login-error-network', 'Network error: {error}', { error: err && err.message ? err.message : String(err) }));
  } finally {
    signupBusy = false;
    if (btn) btn.disabled = false;
    if (!succeeded) {
      clearBusy(btn, signupSubmitLabel());
      if (btn && !document.getElementById("signup-form").hidden && typeof btn.focus === 'function') btn.focus();
    }
  }
}

async function doSignup(e) { return handleSignup(e); }

if (typeof document !== 'undefined') document.addEventListener('DOMContentLoaded', function() {
  var params = new URLSearchParams(window.location.search);
  var createAccount = document.querySelector('.alt a[href="/signup"]');
  if (createAccount) {
    var context = publicAuthQuery(window.location.search);
    if (context) createAccount.setAttribute('href', '/signup?' + context);
  }
  var presetPlan = params.get('plan');
  if (presetPlan) {
    var presetInput = Array.from(document.querySelectorAll('input[name="plan"]'))
      .find(function (input) { return input.value === presetPlan; });
    if (presetInput) {
      document.querySelectorAll('.plan-option').forEach(function(o) { o.classList.remove('selected'); });
      var presetLabel = presetInput.closest('.plan-option');
      if (presetLabel) presetLabel.classList.add('selected');
      presetInput.checked = true;
    }
  }

  var infoEl = document.getElementById('private-server-info');
  var btn = document.getElementById('signup-btn');
  document.querySelectorAll('.plan-option').forEach(function(el) {
    el.addEventListener('click', function() {
      document.querySelectorAll('.plan-option').forEach(function(o) { o.classList.remove('selected'); });
      el.classList.add('selected');
      var isPrivate = el.querySelector('input[name="plan"]')?.value === 'private-cloud';
      if (infoEl) infoEl.style.display = isPrivate ? 'block' : 'none';
      if (btn && !btn.classList.contains('is-busy')) btn.textContent = signupSubmitLabel();
    });
  });
});

/* #4145 — a bfcache restore (back from the workspace, or a phone that killed
 * the tab) must not leave the Sign In button dead. */
if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  window.addEventListener('pageshow', function () {
    loginBusy = false;
    signupBusy = false;
    var pageBtn = document.getElementById('login-btn') || document.getElementById('signup-btn');
    if (pageBtn) {
      pageBtn.disabled = false;
      clearBusy(pageBtn, pageBtn.id === 'signup-btn' ? signupSubmitLabel() : _t('login-submit', 'Sign In'));
    }
  });
}

function getToken() {
  return localStorage.getItem('management_token');
}

function requireAuth() {
  const token = getToken();
  if (!token) window.location.href = (window.GB_LOGIN_URL || '/login');
  return token;
}

function doLogout() {
  localStorage.removeItem('management_token');
  localStorage.removeItem('management_email');
  localStorage.removeItem('management_name');
  sessionStorage.setItem('gb-signed-out', 'true');
  window.location.href = '/';
}

function runRedirectSelfTest() {
  var origin = 'https://login.example';
  var cloud = 'https://cloud.example';
  var cases = [
    ['https://evil.example/dashboard?token=STOLEN', null],
    ['//evil.example/dashboard', null],
    ['https://login.example@evil.example/dashboard', null],
    ['javascript:alert(1)', null],
    [cloud + '/dashboard', cloud + '/dashboard'],
    ['/drive', origin + '/drive'],
    [origin + '/login', null]
  ];
  var results = cases.map(function(c) {
    var u = validateRedirect(c[0], origin, cloud);
    var actual = u ? u.href : null;
    return { input: c[0], expected: c[1], actual: actual, pass: actual === c[1] };
  });
  var injected = validateRedirect('/dashboard?token=INJECTED', origin, cloud);
  var built = new URL(buildAuthDestination(injected,
    { token: 'REAL', email: 'e@x', name: 'n' },
    { state: 's', ts: 1700000000000 }, origin));
  results.push({
    input: 'token never in query; fragment handoff only',
    expected: 'query empty + fragment gb_token=REAL + gb_state=s',
    actual: JSON.stringify({ search: built.search, hash: built.hash }),
    pass: built.search === '' && built.hash.indexOf('gb_token=REAL') !== -1 &&
      built.hash.indexOf('gb_state=s') !== -1 && built.hash.indexOf('INJECTED') === -1
  });
  /* Platform cookie domain: the login host and the suite host are different
   * origins, so the redirect allowlist must admit the sibling and the built
   * destination must carry no token at all. */
  var domainOrigin = 'https://login.generalbots.org';
  var suite = validateRedirect('https://pragmatismo.generalbots.org/suite/desktop.html',
    domainOrigin, null, '.generalbots.org');
  results.push({
    input: 'same cookie-domain redirect allowed',
    expected: 'https://pragmatismo.generalbots.org/suite/desktop.html',
    actual: suite ? suite.href : null,
    pass: !!suite && suite.href === 'https://pragmatismo.generalbots.org/suite/desktop.html'
  });
  var foreign = validateRedirect('https://evil.example/dashboard',
    domainOrigin, null, '.generalbots.org');
  results.push({
    input: 'foreign host rejected despite cookie domain',
    expected: null,
    actual: foreign ? foreign.href : null,
    pass: foreign === null
  });
  var directBuilt = new URL(buildAuthDestination(
    new URL('https://pragmatismo.generalbots.org/suite/desktop.html?gb_token=STOLEN#gb_token=STOLEN'),
    { token: 'REAL', email: 'e@x', name: 'n' },
    { state: 's', ts: 1700000000000 }, domainOrigin, true, '.generalbots.org'));
  results.push({
    input: 'cookie-domain destination carries no token',
    expected: 'empty query and hash',
    actual: JSON.stringify({ href: directBuilt.href, search: directBuilt.search, hash: directBuilt.hash }),
    pass: directBuilt.search === '' && directBuilt.hash === '' &&
      directBuilt.href.indexOf('REAL') === -1 && directBuilt.href.indexOf('STOLEN') === -1
  });
  var handoff = SSO.selfTest();
  handoff.results.forEach(function (r) {
    results.push({ input: r.input, expected: true, actual: r.pass, pass: r.pass });
  });
  var failed = results.filter(function(r) { return !r.pass; }).length;
  return { passed: results.length - failed, failed: failed, results: results };
}

if (typeof window !== 'undefined') {
  window.__gbCloudAuthSelfTest = runRedirectSelfTest;
  window.__gbSsoSelfTest = SSO.selfTest;
}
if (typeof module !== 'undefined' && module.exports) {
  module.exports = {
    validateRedirect: validateRedirect,
    resolveRedirect: resolveRedirect,
    publicAuthQuery: typeof publicAuthQuery === 'function' ? publicAuthQuery : null,
    runRedirectSelfTest: runRedirectSelfTest,
    buildAuthDestination: buildAuthDestination,
    cloudTargetOrigin: cloudTargetOrigin,
    isBackendUnavailable: isBackendUnavailable,
    authErrorMessage: authErrorMessage
  };
}
