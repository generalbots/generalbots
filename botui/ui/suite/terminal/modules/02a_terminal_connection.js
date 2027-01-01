/* Terminal tab connection lifecycle for the standalone terminal shell. */
(function (window) {
    "use strict";
    if (window.GBTerminalConnection) return;

    function createTerminal(app, deps) {
        const t = deps.t;
        const terminalContext = deps.terminalContext;
        const sameTerminalContext = deps.sameTerminalContext;
        const releaseSession = deps.releaseSession;
        const setTermStatus = deps.setTermStatus;
        const publishTerminalStatus = deps.publishTerminalStatus;
        const termBody = deps.termBody;
        const statusText = deps.statusText;
        const wsStatus = deps.wsStatus;
        const dimensions = deps.dimensions;
        const index = deps.index;

        const pane = document.createElement('div');
        pane.className = 'term-pane' + (index === deps.activeTab() ? ' active' : '');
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
            scrollback: deps.scrollback,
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

        function transport() {
            return window.GBTerminalAuth || null;
        }

        function authHeaders(json) {
            var client = transport();
            if (client) return client.headers(!!json);
            var headers = json ? { 'Content-Type': 'application/json' } : {};
            var security = window.GBSecurity;
            if (security && typeof security.buildAuthHeaders === 'function') {
                headers = security.buildAuthHeaders(headers);
            }
            return headers;
        }

        function request(path, init, body) {
            var client = transport();
            if (client) return client.request(path, init, body);
            var options = Object.assign({ method: 'GET', credentials: 'same-origin' }, init || {});
            options.headers = authHeaders(body !== undefined || String(options.method).toUpperCase() !== 'GET');
            if (body !== undefined) options.body = typeof body === 'string' ? body : JSON.stringify(body);
            return fetch(path, options);
        }

        function connect(forceRefresh) {
            if (disposed) return;
            if (forceRefresh && app._vm && typeof app._vm.refresh === 'function') {
                setTermStatus(t('terminal-resolving-vm', 'Resolving VM…'), 'loading');
                Promise.resolve(app._vm.refresh()).then(doConnect, doConnect);
                return;
            }
            if (!app._vm.isReady()) {
                setTermStatus(t('terminal-resolving-vm', 'Resolving VM…'), 'loading');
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
                const timeout = setTimeout(function () {
                    if (disposed || app._vm.isReady()) return;
                    clearInterval(wait);
                    wsStatus.textContent = 'WS: —';
                    setTermStatus(t('terminal-unavailable', 'Unavailable'), 'error');
                    terminal.write('\r\n\x1b[31m[' + t('terminal-error-resolve-vm', 'Could not resolve your VM. Please try again.') + ']\x1b[0m\r\n');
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
            request('/api/terminal/create', { method: 'POST' }, body)
                .then(function (r) {
                    return r.text().then(function (text) {
                        var data = {};
                        try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { error: text }; }
                        return { ok: r.ok, status: r.status, data: data };
                    });
                })
                .then(function (result) {
                    connecting = false;
                    if (disposed) {
                        if (result && result.data && result.data.id) releaseSession(result.data.id);
                        return;
                    }
                    if (!result.ok || !result.data || !result.data.id) {
                        console.error('Terminal create failed:', result.status, result.data);
                        wsStatus.textContent = 'WS: ' + t('terminal-ws-error', 'Error');
                        setTermStatus(t('terminal-start-failed', 'Failed to start terminal'), 'error');
                        terminal.write('\r\n\x1b[31m[' + app._vm.errorMessage(result.data, result.status) + ']\x1b[0m\r\n');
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

        function openSocket(sessionId, capability) {
            if (disposed) {
                releaseSession(sessionId);
                return;
            }
            if (openTimer) clearTimeout(openTimer);
            openTimer = null;
            if (currentSessionId && currentSessionId !== sessionId) {
                request('/api/terminal/kill', { method: 'POST' }, { id: currentSessionId }).catch(function () { });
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
                        return;
                    }
                    if (data.type === 'state') {
                        if (data.state === 'unavailable' || data.state === 'error') {
                            wsStatus.textContent = 'WS: ' + t('terminal-ws-error', 'Error');
                            setTermStatus(t('terminal-unavailable', 'Unavailable'), 'error');
                            terminal.write('\r\n\x1b[31m[' + (data.message || data.code || t('terminal-error-unavailable', 'Terminal is not available in this build.')) + ']\x1b[0m\r\n');
                        } else if (data.state === 'exited') {
                            wsStatus.textContent = 'WS: ' + t('terminal-ws-disconnected', 'Disconnected');
                            setTermStatus(t('terminal-disconnected', 'Disconnected'), 'offline');
                        }
                        return;
                    }
                } catch (e) {
                    terminal.write(event.data);
                }
            };
            ws.onclose = function() {
                if (disposed) return;
                if (openTimer) clearTimeout(openTimer);
                openTimer = null;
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
                setTermStatus(t('terminal-ws-error', 'Error'), 'error');
            };
            openTimer = setTimeout(function () {
                openTimer = null;
                if (!disposed && ws && ws.readyState !== WebSocket.OPEN) {
                    wsStatus.textContent = 'WS: ' + t('terminal-ws-timeout', 'Timeout');
                    setTermStatus(t('terminal-ws-timeout', 'Timeout'), 'error');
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
            if (deps.isVisible(index)) {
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
            visible: index === deps.activeTab(),
            reconnect: function () {
                if (disposed) return;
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
                if (currentSessionId) {
                    releaseSession(currentSessionId);
                    currentSessionId = null;
                }
                if (ws) ws.close();
                observer.disconnect();
                terminal.dispose();
                pane.remove();
            }
        };
    }

    window.GBTerminalConnection = { create: createTerminal };
})(window);
