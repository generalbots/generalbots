/* Shared login/signup theme boot: light/dark/system in gb-theme, before paint. */
(function () {
  'use strict';
  var KEY = 'gb-theme';
  var LEGACY = 'gb-login-theme';
  var root = document.documentElement;
  var media = window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;

  function valid(value) {
    return value === 'light' || value === 'dark' || value === 'system' ? value : null;
  }
  function readPreference() {
    try {
      var value = valid(localStorage.getItem(KEY)) || valid(localStorage.getItem(LEGACY));
      if (value) return value;
    } catch (error) { /* storage unavailable */ }
    return 'system';
  }
  function resolvedScheme(preference) {
    if (preference === 'light' || preference === 'dark') return preference;
    return media && media.matches ? 'dark' : 'light';
  }
  function updateButton(scheme, preference) {
    var button = document.getElementById('theme-btn');
    if (!button) return;
    button.setAttribute('aria-pressed', scheme === 'dark' ? 'true' : 'false');
    button.setAttribute('data-theme-preference', preference);
  }
  function apply(preference, persist) {
    preference = valid(preference) || 'system';
    var scheme = resolvedScheme(preference);
    root.setAttribute('data-color-scheme', scheme);
    root.setAttribute('data-theme-preference', preference);
    root.style.colorScheme = scheme;
    if (persist) {
      try {
        localStorage.setItem(KEY, preference);
        localStorage.removeItem(LEGACY);
      } catch (error) { /* storage unavailable */ }
    }
    updateButton(scheme, preference);
  }
  window.toggleTheme = function () {
    var current = resolvedScheme(readPreference());
    apply(current === 'dark' ? 'light' : 'dark', true);
  };
  function systemChanged() {
    if (readPreference() === 'system') apply('system', false);
  }
  if (media) {
    if (media.addEventListener) media.addEventListener('change', systemChanged);
    else if (media.addListener) media.addListener(systemChanged);
  }
  window.addEventListener('storage', function (event) {
    if (event.key === KEY || event.key === null) apply(readPreference(), false);
  });
  apply(readPreference(), false);
  document.addEventListener('DOMContentLoaded', function () { apply(readPreference(), false); });
})();
