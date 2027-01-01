/* #4228 — Cloud portal shell context: workspace, provider, section, primary action. */
(function () {
  'use strict';

  var api = window.GBCloudShell;
  if (!api || api._contextReady) return;
  api._contextReady = true;
  var state = api._state = api._state || {
    promise: null, shell: null, main: null, rail: null, region: null,
    menuButton: null, collapseButton: null, backdrop: null,
    workspaceSelect: null, providerSelect: null, breadcrumbSection: null,
    breadcrumbCurrent: null, titleEl: null, navPromise: null, navLoaded: false,
    lastFocus: null, workspaces: [], setCollapsed: null,
    context: { workspace: 'default', provider: 'generalbots', section: 'daily', primaryAction: null }
  };
  var t = api.t;

  api.sectionForPath = function (path) {
    var p = path || '/';
    if (/^\/admin(\/authentication)?(\/|$)/.test(p)) return 'admin';
    if (/^\/(machines|store\/(machines|compute|gpu|storage|comms))(\/|$)/.test(p) ||
        /^\/(provider|providers|admin\/providers|saas-providers)(\/|$)/.test(p)) return 'provider';
    if (/^\/(offers|plans|private-cloud|invoices|payment-cards|vouchers|checkout|success|cancel)(\/|$)/.test(p)) return 'subscriptions';
    if (/^\/(organizations|profile|settings|migrations)(\/|$)/.test(p)) return 'account';
    return 'daily';
  };

  function defaultPrimaryAction() {
    var p = window.location.pathname || '/';
    if (p === '/' || p === '/index.html') return { href: '/signup', key: 'cloud-create-account', fallback: 'Create account' };
    if (p === '/plans') return { href: '/store', key: 'cloud-browse-store', fallback: 'Browse Store' };
    if (p === '/private-cloud') return { href: '/dashboard', key: 'cloud-dashboard-title', fallback: 'Dashboard' };
    if (p === '/migrations') return { href: '/dashboard', key: 'cloud-dashboard-title', fallback: 'Dashboard' };
    if (p === '/offers') return { href: '/plans', key: 'cloud-plan-see-plans', fallback: 'See Plans' };
    return { href: '/store', key: 'cloud-add-service', fallback: '+ Add Service' };
  }

  api.readContext = function () {
    var params = new URLSearchParams(window.location.search || '');
    var workspace = params.get('workspace') || api.storageGet(api.STORAGE_KEYS.workspace) || 'default';
    var provider = params.get('provider') || api.storageGet(api.STORAGE_KEYS.provider) || 'generalbots';
    if (params.get('workspace')) api.storageSet(api.STORAGE_KEYS.workspace, workspace);
    if (params.get('provider')) api.storageSet(api.STORAGE_KEYS.provider, provider);
    state.context = {
      workspace: workspace,
      provider: provider,
      section: api.sectionForPath(window.location.pathname),
      primaryAction: null
    };
    api.storageSet(api.STORAGE_KEYS.section, state.context.section);
    return state.context;
  };

  api.announce = function (message) {
    var status = document.getElementById('cloud-status');
    if (!status && state.main) {
      status = document.createElement('p');
      status.id = 'cloud-status';
      status.className = 'cloud-status';
      status.setAttribute('role', 'status');
      status.setAttribute('aria-live', 'polite');
      state.main.appendChild(status);
    }
    if (status) status.textContent = message || '';
  };

  api.skeletonMarkup = function () {
    return '<div class="cloud-rail-loading" role="status" aria-live="polite">' +
      '<span data-i18n="cloud-nav-loading">Loading navigation…</span>' +
      '<span class="cloud-skeleton-line" aria-hidden="true"></span>' +
      '<span class="cloud-skeleton-line" aria-hidden="true"></span>' +
      '<span class="cloud-skeleton-line" aria-hidden="true"></span></div>';
  };

  api.railMarkup = function () {
    return '<div class="cloud-rail-head">' +
      '<a href="/dashboard" class="cloud-rail-brand" aria-label="General Bots Cloud">' +
      '<img src="/cloud/images/logo-square.svg" alt="" width="32" height="32">' +
      '<span class="cloud-rail-brand-text"><strong>General Bots</strong><small>' + t('cloud-brand-name', 'Cloud') + '</small></span></a>' +
      '<button type="button" class="cloud-rail-collapse" aria-controls="mgmt-sidebar" aria-expanded="true">' +
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><path d="M15 18l-6-6 6-6"/></svg>' +
      '</button>' +
      '<button type="button" class="cloud-rail-close" aria-label="Close navigation" data-i18n-aria-label="cloud-close-navigation">' +
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>' +
      '</button></div>' +
      '<div class="cloud-rail-region" data-cloud-rail-content>' + api.skeletonMarkup() + '</div>';
  };

  function buildBreadcrumb() {
    var nav = document.createElement('nav');
    nav.className = 'cloud-breadcrumb';
    nav.setAttribute('aria-label', t('cloud-breadcrumb-label', 'Breadcrumb'));
    nav.setAttribute('data-i18n-aria-label', 'cloud-breadcrumb-label');
    var home = document.createElement('a');
    home.href = '/dashboard';
    home.textContent = t('cloud-brand-name', 'Cloud');
    home.setAttribute('data-i18n', 'cloud-portal-title');
    nav.appendChild(home);
    function sep() {
      var node = document.createElement('span');
      node.setAttribute('aria-hidden', 'true');
      node.textContent = '/';
      nav.appendChild(node);
    }
    sep();
    var section = document.createElement('span');
    section.setAttribute('data-cloud-section', '');
    nav.appendChild(section);
    sep();
    var current = document.createElement('span');
    current.setAttribute('data-cloud-current', '');
    current.setAttribute('aria-current', 'page');
    nav.appendChild(current);
    state.breadcrumbSection = section;
    state.breadcrumbCurrent = current;
    return nav;
  }

  function makeSelectField(id, labelKey, labelFallback, select) {
    var field = document.createElement('div');
    field.className = 'cloud-select-field';
    var label = document.createElement('label');
    label.setAttribute('for', id);
    label.setAttribute('data-i18n', labelKey);
    label.textContent = labelFallback;
    select.id = id;
    select.setAttribute('data-i18n-aria-label', labelKey);
    select.setAttribute('aria-label', t(labelKey, labelFallback));
    field.appendChild(label);
    field.appendChild(select);
    return field;
  }

  api.emitContextChange = function () {
    state.context.section = api.sectionForPath(window.location.pathname);
    api.storageSet(api.STORAGE_KEYS.section, state.context.section);
    try {
      window.dispatchEvent(new CustomEvent('gb:cloud-context-change', {
        detail: {
          workspace: state.context.workspace,
          provider: state.context.provider,
          section: state.context.section,
          primaryAction: state.context.primaryAction
        }
      }));
    } catch (_) { /* CustomEvent unavailable */ }
    api.announce(t('cloud-context-updated', 'Context updated'));
  };

  api.fillWorkspaceOptions = function () {
    var select = state.workspaceSelect;
    if (!select) return;
    var current = state.context.workspace || 'default';
    select.textContent = '';
    var seen = {};
    function add(value, label) {
      if (!value || seen[value]) return;
      seen[value] = true;
      var option = document.createElement('option');
      option.value = value;
      option.textContent = label;
      select.appendChild(option);
    }
    add('default', t('cloud-workspace-default', 'Personal workspace'));
    state.workspaces.forEach(function (item) {
      var value = String(item.id || item.org_id || item.workspace || item.value || '');
      add(value, String(item.name || item.title || item.label || value));
    });
    add(current, current === 'default' ? t('cloud-workspace-default', 'Personal workspace') : current);
    select.value = current;
  };

  api.fillProviderOptions = function () {
    var select = state.providerSelect;
    if (!select) return;
    var current = state.context.provider || 'generalbots';
    select.textContent = '';
    var seen = {};
    api.PROVIDERS.forEach(function (item) {
      seen[item.value] = true;
      var option = document.createElement('option');
      option.value = item.value;
      option.textContent = t(item.key, item.fallback);
      select.appendChild(option);
    });
    if (!seen[current]) {
      var custom = document.createElement('option');
      custom.value = current;
      custom.textContent = current;
      select.appendChild(custom);
    }
    select.value = current;
  };

  function buildContextControls() {
    var wrap = document.createElement('div');
    wrap.className = 'cloud-context';
    var workspaceSelect = document.createElement('select');
    workspaceSelect.setAttribute('data-cloud-workspace', '');
    workspaceSelect.setAttribute('name', 'workspace');
    state.workspaceSelect = workspaceSelect;
    api.fillWorkspaceOptions();
    workspaceSelect.addEventListener('change', function () {
      state.context.workspace = workspaceSelect.value;
      api.storageSet(api.STORAGE_KEYS.workspace, workspaceSelect.value);
      api.emitContextChange();
    });
    wrap.appendChild(makeSelectField('cloud-workspace-select', 'cloud-workspace-label', 'Workspace', workspaceSelect));
    var providerSelect = document.createElement('select');
    providerSelect.setAttribute('data-cloud-provider', '');
    providerSelect.setAttribute('name', 'provider');
    state.providerSelect = providerSelect;
    api.fillProviderOptions();
    providerSelect.addEventListener('change', function () {
      state.context.provider = providerSelect.value;
      api.storageSet(api.STORAGE_KEYS.provider, providerSelect.value);
      api.emitContextChange();
    });
    wrap.appendChild(makeSelectField('cloud-provider-select', 'cloud-provider-label', 'Provider', providerSelect));
    return wrap;
  }

  api.ensurePrimaryAction = function (actions) {
    var primary = actions.querySelector('.btn-primary, [data-cloud-primary]');
    if (!primary) {
      var def = defaultPrimaryAction();
      primary = document.createElement('a');
      primary.className = 'btn btn-primary btn-sm cloud-primary';
      primary.href = def.href;
      primary.setAttribute('data-i18n', def.key);
      primary.textContent = t(def.key, def.fallback);
      actions.appendChild(primary);
    }
    primary.setAttribute('data-cloud-primary', '');
    state.context.primaryAction = {
      href: primary.getAttribute('href') || '',
      key: primary.getAttribute('data-i18n') || '',
      label: (primary.textContent || '').trim()
    };
    return primary;
  };

  api.refreshContextLabels = function () {
    var section = state.context.section || 'daily';
    var meta = api.SECTION_KEYS[section] || api.SECTION_KEYS.daily;
    if (state.breadcrumbSection) state.breadcrumbSection.textContent = t(meta.key, meta.fallback);
    if (state.breadcrumbCurrent) {
      var titleText = state.titleEl ? (state.titleEl.textContent || '').trim() : '';
      if (state.titleEl && state.titleEl.getAttribute('data-i18n')) {
        titleText = t(state.titleEl.getAttribute('data-i18n'), titleText);
      }
      state.breadcrumbCurrent.textContent = titleText || (document.title || '').split(' — ')[0];
    }
    api.fillWorkspaceOptions();
    api.fillProviderOptions();
    if (state.context.primaryAction && state.context.primaryAction.key) {
      state.context.primaryAction.label = t(state.context.primaryAction.key, state.context.primaryAction.label);
    }
  };

  api.setWorkspaces = function (list) {
    if (!Array.isArray(list)) return;
    state.workspaces = list.filter(function (item) {
      return item && typeof item === 'object';
    }).map(function (item) {
      return {
        id: item.id || item.org_id || item.workspace_id || item.workspace || '',
        name: item.name || item.title || item.label || item.slug || ''
      };
    }).filter(function (item) { return item.id; });
    api.fillWorkspaceOptions();
  };

  api.enhanceTopbar = function (main) {
    var bar = main.querySelector('.mgmt-topbar');
    if (!bar) {
      bar = document.createElement('header');
      bar.className = 'mgmt-topbar';
      main.insertBefore(bar, main.firstChild);
    }
    bar.classList.add('cloud-bar');
    var titleEl = bar.querySelector('.mgmt-page-title') || bar.querySelector('h1');
    if (titleEl && titleEl.tagName !== 'H1') {
      var heading = document.createElement('h1');
      Array.prototype.forEach.call(titleEl.attributes, function (attr) {
        heading.setAttribute(attr.name, attr.value);
      });
      heading.className = (titleEl.className ? titleEl.className + ' ' : '') + 'mgmt-page-title';
      heading.textContent = titleEl.textContent;
      titleEl.parentNode.replaceChild(heading, titleEl);
      titleEl = heading;
    }
    if (!titleEl) {
      titleEl = document.createElement('h1');
      titleEl.className = 'mgmt-page-title';
      titleEl.textContent = (document.title || 'Cloud').split(' — ')[0];
      var beforeActions = bar.querySelector('.mgmt-topbar-actions');
      if (beforeActions) bar.insertBefore(titleEl, beforeActions); else bar.appendChild(titleEl);
    }
    titleEl.id = titleEl.id || 'cloud-page-title';
    state.titleEl = titleEl;

    var headingWrap = document.createElement('div');
    headingWrap.className = 'cloud-bar-heading';
    var crumb = buildBreadcrumb();
    titleEl.parentNode.insertBefore(headingWrap, titleEl);
    headingWrap.appendChild(crumb);
    headingWrap.appendChild(titleEl);

    var menuButton = document.createElement('button');
    menuButton.type = 'button';
    menuButton.className = 'cloud-menu-button';
    menuButton.setAttribute('aria-controls', 'mgmt-sidebar');
    menuButton.setAttribute('aria-expanded', 'false');
    menuButton.setAttribute('aria-label', t('cloud-menu', 'Open navigation'));
    menuButton.setAttribute('data-i18n-aria-label', 'cloud-menu');
    menuButton.innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg>';
    bar.insertBefore(menuButton, bar.firstChild);
    state.menuButton = menuButton;

    var actions = bar.querySelector('.mgmt-topbar-actions');
    if (!actions) {
      actions = document.createElement('div');
      actions.className = 'mgmt-topbar-actions';
      bar.appendChild(actions);
    }
    actions.classList.add('cloud-actions');
    api.ensurePrimaryAction(actions);
    bar.insertBefore(buildContextControls(), actions);
    api.refreshContextLabels();
  };
})();
