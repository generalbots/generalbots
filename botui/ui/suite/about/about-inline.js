if (window.CSSLoader && typeof window.CSSLoader.loadMultiple === "function") {
  window.CSSLoader.loadMultiple(['/suite/about/about.css']);
}

(function () {
  window.GBAboutState = window.GBAboutState || {
    config: null,
    version: '',
    versionError: false,
    buildError: false,
    loaded: false
  };

  function escapeHtml(value) {
    return String(value === null || value === undefined ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function t(key, fallback, params) {
    var value = typeof window.gbT === 'function'
      ? window.gbT(key, fallback, params)
      : fallback;
    if (!params) return value;
    Object.keys(params).forEach(function (name) {
      value = String(value).replace(
        new RegExp('\\{\\s*\\$?' + name + '\\s*\\}', 'g'),
        String(params[name])
      );
    });
    return value;
  }

  function usable(value) {
    if (value === null || value === undefined) return false;
    var text = String(value).trim();
    return text.length > 0 && text.toLowerCase() !== 'unknown';
  }

  // #3363 — a version resource always exists in a packaged build, so "Unknown
  // version" must not be the end state. Resolve in priority order: the server
  // build manifest, the shell's update module, the packaged app version, then
  // a meta tag injected by the packager. Only when all are missing does the
  // panel say the version is unavailable (and say why).
  function resolveVersion(config) {
    if (config && usable(config.version)) return Promise.resolve(String(config.version).trim());
    var meta = document.querySelector('meta[name="gb-version"]');
    if (meta && usable(meta.content)) return Promise.resolve(String(meta.content).trim());
    if (window.GBUpdate && usable(window.GBUpdate.version)) {
      return Promise.resolve(String(window.GBUpdate.version).trim());
    }
    var internals = window.__TAURI_INTERNALS__;
    if (internals && typeof internals.invoke === 'function') {
      return internals.invoke('plugin:app|version')
        .then(function (value) { return usable(value) ? String(value).trim() : null; })
        .catch(function () { return null; });
    }
    return Promise.resolve(null);
  }

  async function loadAboutData() {
    var versionEl = document.getElementById('about-version');
    var config = null;
    var buildError = false;
    try {
      var response = await fetch('/api/product', { cache: 'no-store' });
      if (!response.ok) throw new Error('HTTP ' + response.status);
      config = await response.json();
    } catch (e) {
      buildError = true;
      console.warn('Failed to load product config:', e);
    }

    var version = await resolveVersion(config);
    if (versionEl) {
      if (version) {
        versionEl.textContent = version;
        versionEl.removeAttribute('data-i18n');
      } else {
        versionEl.textContent = t('about-version-unavailable', 'Version unavailable — the service did not report one.');
      }
    }
    if (window.GBAboutState) {
      window.GBAboutState.config = config;
      window.GBAboutState.version = version || '';
      window.GBAboutState.versionError = !version;
      window.GBAboutState.buildError = buildError;
      window.GBAboutState.loaded = true;
    }
    document.dispatchEvent(new CustomEvent('gb-about-loaded', {
      detail: { config: config, version: version || '', buildError: buildError }
    }));

    var buildEl = document.getElementById('about-build');
    if (buildEl) {
      var details = [];
      if (config) {
        if (usable(config.build_date)) {
          details.push(t('about-built-date', 'Built {date}', { date: config.build_date }));
        }
        if (usable(config.commit)) {
          details.push(t('about-commit', 'commit {hash}', { hash: config.commit }));
        }
      }
      if (details.length) {
        buildEl.textContent = details.join(' · ');
        buildEl.hidden = false;
      } else {
        buildEl.textContent = '';
        buildEl.hidden = true;
      }
    }

    if (!config) return;

    var nameEl = document.getElementById('about-product-name');
    if (nameEl) nameEl.textContent = config.name || 'General Bots';

    var compiledContainer = document.getElementById('compiled-features');
    if (compiledContainer && config.compiled_features) {
      compiledContainer.innerHTML = config.compiled_features
        .sort()
        .map(function (f) { return '<span class="feature-badge enabled">' + escapeHtml(f) + '</span>'; })
        .join('');
    }

    var enabledContainer = document.getElementById('enabled-apps');
    if (enabledContainer && config.apps) {
      enabledContainer.innerHTML = config.apps
        .sort()
        .map(function (a) { return '<span class="feature-badge active">' + escapeHtml(a) + '</span>'; })
        .join('');
    }

    var disabledContainer = document.getElementById('disabled-features');
    if (disabledContainer && config.compiled_features && config.apps) {
      var compiled = new Set(config.compiled_features);
      var enabled = new Set(config.apps.map(function (a) { return a.toLowerCase(); }));
      var disabled = Array.from(compiled).filter(function (f) { return !enabled.has(f.toLowerCase()); });

      if (disabled.length > 0) {
        disabledContainer.innerHTML = disabled
          .sort()
          .map(function (f) { return '<span class="feature-badge disabled">' + escapeHtml(f) + '</span>'; })
          .join('');
      } else {
        disabledContainer.innerHTML = '<span class="text-muted">' + escapeHtml(t('about-all-features-enabled', 'All compiled features are enabled')) + '</span>';
      }
    }

    var copyrightEl = document.getElementById('about-copyright');
    if (copyrightEl) {
      copyrightEl.textContent = config.copyright || t('about-copyright', '© 2026 General Bots. All rights reserved.');
    }
  }

  window.GBAboutLoad = loadAboutData;
  loadAboutData();
  window.addEventListener('localeChanged', loadAboutData);
})();

(function bindFeatureTreeFallback() {
  const img = document.getElementById('about-feature-tree');
  if (!img) return;
  img.addEventListener('error', function () {
    const fallback = document.createElement('p');
    fallback.className = 'text-muted';
    fallback.setAttribute('data-i18n', 'about-dependency-tree-missing');
    fallback.textContent = window.gbT
      ? window.gbT('about-dependency-tree-missing', 'Dependency tree not available')
      : 'Dependency tree not available';
    img.replaceWith(fallback);
  });
})();

(function bindLicensingDisclosure() {
  var section = document.querySelector('.gb-license-disclosure');
  if (!section) return;
  function refresh() {
    Array.prototype.forEach.call(section.querySelectorAll('[data-i18n]'), function (node) {
      var key = node.getAttribute('data-i18n');
      var fallback = node.dataset.i18nFallback || node.textContent;
      node.dataset.i18nFallback = fallback;
      if (window.gbT) node.textContent = window.gbT(key, fallback);
    });
  }
  refresh();
  window.addEventListener('localeChanged', refresh);
})();
