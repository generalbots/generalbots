(function() {
  var STORAGE_KEY = 'gb-cloud-theme';

  function getStoredTheme() {
    return localStorage.getItem(STORAGE_KEY);
  }

  function applyTheme(theme) {
    var root = document.documentElement;
    if (theme === 'system' || !theme) {
      root.removeAttribute('data-theme');
    } else {
      root.setAttribute('data-theme', theme);
    }
    document.querySelectorAll('.theme-toggle button').forEach(function(btn) {
      btn.classList.toggle('active', btn.dataset.theme === (theme || 'system'));
    });
  }

  function setTheme(theme) {
    localStorage.setItem(STORAGE_KEY, theme);
    applyTheme(theme);
  }

  applyTheme(getStoredTheme());

  document.addEventListener('DOMContentLoaded', function() {
    applyTheme(getStoredTheme());

    document.querySelectorAll('.theme-toggle button').forEach(function(btn) {
      btn.addEventListener('click', function() {
        setTheme(btn.dataset.theme);
      });
    });
  });

  window.gbTheme = { set: setTheme, get: getStoredTheme };
})();
