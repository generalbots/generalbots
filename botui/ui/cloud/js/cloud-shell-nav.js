/* #4228 — Cloud portal shell navigation, drawer, collapse and lifecycle. */
(function () {
  'use strict';

  var api = window.GBCloudShell;
  if (!api || !api._contextReady || api._navReady) return;
  api._navReady = true;
  var state = api._state;
  var t = api.t;

  function renderNavError() {
    var region = state.region;
    if (!region) return;
    region.innerHTML = '<div class="cloud-rail-error" role="alert">' +
      '<span data-i18n="cloud-nav-load-failed">Navigation could not be loaded.</span>' +
      '<button type="button" data-cloud-nav-retry data-i18n="cloud-retry-load">Retry</button></div>';
    var retry = region.querySelector('[data-cloud-nav-retry]');
    if (retry) {
      retry.addEventListener('click', function () {
        state.navPromise = null;
        // Keep focus in the rail while replacing the retry control. A slow
        // response must not steal it back if the user moved elsewhere.
        if (document.activeElement === retry) {
          region.setAttribute('tabindex', '-1');
          region.focus();
        }
        region.innerHTML = api.skeletonMarkup();
        api.loadNav().then(function () {
          if (document.activeElement !== region) return;
          var current = region.querySelector('[aria-current="page"]');
          var target = current && current.offsetWidth ? current : focusableElements(region)[0];
          if (target) target.focus();
        });
      });
    }
    if (window.i18n && typeof window.i18n.translatePage === 'function') window.i18n.translatePage(region);
  }

  api.loadNav = function () {
    if (state.navPromise) return state.navPromise;
    var region = state.region;
    if (!region) return Promise.resolve();
    state.navPromise = fetch('/cloud/partials/sidebar.html', {
      credentials: 'same-origin',
      headers: { 'X-Requested-With': 'XMLHttpRequest' }
    }).then(function (res) {
      if (!res.ok) throw new Error('HTTP ' + res.status);
      return res.text();
    }).then(function (html) {
      if (!html || !html.trim()) throw new Error('empty navigation fragment');
      if (/<(?:!doctype|html|head|body)(?:\s|>)/i.test(html)) {
        throw new Error('expected a navigation fragment, received a document');
      }
      var temp = document.createElement('div');
      temp.innerHTML = html;
      if (temp.querySelectorAll('.mgmt-nav.cloud-nav').length !== 1 ||
          !temp.querySelector('.mgmt-nav.cloud-nav a.mgmt-nav-link[href]') ||
          temp.querySelector('main, .cloud-shell')) {
        throw new Error('invalid navigation fragment');
      }
      Array.prototype.forEach.call(temp.querySelectorAll('script'), function (script) { script.remove(); });
      region.textContent = '';
      while (temp.firstChild) region.appendChild(temp.firstChild);
      state.navLoaded = true;
      document.body.classList.remove('has-shell-error');
      Array.prototype.forEach.call(region.querySelectorAll('.mgmt-nav-link'), function (link) {
        link.setAttribute('data-cloud-nav-link', '');
        link.addEventListener('click', function () { api.closeDrawer(false); });
      });
      api.syncActive();
      if (window.i18n && typeof window.i18n.translatePage === 'function') window.i18n.translatePage(region);
      api.announce(t('cloud-navigation-announcement', 'Navigation loaded'));
      window.dispatchEvent(new CustomEvent('gb:cloud-shell-ready'));
    }).catch(function (error) {
      state.navPromise = null;
      state.navLoaded = false;
      document.body.classList.add('has-shell-error');
      renderNavError();
      if (window.gbLogError) window.gbLogError(error, 'cloud-shell nav');
      else if (window.console && window.console.error) window.console.error('cloud-shell nav', error);
    });
    return state.navPromise;
  };

  api.syncActive = function () {
    if (!state.rail) return;
    var path = window.location.pathname || '/';
    var normalized = path.length > 1 ? path.replace(/\/+$/, '') : path;
    var links = state.rail.querySelectorAll('.mgmt-nav-link[href]');
    var best = null;
    var bestLength = -1;
    Array.prototype.forEach.call(links, function (link) {
      var href = link.getAttribute('href') || '';
      if (!href || href.charAt(0) === '#') return;
      var linkPath;
      try { linkPath = new URL(href, window.location.href).pathname; } catch (_) { return; }
      if (linkPath.length > 1) linkPath = linkPath.replace(/\/+$/, '');
      var match = normalized === linkPath || (linkPath !== '/' && normalized.indexOf(linkPath + '/') === 0);
      if (match && linkPath.length > bestLength) {
        best = link;
        bestLength = linkPath.length;
      }
    });
    Array.prototype.forEach.call(links, function (link) {
      if (link === best) {
        link.classList.add('active');
        link.setAttribute('aria-current', 'page');
      } else {
        link.classList.remove('active');
        link.removeAttribute('aria-current');
      }
    });
    state.context.section = api.sectionForPath(normalized);
    api.storageSet(api.STORAGE_KEYS.section, state.context.section);
    api.refreshContextLabels();
  };

  function focusableElements(container) {
    if (!container) return [];
    var nodes = container.querySelectorAll('a[href], button:not([disabled]), select:not([disabled]), input:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])');
    return Array.prototype.filter.call(nodes, function (el) {
      if (el.hidden || el.getAttribute('aria-hidden') === 'true') return false;
      if (el.closest('[hidden]')) return false;
      try {
        if (el.getClientRects && el.getClientRects().length === 0) return false;
      } catch (_) { /* layout probe unavailable */ }
      return true;
    });
  }

  api.openDrawer = function () {
    var shell = state.shell;
    if (!shell || shell.classList.contains('is-drawer-open')) return;
    state.lastFocus = state.menuButton && document.contains(state.menuButton)
      ? state.menuButton : document.activeElement;
    shell.classList.add('is-drawer-open');
    // Expose the temporary mobile navigation surface as a modal dialog while
    // it owns focus. Restore the navigation landmark when it closes.
    if (state.rail) {
      state.rail.setAttribute('role', 'dialog');
      state.rail.setAttribute('aria-modal', 'true');
    }
    if (state.backdrop) state.backdrop.hidden = false;
    if (state.menuButton) state.menuButton.setAttribute('aria-expanded', 'true');
    if (state.main) state.main.setAttribute('inert', '');
    document.documentElement.style.overflow = 'hidden';
    var items = focusableElements(state.rail);
    var target = items.length ? items[0] : state.rail;
    if (target && target.focus) target.focus();
    api.announce(t('cloud-navigation', 'Navigation'));
  };

  api.closeDrawer = function (restoreFocus) {
    var shell = state.shell;
    if (!shell || !shell.classList.contains('is-drawer-open')) return;
    shell.classList.remove('is-drawer-open');
    if (state.rail) {
      state.rail.setAttribute('role', 'navigation');
      state.rail.removeAttribute('aria-modal');
    }
    if (state.backdrop) state.backdrop.hidden = true;
    if (state.menuButton) state.menuButton.setAttribute('aria-expanded', 'false');
    if (state.main) state.main.removeAttribute('inert');
    document.documentElement.style.overflow = '';
    if (restoreFocus !== false) {
      var target = state.lastFocus && document.contains(state.lastFocus) ? state.lastFocus : state.menuButton;
      if (target && target.focus) target.focus();
    }
    state.lastFocus = null;
  };

  function trapFocus(event) {
    var items = focusableElements(state.rail);
    if (!items.length) {
      event.preventDefault();
      return;
    }
    var first = items[0];
    var last = items[items.length - 1];
    if (items.indexOf(document.activeElement) === -1) {
      event.preventDefault();
      first.focus();
    } else if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  }

  function setupDrawer() {
    if (state.menuButton) {
      state.menuButton.addEventListener('click', function () {
        if (state.shell.classList.contains('is-drawer-open')) api.closeDrawer(true);
        else api.openDrawer();
      });
    }
    var close = state.rail.querySelector('.cloud-rail-close');
    if (close) close.addEventListener('click', function () { api.closeDrawer(true); });
    if (state.backdrop) state.backdrop.addEventListener('click', function () { api.closeDrawer(true); });
    document.addEventListener('keydown', function (event) {
      if (!state.shell || !state.shell.classList.contains('is-drawer-open')) return;
      if (event.key === 'Escape' || event.key === 'Esc') {
        event.preventDefault();
        api.closeDrawer(true);
      } else if (event.key === 'Tab') {
        trapFocus(event);
      }
    });
    try {
      var query = window.matchMedia('(max-width: 48rem)');
      var onChange = function () { if (!query.matches) api.closeDrawer(false); };
      if (query && query.addEventListener) query.addEventListener('change', onChange);
      else if (query && query.addListener) query.addListener(onChange);
    } catch (_) { /* matchMedia unavailable */ }
    function restoreNavigation() {
      // On mobile the active link is hidden once the drawer closes. Return
      // to the menu only if we actually closed it, leaving other focus alone.
      var mobile = !!(state.menuButton && state.menuButton.offsetWidth);
      api.closeDrawer(mobile);
      api.syncActive();
      if (mobile) return;
      var active = state.rail.querySelector('[aria-current="page"]');
      if (active && active.offsetWidth && active.focus) {
        active.focus();
      } else if (document.activeElement === document.body && state.main) {
        // Restricted routes may have no visible link for this member.
        state.main.focus();
      }
    }
    window.addEventListener('popstate', restoreNavigation);
    window.addEventListener('pageshow', function (event) {
      if (event.persisted) restoreNavigation();
    });
  }

  function setupCollapse() {
    var button = state.collapseButton;
    var shell = state.shell;
    if (!button || !shell) return;
    function apply(collapsed, persist) {
      shell.classList.toggle('is-collapsed', collapsed);
      button.setAttribute('aria-expanded', collapsed ? 'false' : 'true');
      var key = collapsed ? 'cloud-rail-expand' : 'cloud-rail-collapse';
      var fallback = collapsed ? 'Expand navigation' : 'Collapse navigation';
      button.setAttribute('aria-label', t(key, fallback));
      button.setAttribute('data-i18n-aria-label', key);
      button.title = t(key, fallback);
      if (persist) api.storageSet(api.STORAGE_KEYS.rail, collapsed ? '1' : '0');
    }
    state.setCollapsed = apply;
    apply(api.storageGet(api.STORAGE_KEYS.rail) === '1', false);
    button.addEventListener('click', function () {
      apply(!shell.classList.contains('is-collapsed'), true);
    });
  }

  function setupNavigationFocus() {
    document.addEventListener('click', function (event) {
      var anchor = event.target && event.target.closest ? event.target.closest('a[href]') : null;
      if (!anchor) return;
      if (event.defaultPrevented || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      var href = anchor.getAttribute('href') || '';
      if (!href || href.charAt(0) === '#' || /^(mailto:|tel:|javascript:)/i.test(href)) return;
      var target = anchor.getAttribute('target');
      if (target && target !== '_self') return;
      var url;
      try { url = new URL(href, window.location.href); } catch (_) { return; }
      if (url.origin !== window.location.origin) return;
      if (url.pathname === window.location.pathname && url.search === window.location.search && url.hash) return;
      api.sessionSet(api.STORAGE_KEYS.focus, '1');
    });
  }

  function buildShell() {
    var main = document.querySelector('main.mgmt-main');
    if (!main) return null;
    state.main = main;
    main.id = main.id || 'cloud-main';
    main.setAttribute('tabindex', '-1');
    var shell = document.querySelector('.mgmt-shell.cloud-shell');
    if (!shell) {
      shell = document.createElement('div');
      shell.className = 'mgmt-shell cloud-shell';
      main.parentNode.insertBefore(shell, main);
      shell.appendChild(main);
    }
    state.shell = shell;
    if (!document.querySelector('.cloud-skip-link')) {
      var skip = document.createElement('a');
      skip.className = 'cloud-skip-link';
      skip.href = '#' + main.id;
      skip.textContent = t('cloud-skip-to-content', 'Skip to content');
      skip.setAttribute('data-i18n', 'cloud-skip-to-content');
      shell.parentNode.insertBefore(skip, shell);
    }
    var rail = document.getElementById('mgmt-sidebar');
    if (!rail) {
      rail = document.createElement('nav');
      rail.className = 'mgmt-sidebar cloud-rail';
      rail.id = 'mgmt-sidebar';
      rail.setAttribute('aria-label', t('cloud-navigation', 'Navigation'));
      rail.setAttribute('data-i18n-aria-label', 'cloud-navigation');
      rail.innerHTML = api.railMarkup();
      shell.insertBefore(rail, main);
    } else {
      rail.classList.add('cloud-rail');
      if (!rail.querySelector('[data-cloud-rail-content]')) rail.innerHTML = api.railMarkup();
    }
    state.rail = rail;
    rail.setAttribute('role', 'navigation');
    state.region = rail.querySelector('[data-cloud-rail-content]');
    state.collapseButton = rail.querySelector('.cloud-rail-collapse');
    if (state.collapseButton) {
      state.collapseButton.setAttribute('aria-label', t('cloud-rail-collapse', 'Collapse navigation'));
      state.collapseButton.setAttribute('data-i18n-aria-label', 'cloud-rail-collapse');
    }
    var backdrop = shell.querySelector('.cloud-drawer-backdrop');
    if (!backdrop) {
      backdrop = document.createElement('div');
      backdrop.className = 'cloud-drawer-backdrop';
      backdrop.hidden = true;
      backdrop.setAttribute('data-cloud-drawer-backdrop', '');
      shell.appendChild(backdrop);
    }
    state.backdrop = backdrop;
    api.readContext();
    api.enhanceTopbar(main);
    setupCollapse();
    setupDrawer();
    setupNavigationFocus();
    var status = document.createElement('p');
    status.id = 'cloud-status';
    status.className = 'cloud-status';
    status.setAttribute('role', 'status');
    status.setAttribute('aria-live', 'polite');
    main.appendChild(status);
    if (api.sessionGet(api.STORAGE_KEYS.focus) === '1' && !window.location.hash) {
      api.sessionRemove(api.STORAGE_KEYS.focus);
      main.focus({ preventScroll: true });
      api.announce(t('cloud-page-announcement', 'Page loaded'));
    } else {
      api.sessionRemove(api.STORAGE_KEYS.focus);
    }
    return api.loadNav();
  }

  api.init = function () {
    if (state.promise) return state.promise;
    state.promise = Promise.resolve().then(function () {
      document.body.classList.add('cloud-page');
      return buildShell();
    }).then(function () { return true; }).catch(function (error) {
      document.body.classList.add('cloud-page', 'has-shell-error');
      if (window.gbLogError) window.gbLogError(error, 'cloud-shell init');
      else if (window.console && window.console.error) window.console.error('cloud-shell init', error);
      return false;
    });
    return state.promise;
  };

  api.getContext = function () {
    return {
      workspace: state.context.workspace,
      provider: state.context.provider,
      section: state.context.section,
      primaryAction: state.context.primaryAction
    };
  };

  api.setContext = function (next) {
    if (!next || typeof next !== 'object') return;
    if (next.workspace) {
      state.context.workspace = String(next.workspace);
      api.storageSet(api.STORAGE_KEYS.workspace, state.context.workspace);
      api.fillWorkspaceOptions();
    }
    if (next.provider) {
      state.context.provider = String(next.provider);
      api.storageSet(api.STORAGE_KEYS.provider, state.context.provider);
      api.fillProviderOptions();
    }
    api.emitContextChange();
  };

  document.addEventListener('localeChanged', function () {
    api.refreshContextLabels();
    if (state.setCollapsed && state.shell) {
      state.setCollapsed(state.shell.classList.contains('is-collapsed'), false);
    }
  });
  window.addEventListener('load', function () { api.refreshContextLabels(); });

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', function () {
      if (!state.promise && document.querySelector('main.mgmt-main')) api.init();
    }, { once: true });
  } else if (!state.promise && document.querySelector('main.mgmt-main')) {
    api.init();
  }
})();
