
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

    function releaseSession(sessionId) {
        if (!sessionId) return;
        var headers = { 'Content-Type': 'application/json' };
        var security = window.GBSecurity;
        if (security && typeof security.buildAuthHeaders === 'function') {
            headers = security.buildAuthHeaders(headers);
        }
        fetch('/api/terminal/kill', {
            method: 'POST',
            headers: headers,
            body: JSON.stringify({ id: sessionId }),
        }).catch(function () { });
    }

    function createTerminal(index) {
        const pane = document.createElement('div');
        pane.className = 'term-pane' + (index === activeTab ? ' active' : '');
        pane.dataset.pane = index;
        termBody.appendChild(pane);

        const themeKit = window.GBTerminalTheme;
        const terminal = new Terminal({
            theme: themeKit ? themeKit.theme() : undefined,
            fontFamily: themeKit ? themeKit.fontFamily() : 'ui-monospace, Consolas, monospace',
            fontSize: 14,
            lineHeight: 1.2,
            cursorBlink: true,
            cursorStyle: 'bar',
            scrollback: SCROLLBACK,
            allowProposedApi: true
        });

        const fitAddon = new FitAddon.FitAddon();
        terminal.loadAddon(fitAddon);
        try {
            const globalAddons = (typeof WebLinksAddon !== "undefined") ? WebLinksAddon : window.WebLinksAddon;
            if (globalAddons) terminal.loadAddon(new (globalAddons.WebLinksAddon || globalAddons)());
        } catch (e) {
            console.warn("WebLinksAddon unavailable, links disabled", e);
        }
        terminal.open(pane);

        let ws = null;
        let reconnectTimer = null;
        let openTimer = null;
        let switchingVm = false;
        let connecting = false;
        let currentSessionId = null;
        let disposed = false;

        function connect(forceRefresh) {
            if (disposed) return;
            if (forceRefresh && app._vm && typeof app._vm.refresh === 'function') {
                setTermStatus(t('terminal-resolving-vm', 'Resolving VM…'), 'loading');
                Promise.resolve(app._vm.refresh()).then(doConnect, doConnect);
                return;
            }
            if (!app._vm.isReady()) {
                setTermStatus(t('terminal-resolving-vm', 'Resolving VM…'), 'loading');
                let timeout = null;
                const wait = setInterval(function () {
                    if (disposed) {
                        clearInterval(wait);
                        clearTimeout(timeout);
                        return;
                    }
                    if (app._vm.isReady()) {
                        clearInterval(wait);
                        clearTimeout(timeout);
                        doConnect();
                    }
                }, 150);
                timeout = setTimeout(function () {
                    clearInterval(wait);
                    if (!app._vm.isReady()) {
                        setTermStatus(t('terminal-vm-resolution-timeout',
                            'VM details did not load. Choose Reconnect to try again.'), 'error');
                    }
                }, 15000);
                return;
            }
            doConnect();
        }

        function doConnect() {
            if (disposed) return;
            setTermStatus(t('terminal-connecting', 'Connecting...'), 'connecting');
            const unavailable = app._vm.capabilityMessage();
            if (unavailable) {
                wsStatus.textContent = 'WS: —';
                setTermStatus(t('terminal-unavailable', 'Unavailable'), 'error');
                terminal.write('\r\n\x1b[31m[' + unavailable + ']\x1b[0m\r\n');
                terminal.write('\x1b[33m[' + t('terminal-hint-chat-still-works', 'Chat and file output keep working; the terminal needs the desktop edition\'s agent VM.') + ']\x1b[0m\r\n');
                return;
            }
            const blocked = app._vm && typeof app._vm.getContextMessage === 'function'
                ? app._vm.getContextMessage() : '';
            if (blocked) {
                wsStatus.textContent = 'WS: —';
                setTermStatus(t('terminal-unavailable', 'Unavailable'), 'error');
                terminal.write('\r\n\x1b[31m[' + blocked + ']\x1b[0m\r\n');
                return;
            }
            const container = app._vm.getSelectedContainer();
            if (!container) {
                wsStatus.textContent = 'WS: —';
                setTermStatus(t('terminal-no-vm', 'No VM'), 'error');
                terminal.write('\r\n\x1b[31m[' + t('terminal-hint-no-workspace-vm', 'No workspace VM available for your account.') + ']\x1b[0m\r\n');
                terminal.write('\x1b[33m[' + t('terminal-hint-start-vm', 'Send a message in chat to start your workspace VM, then reopen the terminal.') + ']\x1b[0m\r\n');
                return;
            }
            createSession({ container: container }, terminalContext());
        }

        function createSession(body, contextSnapshot) {
            if (connecting) return;  
            if (!sameTerminalContext(contextSnapshot)) return;
            connecting = true;
            fetch('/api/terminal/create', {
                method: 'POST',
                headers: terminalAuthHeaders(),
                body: JSON.stringify(body),
            })
                .then(function (r) {
                    return r.text().then(function (text) {
                        var data = {};
                        try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { error: text }; }
                        return { ok: r.ok, status: r.status, data: data };
                    });
                })
                .then(function (result) {
                    connecting = false;
                    if (!result.ok || !result.data || !result.data.id) {
                        if (disposed) return;
                        console.error('Terminal create failed:', result.status, result.data);
                        wsStatus.textContent = 'WS: ' + t('terminal-ws-error', 'Error');
                        setTermStatus(t('terminal-start-failed', 'Failed to start terminal'), 'error');
                        terminal.write('\r\n\x1b[31m[' + app._vm.errorMessage(result.data, result.status) + ']\x1b[0m\r\n');
                        return;
                    }
                    if (disposed) {
                        releaseSession(result.data.id);
                        return;
                    }
                    if (!sameTerminalContext(contextSnapshot)) {
                        releaseSession(result.data.id);
                        setTermStatus(t('terminal-context-changed', 'Project changed — choose Reconnect.'), 'offline');
                        return;
                    }
                    openSocket(result.data.id, result.data.capability);
                })
                .catch(function (e) {
                    connecting = false;
                    if (disposed) return;
                    wsStatus.textContent = 'WS: ' + t('terminal-ws-error', 'Error');
                    setTermStatus(t('terminal-start-failed', 'Failed to start terminal'), 'error');
                    console.error('Terminal create request failed:', e);
                    terminal.write('\r\n\x1b[31m[' + t('terminal-error-unavailable-detail', 'Terminal unavailable') + ': ' + (e && e.message ? e.message : e) + ']\x1b[0m\r\n');
                });
        }

        function terminalAuthHeaders() {
            var headers = { 'Content-Type': 'application/json' };
            var security = window.GBSecurity;
            return security && typeof security.buildAuthHeaders === 'function'
                ? security.buildAuthHeaders(headers) : headers;
        }

        function openSocket(sessionId, capability) {
            if (disposed) {
                releaseSession(sessionId);
                return;
            }
            if (openTimer) clearTimeout(openTimer);
            openTimer = null;
            if (currentSessionId && currentSessionId !== sessionId) {
                fetch('/api/terminal/kill', {
                    method: 'POST',
                    headers: terminalAuthHeaders(),
                    body: JSON.stringify({ id: currentSessionId }),
                }).catch(function () {   });
            }
            currentSessionId = sessionId;
            ws = new WebSocket(app._vm.getWsUrl(sessionId, capability));
            ws.onopen = function() {
                if (disposed) { ws.close(); return; }
                wsStatus.textContent = 'WS: ' + t('terminal-ws-connected', 'Connected');
                setTermStatus(t('terminal-connected', 'Connected'), 'connected');
                fitAddon.fit();
                ws.send('resize ' + terminal.cols + ' ' + terminal.rows);
            };
            ws.onmessage = function(event) {
                if (disposed) return;
                try {
                    var data = JSON.parse(event.data);
                    if (data.type === 'output') {
                        terminal.write(data.data);
                    }
                } catch (e) {
                    terminal.write(event.data);
                }
            };
            ws.onclose = function() {
                if (disposed) return;
                if (switchingVm) {
                    switchingVm = false;
                    wsStatus.textContent = 'WS: ' + t('terminal-ws-connected', 'Connected');
                    setTermStatus(t('terminal-connecting', 'Connecting...'), 'connecting');
                    terminal.write('\r\n\x1b[90m[' + t('terminal-switching-vm', 'Switching VM — new shell') + ']\x1b[0m\r\n');
                    connect(true);
                    return;
                }
                wsStatus.textContent = 'WS: ' + t('terminal-ws-disconnected', 'Disconnected');
                setTermStatus(t('terminal-disconnected', 'Disconnected'), 'offline');
                terminal.write('\r\n\x1b[33m[' + t('terminal-reconnecting', 'Connection closed. Reconnecting in 3s…') + ']\x1b[0m\r\n');
                reconnectTimer = setTimeout(function () { connect(true); }, 3000);
            };
            ws.onerror = function() {
                if (disposed) return;
                wsStatus.textContent = 'WS: ' + t('terminal-ws-error', 'Error');
                setTermStatus('WS: ' + t('terminal-ws-error', 'Error'), 'error');
            };
            openTimer = setTimeout(function () {
                openTimer = null;
                if (!disposed && ws && ws.readyState !== WebSocket.OPEN) {
                    wsStatus.textContent = 'WS: ' + t('terminal-ws-timeout', 'Timeout');
                    setTermStatus('WS: ' + t('terminal-ws-timeout', 'Timeout'), 'error');
                    try { ws.close(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "onerror") : console.error("onerror", ignore); }
                }
            }, 10000);
        }

        terminal.onData(function(data) {
            if (ws && ws.readyState === WebSocket.OPEN) {
                ws.send(data);
            }
        });

        terminal.onResize(function(size) {
            if (ws && ws.readyState === WebSocket.OPEN) {
                ws.send('resize ' + size.cols + ' ' + size.rows);
            }
            dimensions.textContent = size.cols + 'x' + size.rows;
            publishTerminalStatus(statusText.dataset.state || 'ready', statusText.textContent || t('terminal-ready', 'Ready'));
        });

        var observer = new ResizeObserver(function() {
            if (tabs[index] && tabs[index].visible) {
                fitAddon.fit();
            }
        });
        observer.observe(pane);

        connect();

        return {
            terminal: terminal,
            fitAddon: fitAddon,
            ws: ws,
            pane: pane,
            reconnectTimer: reconnectTimer,
            visible: index === activeTab,
            reconnect: function () {
                switchingVm = true;
                if (reconnectTimer) clearTimeout(reconnectTimer);
                if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
                    try { ws.close(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "reconnect") : console.error("reconnect", ignore); }
                } else {
                    connect(true);
                }
            },
            cleanup: function() {
                disposed = true;
                if (openTimer) clearTimeout(openTimer);
                openTimer = null;
                if (reconnectTimer) clearTimeout(reconnectTimer);
                reconnectTimer = null;
                if (currentSessionId) releaseSession(currentSessionId);
                if (ws) ws.close();
                observer.disconnect();
                terminal.dispose();
                pane.remove();
            }
        };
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
