/* #4228 — Cloud portal shell bootstrap.
 * Loaded in <head> on every Cloud page: resolves the OS/user theme and appends
 * the shared identity stylesheets before first paint. Shell behaviour lives in
 * cloud-shell-context.js and cloud-shell-nav.js (loaded next).
 */
(function () {
  'use strict';

  if (window.GBCloudShell && window.GBCloudShell.early) return;
  var api = window.GBCloudShell = window.GBCloudShell || {};
  api.early = true;
  api.THEME_KEY = 'gb-cloud-theme';
  api.WORKSPACE_KEY = 'gb-cloud-workspace';
  api.PROVIDER_KEY = 'gb-cloud-provider';
  api.RAIL_KEY = 'gb-cloud-rail-collapsed';
  api.STORAGE_KEYS = {
    workspace: 'gb-cloud-workspace',
    provider: 'gb-cloud-provider',
    section: 'gb-cloud-section',
    rail: 'gb-cloud-rail-collapsed',
    focus: 'gb-cloud-focus-main'
  };
  api.PROVIDERS = [
    { value: 'generalbots', key: 'cloud-provider-default', fallback: 'General Bots Cloud' },
    { value: 'shared', key: 'cloud-provider-shared', fallback: 'Shared Cloud' },
    { value: 'private-cloud', key: 'cloud-provider-private', fallback: 'Private Cloud' },
    { value: 'byok', key: 'cloud-provider-byok', fallback: 'BYOK' }
  ];
  api.SECTION_KEYS = {
    daily: { key: 'cloud-section-daily', fallback: 'Daily work' },
    subscriptions: { key: 'cloud-section-subscriptions', fallback: 'Subscriptions' },
    account: { key: 'cloud-section-account', fallback: 'Account' },
    provider: { key: 'cloud-section-provider', fallback: 'Provider operations' }
  };
  api.SHARED_STYLES = [
    '/cloud/css/cloud-layout.css',
    '/cloud/css/cloud-components.css',
    '/cloud/css/cloud-forms-utilities.css',
    '/cloud/css/cloud-shell.css'
  ];
  api.storageGet = function (key) {
    try { return window.localStorage.getItem(key) || ''; } catch (_) { return ''; }
  };
  api.storageSet = function (key, value) {
    try { window.localStorage.setItem(key, value); } catch (_) { /* storage unavailable */ }
  };
  api.sessionGet = function (key) {
    try { return window.sessionStorage.getItem(key) || ''; } catch (_) { return ''; }
  };
  api.sessionSet = function (key, value) {
    try { window.sessionStorage.setItem(key, value); } catch (_) { /* storage unavailable */ }
  };
  api.sessionRemove = function (key) {
    try { window.sessionStorage.removeItem(key); } catch (_) { /* storage unavailable */ }
  };
  api.t = function (key, fallback) {
    if (typeof window.gbT === 'function') {
      var value = window.gbT(key, fallback);
      if (value && value !== key) return value;
    }
    return fallback;
  };

  api.resolveTheme = function () {
    var pref = api.storageGet(api.THEME_KEY) || 'system';
    if (pref !== 'light' && pref !== 'dark') pref = 'system';
    var resolved = pref;
    if (pref === 'system') {
      try {
        resolved = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
      } catch (_) {
        resolved = 'light';
      }
    }
    var root = document.documentElement;
    if (root) {
      root.setAttribute('data-color-scheme', resolved);
      root.setAttribute('data-theme', resolved);
      root.setAttribute('data-theme-preference', pref);
    }
    return { preference: pref, resolved: resolved };
  };

  api.applyTheme = function (preference) {
    var pref = preference || 'system';
    if (pref !== 'light' && pref !== 'dark') pref = 'system';
    api.storageSet(api.THEME_KEY, pref);
    var result = api.resolveTheme();
    try {
      window.dispatchEvent(new CustomEvent('gb:cloud-theme-changed', { detail: result }));
    } catch (_) { /* CustomEvent unavailable */ }
    return result;
  };

  function watchSystemTheme() {
    try {
      var query = window.matchMedia('(prefers-color-scheme: dark)');
      var handler = function () {
        if ((api.storageGet(api.THEME_KEY) || 'system') === 'system') {
          api.resolveTheme();
          try {
            window.dispatchEvent(new CustomEvent('gb:cloud-theme-changed', { detail: api.resolveTheme() }));
          } catch (_) { /* CustomEvent unavailable */ }
        }
      };
      if (query && query.addEventListener) query.addEventListener('change', handler);
      else if (query && query.addListener) query.addListener(handler);
    } catch (_) { /* matchMedia unavailable */ }
  }

  function loadStylesheets() {
    var head = document.head;
    if (!head) return;
    api.SHARED_STYLES.forEach(function (href) {
      var existing = Array.prototype.some.call(head.querySelectorAll('link[rel="stylesheet"]'), function (link) {
        try {
          return new URL(link.getAttribute('href') || '', window.location.href).pathname === href;
        } catch (_) {
          return false;
        }
      });
      if (existing) return;
      var link = document.createElement('link');
      link.rel = 'stylesheet';
      link.href = href;
      link.setAttribute('data-cloud-shell', '');
      head.appendChild(link);
    });
  }

  api.resolveTheme();
  watchSystemTheme();
  loadStylesheets();

  function markPage() {
    if (document.body) document.body.classList.add('cloud-page');
  }
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', markPage, { once: true });
  } else {
    markPage();
  }
})();
