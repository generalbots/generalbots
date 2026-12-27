(function () {
  "use strict";

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function showSearchPanel() {
    let panel = document.getElementById('search-panel');
    if (!panel) {
      panel = document.createElement('div');
      panel.id = 'search-panel';
      panel.className = 'magic-panel visible';
      panel.style.right = '300px';
      const header = document.createElement('div');
      header.className = 'magic-header';
      const title = document.createElement('span');
      title.textContent = t('designer-search-title', 'Search Nodes');
      const close = document.createElement('button');
      close.type = 'button';
      close.className = 'magic-close';
      close.setAttribute('aria-label', t('action-close', 'Close'));
      close.textContent = '×';
      close.addEventListener('click', hideSearchPanel);
      header.appendChild(title);
      header.appendChild(close);
      const body = document.createElement('div');
      body.style.padding = '12px';
      const input = document.createElement('input');
      input.type = 'text';
      input.id = 'node-search-input';
      input.placeholder = t('designer-nodes-search-placeholder', 'Search by type or content...');
      input.style.width = '100%';
      input.style.padding = '8px';
      input.style.border = '1px solid var(--border)';
      input.style.borderRadius = 'var(--id-radius-sm)';
      input.style.background = 'var(--surface)';
      input.style.color = 'var(--text)';
      input.addEventListener('input', function () { searchNodes(input.value); });
      const results = document.createElement('div');
      results.id = 'search-results';
      results.style.padding = '0 12px 12px';
      results.style.maxHeight = '300px';
      results.style.overflowY = 'auto';
      body.appendChild(input);
      body.appendChild(results);
      panel.appendChild(header);
      panel.appendChild(body);
      document.body.appendChild(panel);
    } else {
      panel.classList.add('visible');
    }
    const input = document.getElementById('node-search-input');
    if (input) input.focus();
  }

  function hideSearchPanel() {
    var panel = document.getElementById('search-panel');
    if (panel) panel.classList.remove('visible');
  }

  function searchNodes(query) {
    var results = document.getElementById('search-results');
    if (!results) return;
    if (!query.trim()) { results.innerHTML = ''; return; }
    var q = query.toLowerCase();
    var found = [];
    GBDesignerState.nodes.forEach(function (node) {
      var label = node.type;
      var fieldText = Object.values(node.fields || {}).join(' ').toLowerCase();
      if (label.toLowerCase().includes(q) || fieldText.includes(q)) found.push(node);
    });
    results.innerHTML = '';
    if (found.length === 0) {
      var empty = document.createElement('div');
      empty.style.textAlign = 'center';
      empty.style.color = 'var(--text-secondary)';
      empty.style.padding = '16px';
      empty.textContent = t('designer-search-empty', 'No nodes found');
      results.appendChild(empty);
      return;
    }
    found.forEach(function (node) {
      var row = document.createElement('button');
      row.type = 'button';
      row.className = 'file-item';
      row.style.width = '100%';
      row.style.marginBottom = '6px';
      row.textContent = node.type + ' - ' + Object.values(node.fields || {}).join(', ').substring(0, 60) + ' (' + Math.round(node.x) + ',' + Math.round(node.y) + ')';
      row.addEventListener('click', function () { selectAndPan(node.id); });
      results.appendChild(row);
    });
  }

  function selectAndPan(nodeId) {
    selectNode(nodeId);
    var node = GBDesignerState.nodes.get(nodeId);
    if (node) {
      GBDesignerState.pan.x = -node.x * GBDesignerState.zoom + 400;
      GBDesignerState.pan.y = -node.y * GBDesignerState.zoom + 300;
      updateCanvasTransform();
    }
  }

  function gbDesignerBoot() {
    if (typeof window.initDesigner === 'function') window.initDesigner();
  }
  if (document.readyState === 'loading') {
    if (!window.__gbDesignerDomReadyBound) {
      window.__gbDesignerDomReadyBound = true;
      document.addEventListener('DOMContentLoaded', gbDesignerBoot);
    }
  } else {
    gbDesignerBoot();
  }

  window.showSearchPanel = showSearchPanel;
  window.hideSearchPanel = hideSearchPanel;
  window.searchNodes = searchNodes;
  window.selectAndPan = selectAndPan;
})();
