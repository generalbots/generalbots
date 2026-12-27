(function () {
  'use strict';

  var STORAGE_KEY = 'gb-cloud-theme';
  var SHARED_KEY = 'gb-theme';

  function normalizePreference(value) {
    return value === 'light' || value === 'dark' || value === 'system' ? value : 'system';
  }

  function readCookie() {
    try {
      var match = String(document.cookie || '').match(/(?:^|;\s*)gb-theme-pref=([^;]+)/);
      return match ? normalizePreference(decodeURIComponent(match[1])) : '';
    } catch (_) {
      return '';
    }
  }

  function getStoredTheme() {
    try {
      if (window.GBCloudShell && typeof window.GBCloudShell.themePreference === 'function') {
        return normalizePreference(window.GBCloudShell.themePreference());
      }
      var value = localStorage.getItem(SHARED_KEY) || localStorage.getItem(STORAGE_KEY);
      if (value === 'light' || value === 'dark' || value === 'system') return value;
      return readCookie() || 'system';
    } catch (_) {
      return 'system';
    }
  }

  function currentPreference() {
    if (window.GBCloudShell && typeof window.GBCloudShell.applyTheme === 'function') {
      return window.GBCloudShell.applyTheme(getStoredTheme()).preference;
    }
    var root = document.documentElement;
    var pref = getStoredTheme();
    var resolved = pref;
    if (pref === 'system') {
      try {
        resolved = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
      } catch (_) {
        resolved = 'light';
      }
    }
    if (root) {
      root.setAttribute('data-color-scheme', resolved);
      root.setAttribute('data-theme', resolved);
      root.setAttribute('data-theme-preference', pref);
    }
    return pref;
  }

  function syncButtons(pref) {
    var buttons = document.querySelectorAll('.theme-toggle button');
    Array.prototype.forEach.call(buttons, function (btn) {
      var active = (btn.dataset.theme || 'system') === pref;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-checked', active ? 'true' : 'false');
      if (!btn.hasAttribute('role')) btn.setAttribute('role', 'radio');
      btn.setAttribute('tabindex', active ? '0' : '-1');
    });
  }

  function applyTheme(pref) {
    var theme = normalizePreference(pref);
    if (window.GBCloudShell && typeof window.GBCloudShell.applyTheme === 'function') {
      var applied = window.GBCloudShell.applyTheme(theme);
      syncButtons(applied.preference);
      return applied.preference;
    }
    try {
      window.localStorage.setItem(SHARED_KEY, theme);
      window.localStorage.removeItem(STORAGE_KEY);
    } catch (_) { /* storage unavailable */ }
    var result = currentPreference();
    syncButtons(result);
    return result;
  }

  function setupToggle() {
    var groups = document.querySelectorAll('.theme-toggle');
    Array.prototype.forEach.call(groups, function (group) {
      if (!group.hasAttribute('role')) group.setAttribute('role', 'radiogroup');
      var buttons = group.querySelectorAll('button');
      Array.prototype.forEach.call(buttons, function (btn) {
        if (!btn.hasAttribute('role')) btn.setAttribute('role', 'radio');
        btn.addEventListener('click', function () {
          applyTheme(btn.dataset.theme || 'system');
        });
        btn.addEventListener('keydown', function (event) {
          if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft' &&
              event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
          event.preventDefault();
          var list = Array.prototype.slice.call(buttons);
          var index = list.indexOf(btn);
          var delta = event.key === 'ArrowRight' || event.key === 'ArrowDown' ? 1 : -1;
          var next = list[(index + delta + list.length) % list.length];
          if (next) {
            next.focus();
            applyTheme(next.dataset.theme || 'system');
          }
        });
      });
    });
  }

  currentPreference();

  document.addEventListener('DOMContentLoaded', function () {
    setupToggle();
    syncButtons(currentPreference());
  });

  window.addEventListener('gb:cloud-theme-changed', function (event) {
    var pref = event && event.detail && event.detail.preference;
    syncButtons(pref || currentPreference());
  });

  window.gbTheme = { set: applyTheme, get: getStoredTheme, resolve: currentPreference };
})();
