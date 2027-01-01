/* Never keep credentials in the address bar or browser history. */
(function scrubCredentialQuery() {
  if (typeof window === 'undefined') return;
  try {
    var url = new URL(window.location.href), changed = false;
    ['email', 'password', 'passwd', 'pwd', 'pass', 'token', 'access_token', 'refresh_token', 'id_token'].forEach(function (key) {
      if (url.searchParams.has(key)) { url.searchParams.delete(key); changed = true; }
    });
    if (changed && window.history && typeof window.history.replaceState === 'function') {
      window.history.replaceState(null, '', url.pathname + url.search + url.hash);
    }
  } catch (_) {}
})();

const API_BASE = '/api/cloud';

function gbHandoff(dest, token, email, name) {
  var state = (typeof crypto !== 'undefined' && crypto.getRandomValues)
    ? Array.prototype.map.call(crypto.getRandomValues(new Uint8Array(12)), function (x) { return ('0' + x.toString(16)).slice(-2); }).join('')
    : String(Date.now()) + '-' + String(Math.random()).slice(2);
  var ts = Date.now(), h = location.hostname;
  var d = h === 'localhost' || h === '127.0.0.1' ? '' : (h.split('.').length > 2 ? '.' + h.split('.').slice(1).join('.') : '');
  document.cookie = 'gb_sso_state=' + encodeURIComponent(state) + '.' + ts + '; Path=/; SameSite=Lax; Max-Age=60' + (d ? '; Domain=' + d : '') + (location.protocol === 'https:' ? '; Secure' : '');
  var u = new URL(dest, location.origin), p = new URLSearchParams();
  u.search = ''; u.hash = '';
  p.set('gb_token', token || ''); p.set('email', email || ''); p.set('name', name || '');
  p.set('gb_state', state); p.set('gb_ts', String(ts));
  u.hash = p.toString();
  return u.href;
}

async function handleLogin(e) {
  e.preventDefault();
  const btn   = document.getElementById('login-btn');
  const errEl = document.getElementById('login-error');
  const email = document.getElementById('login-email').value.trim();
  const password = document.getElementById('login-password').value;

  btn.textContent = gbT('cloud-auth-signing-in', 'Signing in…');
  btn.disabled = true;
  errEl.style.display = 'none';

  try {
    const res = await fetch(`${API_BASE}/auth/login`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email, password }),
    });
    const data = await res.json();
    if (!res.ok) {
      errEl.textContent = data.detail || data || 'Login failed. Check your credentials.';
      errEl.style.display = 'block';
      return;
    }
    if (data.token) {
      localStorage.setItem('management_token', data.token);
    } else {
      try { localStorage.removeItem('management_token'); } catch (_) {}
    }
    localStorage.setItem('management_email', data.email || email);
    localStorage.setItem('management_name',  data.name  || '');
    if (!data.token) {
      window.location.href = data.workspace_url || (CLOUD_CONFIG.baseUrl + '/dashboard');
      return;
    }
    var loginDest = CLOUD_CONFIG.baseUrl + '/dashboard';
    try {
      var lp = new URLSearchParams();
      ['provider', 'offer', 'plan', 'template'].forEach(function (key) {
        var value = new URLSearchParams(window.location.search).get(key) || '';
        if (value && /^[A-Za-z0-9._:-]{1,80}$/.test(value)) lp.set(key, value);
      });
      if (lp.toString()) loginDest += '?' + lp.toString();
    } catch (_) {   }
    window.location.href = gbHandoff(loginDest, data.token, data.email || email, data.name || '');
  } catch (err) {
    errEl.textContent = gbT('cloud-settings-network-error', 'Network error:') + ' ' + err.message;
    errEl.style.display = 'block';
  } finally {
    btn.textContent = gbT('cloud-auth-sign-in', 'Sign In');
    btn.disabled = false;
  }
}

async function doLogin(e) { return handleLogin(e); }

async function handleSignup(e) {
  e.preventDefault();
  const btn   = document.getElementById('signup-btn');
  const errEl = document.getElementById('signup-error');
  const name  = document.getElementById('signup-name').value.trim();
  const email = document.getElementById('signup-email').value.trim();
  const password = document.getElementById('signup-password').value;
  const botName = document.getElementById('signup-botname').value.trim();
  const plan = document.querySelector('input[name="plan"]:checked')?.value || 'free';

  btn.textContent = gbT('cloud-auth-creating', 'Creating account…');
  btn.disabled = true;
  errEl.style.display = 'none';

  try {
    const res = await fetch(`${API_BASE}/auth/signup`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ email, name, bot_name: botName, password, plan }),
    });
    const data = await res.json();
    if (!res.ok) {
      errEl.textContent = data.detail || data || 'Signup failed.';
      errEl.style.display = 'block';
      return;
    }
    const token = data.token;
    const emailOut = data.account?.email || email;
    if (token) localStorage.setItem('management_token', token);
    else { try { localStorage.removeItem('management_token'); } catch (_) {} }
    localStorage.setItem('management_email', emailOut);
    localStorage.setItem('management_name',  data.account?.name || name);
    localStorage.setItem('management_org_id', data.org_id || '');
    localStorage.setItem('management_bot_id', data.bot_id || '');
    localStorage.setItem('management_bot_name', botName);
    localStorage.setItem('management_plan', data.plan || 'free');
    var offerQuery = '';
    try {
      var publicParams = new URLSearchParams();
      ['provider', 'offer', 'plan', 'template'].forEach(function (key) {
        var value = new URLSearchParams(window.location.search).get(key) || '';
        if (value && /^[A-Za-z0-9._:-]{1,80}$/.test(value)) publicParams.set(key, value);
      });
      if (publicParams.toString()) offerQuery = '?' + publicParams.toString();
    } catch (_) {   }
    const dest = (plan === 'private-cloud' ? '/private-cloud' : '/dashboard') + offerQuery;
    if (!token) {
      window.location.href = data.workspace_url || (CLOUD_CONFIG.baseUrl + dest);
      return;
    }
    window.location.href = gbHandoff(CLOUD_CONFIG.baseUrl + dest, token, emailOut, data.account?.name || name);
  } catch (err) {
    errEl.textContent = gbT('cloud-settings-network-error', 'Network error:') + ' ' + err.message;
    errEl.style.display = 'block';
  } finally {
    btn.textContent = gbT('cloud-create-account', 'Create Account');
    btn.disabled = false;
  }
}

async function doSignup(e) { return handleSignup(e); }

document.addEventListener('DOMContentLoaded', function() {
  var params = new URLSearchParams(window.location.search);
  var presetPlan = params.get('plan');
  if (presetPlan) {
    var presetInput = document.querySelector('input[name="plan"][value="' + presetPlan + '"]');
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
      if (btn) btn.textContent = gbT('cloud-create-account', 'Create Account');
    });
  });
});

function getToken() {
  return localStorage.getItem('management_token');
}

function hasCloudUiSession() {
  try { return /(?:^|;\s*)gb-auth=1(?:;|$)/.test(document.cookie || ''); } catch (_) { return false; }
}
function requireAuth() {
  const token = getToken();
  if (token) return token;
  try { if (/(?:^|;\s*)gb-auth=1(?:;|$)/.test(document.cookie || '')) return 'cookie'; } catch (_) {}
  window.location.href = (window.GB_LOGIN_URL || '/login');
  return null;
}

function doLogout() {
  localStorage.removeItem('management_token');
  localStorage.removeItem('management_email');
  localStorage.removeItem('management_name');
  sessionStorage.setItem('gb-signed-out', 'true');
  window.location.href = '/';
}
