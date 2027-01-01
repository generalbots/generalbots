function onActivateClick() {
  if (isAuthenticated()) {
    submitCalculator();
  } else {
    openEmbeddedSignup();
  }
}

function openEmbeddedSignup() {
  switchEmbeddedAuth('signup');
}

function switchEmbeddedAuth(mode) {
  var loginBase = window.GB_LOGIN_URL || '/login';
  var path = mode === 'signup' ? '/signup?embedded=1' : '/login?embedded=1';
  var iframe = document.getElementById('signup-iframe');
  if (!iframe) return;
  var title = document.getElementById('signup-modal-title');
  var modal = document.getElementById('signup-modal');
  if (!modal || !title) return;
  var signup = mode === 'signup';
  var key = signup ? 'cloud-store-create-account' : 'cloud-checkout-signin';
  var fallback = signup ? 'Create Free Account' : 'Sign in';
  var label = window.gbT ? window.gbT(key, fallback) : fallback;
  title.setAttribute('data-i18n', key);
  title.textContent = label;
  iframe.setAttribute('data-i18n-title', key);
  iframe.title = label;
  modal.querySelector('.store-auth-switch').hidden = !signup;
  var extra = window.GBCloudHx ? window.GBCloudHx.publicAuthSearch(window.location.search) : '';
  if (extra) path += '&' + extra.slice(1);
  iframe.src = loginBase + path + '&redirect=' + encodeURIComponent(window.location.origin + '/dashboard');
  if (!modal.open) modal.showModal();
  else modal.querySelector('.mgmt-modal-close').focus();
}

function closeEmbeddedSignup() {
  var modal = document.getElementById('signup-modal');
  if (modal && modal.open) modal.close();
}

var storeAuthDialog = document.getElementById('signup-modal');
if (storeAuthDialog) {
  storeAuthDialog.addEventListener('close', function () {
    if (!storeAuthDialog.open) document.getElementById('signup-iframe').src = 'about:blank';
  });
  storeAuthDialog.addEventListener('click', function (event) {
    if (event.target !== storeAuthDialog) return;
    var rect = storeAuthDialog.getBoundingClientRect();
    if (event.clientX < rect.left || event.clientX > rect.right ||
        event.clientY < rect.top || event.clientY > rect.bottom) closeEmbeddedSignup();
  });
}

function gbTrustedLoginOrigin(origin) {
  var allowed = [window.location.origin];
  try { if (window.GB_LOGIN_URL) allowed.push(new URL(window.GB_LOGIN_URL, window.location.origin).origin); } catch (_) {}
  return allowed.indexOf(origin) !== -1;
}
function gbConsumeSso(state, ts) {
  var raw = null, h = location.hostname;
  try { document.cookie.split(';').forEach(function (c) { c = c.trim(); if (c.indexOf('gb_sso_state=') === 0) raw = c.slice(13); }); } catch (_) {}
  var d = h === 'localhost' || h === '127.0.0.1' ? '' : (h.split('.').length > 2 ? '.' + h.split('.').slice(1).join('.') : '');
  document.cookie = 'gb_sso_state=; Path=/; SameSite=Lax; Max-Age=-1' + (d ? '; Domain=' + d : '') + (location.protocol === 'https:' ? '; Secure' : '');
  if (!raw || !state || !/^\d{10,15}$/.test(String(ts))) return false;
  var t = Number(ts), now = Date.now();
  if (now - t > 60000 || t - now > 5000) return false;
  try { var p = decodeURIComponent(raw).split('.'); return p.length === 2 && p[0] === state && p[1] === String(ts); } catch (_) { return false; }
}
window.addEventListener('message', function (event) {
  var data = event.data;
  if (!data || data.type !== 'GB_AUTH_SUCCESS') return;
  if (!gbTrustedLoginOrigin(event.origin)) return;
  if (data.state && !gbConsumeSso(data.state, data.ts)) return;
  if (data.token) {
    localStorage.setItem('management_token', data.token);
  }
  if (data.email) localStorage.setItem('management_email', data.email);
  if (data.name) localStorage.setItem('management_name', data.name);
  closeEmbeddedSignup();
  window.location.href = '/dashboard';
});
