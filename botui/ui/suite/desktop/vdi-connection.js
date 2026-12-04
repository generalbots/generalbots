(function () {
    'use strict';

    function api() {
        return window.VDI && typeof window.VDI === 'object' ? window.VDI : null;
    }

    function notify(message, kind) {
        var host = api();
        if (host && typeof host.toast === 'function') {
            host.toast(message, kind || 'info');
        }
    }

    function deleteSavedConnection(id) {
        GBModal.confirm('Delete this connection?', async function () {
        var host = api();
        if (host && typeof host.deleteSaved === 'function' && host.deleteSaved !== deleteSavedConnection) {
            host.deleteSaved(id);
            return;
        }
        try {
            await fetch('/api/desktop/connections/' + encodeURIComponent(id), { method: 'DELETE' });
            if (host && typeof host.removeConnection === 'function') host.removeConnection(id);
            notify('Connection deleted', 'info');
        } catch (e) {
            notify('Delete failed', 'error');
        }
        });
    }

    function connectSaved(id) {
        var host = api();
        var connections = host && typeof host.getConnections === 'function' ? host.getConnections() : [];
        var conn = connections.find(function (c) { return c.id === id; });
        if (host && typeof host.connectSaved === 'function' && host.connectSaved !== connectSaved) {
            host.connectSaved(id);
            return;
        }
        if (!conn) return;
        var hostName = conn.host || conn.target_host || '';
        var port = conn.port || conn.target_port || (conn.protocol === 'rdp' ? 3389 : 5900);
        if (!hostName) {
            notify('Connection has no host', 'error');
            return;
        }
        if (host && typeof host.startSession === 'function') {
            host.startSession(hostName, port, conn.protocol || 'vnc');
            return;
        }
        notify('VDI module unavailable', 'error');
    }

    function quickConnect() {
        var host = api();
        if (host && typeof host.connectQuick === 'function' && host.connectQuick !== quickConnect) {
            host.connectQuick();
            return;
        }
        var hostEl = document.getElementById('quick-host');
        var portEl = document.getElementById('quick-port');
        var address = (hostEl ? hostEl.value : '').trim();
        var port = parseInt(portEl ? portEl.value : '5900', 10) || 5900;
        if (!address) {
            notify('Enter a host address', 'error');
            return;
        }
        if (host && typeof host.startSession === 'function') {
            host.startSession(address, port, 'vnc');
            return;
        }
        notify('VDI module unavailable', 'error');
    }

    function init() {
        var host = api();
        if (!(host && typeof host.connectQuick === 'function')) {
            var btnConnect = document.getElementById('btn-quick-connect');
            if (btnConnect) btnConnect.onclick = quickConnect;
        }
        var hostInput = document.getElementById('quick-host');
        if (hostInput) {
            hostInput.addEventListener('keydown', function (e) {
                if (e.key === 'Enter') quickConnect();
            });
        }
        var btnNew = document.getElementById('btn-new-connection');
        if (btnNew && !(host && typeof host.openNewConnection === 'function') && window.showNewConnectionForm) {
            btnNew.onclick = window.showNewConnectionForm;
        }
        var btnModalClose = document.getElementById('btn-modal-close');
        if (btnModalClose && !(host && typeof host.closeModal === 'function') && window.hideModal) {
            btnModalClose.onclick = window.hideModal;
        }
        var modalOverlay = document.getElementById('modal-overlay');
        if (modalOverlay && window.hideModal) {
            modalOverlay.addEventListener('click', function (e) {
                if (e.target === modalOverlay) window.hideModal();
            });
        }
        if (host && typeof host.loadConnections === 'function') host.loadConnections();
    }

    var ns = api() || {};
    ns.connectionInit = init;
    ns.deleteSaved = ns.deleteSaved || deleteSavedConnection;
    ns.connectSaved = ns.connectSaved || connectSaved;
    ns.connectQuick = ns.connectQuick || quickConnect;
    window.VDI = ns;

    (function () {
        var boot = init;
        if (document.readyState === 'loading') {
            document.addEventListener('DOMContentLoaded', boot);
        } else {
            boot();
        }
    })();
})();
