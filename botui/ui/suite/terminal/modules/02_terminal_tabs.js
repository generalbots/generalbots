
(function (app) {
    'use strict';

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function tabLabel(number) {
        return t('terminal-tab-label', 'Terminal ' + number, { number: number });
    }

    const MAX_TABS = 10;
    const SCROLLBACK = 10000;
    let tabs = [];
    let activeTab = 0;

    const termBody = document.getElementById('term-body');
    const termTabs = document.getElementById('term-tabs');
    const statusText = document.getElementById('term-status-text');
    const dimensions = document.getElementById('term-dimensions');
    const wsStatus = document.getElementById('term-ws-status');

    function terminalMetrics() {
        return [
            { label: t('terminal-metric-size', 'Size'), value: dimensions.textContent || '--', title: t('terminal-metric-size-title', 'Terminal size (columns x rows)') },
            { label: 'WS', value: wsStatus.textContent || 'WS: --', title: t('terminal-metric-ws-title', 'Terminal WebSocket status') },
            { label: t('terminal-metric-tabs', 'Tabs'), value: tabs.length, title: t('terminal-metric-tabs-title', 'Open terminal tabs') }
        ];
    }

    function publishTerminalStatus(state, text, extra) {
        if (!window.GBStatus || typeof window.GBStatus.set !== 'function') return;
        var payload = {
            state: state || 'ready',
            text: text || t('terminal-ready', 'Ready'),
            metrics: terminalMetrics(),
            busy: state === 'loading' || state === 'busy' || state === 'connecting',
            progress: (state === 'loading' || state === 'connecting')
                ? { indeterminate: true, label: text || t('terminal-connecting', 'Connecting...') }
                : null
        };
        if (extra) Object.keys(extra).forEach(function (key) { payload[key] = extra[key]; });
        window.GBStatus.set('terminal', payload);
    }

    function setTermStatus(text, state, extra) {
        statusText.textContent = text;
        statusText.dataset.state = state || 'ready';
        publishTerminalStatus(state || 'ready', text, extra);
    }

    /* #4465 — do not attach a late create response to a changed project. */
    function terminalContext() {
        if (window.GBTerminalContext && typeof window.GBTerminalContext.current === 'function') {
            return window.GBTerminalContext.current(app);
        }
        if (window.GBTerminalContext && typeof window.GBTerminalContext.fromParams === 'function') {
            return window.GBTerminalContext.fromParams(window.__gbAppParams__ || {});
        }
        return null;
    }

    function sameTerminalContext(expected) {
        if (!expected) return true;
        const actual = terminalContext();
        if (window.GBTerminalContext && typeof window.GBTerminalContext.same === 'function') {
            return window.GBTerminalContext.same(actual, expected);
        }
        return !!actual && String(actual.project) === String(expected.project) &&
            String(actual.env || 'development').toLowerCase() === String(expected.env || 'development').toLowerCase();
    }

    function terminalAuthHeaders(json) {
        if (window.GBTerminalAuth) return window.GBTerminalAuth.headers(!!json);
        var headers = json ? { 'Content-Type': 'application/json' } : {};
        var security = window.GBSecurity;
        if (security && typeof security.buildAuthHeaders === 'function') {
            return security.buildAuthHeaders(headers);
        }
        return headers;
    }

    function releaseSession(sessionId) {
        if (!sessionId) return;
        var body = { id: sessionId };
        if (window.GBTerminalAuth) {
            window.GBTerminalAuth.postJson('/api/terminal/kill', body).catch(function () { });
            return;
        }
        fetch('/api/terminal/kill', {
            method: 'POST',
            credentials: 'same-origin',
            headers: terminalAuthHeaders(true),
            body: JSON.stringify(body),
        }).catch(function () { });
    }

    function createTerminal(index) {
        if (!window.GBTerminalConnection) {
            throw new Error('Terminal connection module is not loaded');
        }
        return window.GBTerminalConnection.create(app, {
            index: index,
            t: t,
            terminalContext: terminalContext,
            sameTerminalContext: sameTerminalContext,
            releaseSession: releaseSession,
            setTermStatus: setTermStatus,
            publishTerminalStatus: publishTerminalStatus,
            termBody: termBody,
            statusText: statusText,
            wsStatus: wsStatus,
            dimensions: dimensions,
            scrollback: SCROLLBACK,
            activeTab: function () { return activeTab; },
            isVisible: function (tabIndex) { return !!(tabs[tabIndex] && tabs[tabIndex].visible); }
        });
    }

    function switchTab(index) {
        if (index < 0 || index >= tabs.length) return;
        var oldTab = tabs[activeTab];
        if (oldTab) {
            oldTab.visible = false;
            oldTab.pane.classList.remove('active');
        }
        activeTab = index;
        var newTab = tabs[index];
        if (newTab) {
            newTab.visible = true;
            newTab.pane.classList.add('active');
            newTab.fitAddon.fit();
        }
        updateTabs();
    }

    /* #3597 — a close button names its tab and sits beside the tab selector. */
    function tabCloseLabel(index) {
        return t('terminal-close-tab', 'Close tab') + ' ' + (index + 1);
    }

    function focusTab(index) {
        var select = termTabs.querySelector('.term-tab-select[data-select="' + index + '"]');
        if (select) select.focus();
    }

    function updateTabs() {
        var html = '';
        for (var i = 0; i < tabs.length; i++) {
            var cls = i === activeTab ? ' active' : '';
            var selected = i === activeTab;
            html += '<div class="term-tab' + cls + '" role="presentation" data-tab="' + i + '">'
                + '<button type="button" class="term-tab-select" role="tab" data-select="' + i
                + '" aria-selected="' + selected + '" tabindex="' + (selected ? 0 : -1) + '">'
                + '<span class="term-tab-label">' + tabLabel(i + 1) + '</span></button>'
                + '<button type="button" class="term-tab-close" data-close="' + i
                + '" aria-label="' + tabCloseLabel(i) + '">&times;</button>'
                + '</div>';
        }
        if (tabs.length < MAX_TABS) {
            html += '<button class="term-tab-add" data-add="1" aria-label="'
                + t('terminal-new-tab', 'New tab') + '">+</button>';
        }
        termTabs.innerHTML = html;
        if (statusText.dataset.state) {
            publishTerminalStatus(statusText.dataset.state, statusText.textContent || t('terminal-ready', 'Ready'));
        }
    }


    Object.assign(app, {
        addTab: function() {
            if (tabs.length >= MAX_TABS) return;
            var idx = tabs.length;
            var tab = createTerminal(idx);
            tabs.push(tab);
            switchTab(idx);
            updateTabs();
        },
        closeTab: function(index) {
            if (index < 0 || index >= tabs.length) return;
            if (tabs.length <= 1) {
                tabs[0].cleanup();
                var fresh = createTerminal(0);
                tabs[0] = fresh;
                activeTab = 0;
                fresh.visible = true;
                fresh.pane.classList.add('active');
                fresh.fitAddon.fit();
                updateTabs();
                focusTab(0);
                return;
            }
            var closedIndex = index;
            tabs[index].cleanup();
            tabs.splice(index, 1);
            if (index < activeTab) activeTab -= 1;
            if (activeTab >= tabs.length) activeTab = tabs.length - 1;
            if (activeTab < 0) activeTab = 0;
            for (var i = 0; i < tabs.length; i++) {
                tabs[i].pane.dataset.pane = i;
            }
            switchTab(activeTab);
            updateTabs();
            focusTab(Math.min(closedIndex, tabs.length - 1));
        },
        switchTab: switchTab,
        clearCurrent: function() {
            if (tabs[activeTab]) tabs[activeTab].terminal.clear();
        },
        find: function() {
            if (tabs[activeTab]) {
                tabs[activeTab].terminal.focus();
            }
        },
        reconnectCurrent: function() {
            if (tabs[activeTab] && tabs[activeTab].reconnect) tabs[activeTab].reconnect();
        },
        openHistory: function() {
            var button = document.getElementById('termHistoryBtn');
            if (window.GBTerminalHistory) window.GBTerminalHistory.open(button);
        },
        onVmChange: function() {
            if (tabs[activeTab] && tabs[activeTab].reconnect) tabs[activeTab].reconnect();
        }
    });

    termTabs.addEventListener('click', function(event) {
        var close = event.target.closest('[data-close]');
        if (close) {
            event.preventDefault();
            event.stopPropagation();
            app.closeTab(parseInt(close.getAttribute('data-close'), 10));
            return;
        }
        var add = event.target.closest('[data-add]');
        if (add) {
            app.addTab();
            return;
        }
        var select = event.target.closest('[data-select]');
        if (select) app.switchTab(parseInt(select.getAttribute('data-select'), 10));
    });

    termTabs.addEventListener('keydown', function(event) {
        var select = event.target.closest('.term-tab-select');
        if (!select) return;
        var index = parseInt(select.getAttribute('data-select'), 10);
        var next = null;
        if (event.key === 'ArrowRight') next = Math.min(tabs.length - 1, index + 1);
        else if (event.key === 'ArrowLeft') next = Math.max(0, index - 1);
        else if (event.key === 'Home') next = 0;
        else if (event.key === 'End') next = tabs.length - 1;
        if (next === null) return;
        event.preventDefault();
        app.switchTab(next);
        focusTab(next);
    });

    var firstTab = createTerminal(0);
    tabs.push(firstTab);
    updateTabs();

    /* Recolour every open terminal when the theme or accent changes. */
    if (window.GBTerminalTheme) {
        window.GBTerminalTheme.observe(function (nextTheme) {
            tabs.forEach(function (tab) {
                if (tab && tab.terminal) tab.terminal.options.theme = nextTheme;
            });
        });
    }

    if (window.GBStatus && typeof window.GBStatus.registerHelp === 'function') {
        window.GBStatus.registerHelp('#termVmSelect', t('terminal-help-vm', 'Choose the workspace or project VM for this shell'));
        window.GBStatus.registerHelp('#btn-add-tab', t('terminal-help-new-tab', 'Open a new terminal tab (Ctrl+T)'));
        document.querySelectorAll('.term-action-btn').forEach(function (btn) {
            var label = String(btn.textContent || '').trim();
            if (label) window.GBStatus.registerHelp(btn, t('terminal-help-action', '{action} terminal', { action: label }));
        });
    }

    document.addEventListener('keydown', function(e) {
        if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key === 'F') {
            e.preventDefault();
            window.GBTerminal.find();
        }
        if ((e.ctrlKey || e.metaKey) && e.key === 't') {
            e.preventDefault();
            window.GBTerminal.addTab();
        }
        if ((e.ctrlKey || e.metaKey) && e.key === 'w') {
            e.preventDefault();
            window.GBTerminal.closeTab(activeTab);
        }
    });
})(window.GBTerminal);
