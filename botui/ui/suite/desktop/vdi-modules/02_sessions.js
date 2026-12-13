(function () {
'use strict';
var VDI = window.VDI;
var toast = VDI.toast;
var switchView = VDI.switchView;
var drawStatusScreen = VDI.drawStatusScreen;
var activeSessions = new Map();
var MAX_SESSIONS = 3;
var RECONNECT_LIMIT = 5;
var RECONNECT_BASE_MS = 1000;
var currentSession = null;

function inputMode() {
    return window.GBInputMode;
}

function t(key, fallback, params) {
    return typeof window.gbT === "function"
        ? window.gbT(key, fallback, params || {})
        : fallback;
}

function sessionName(session) {
    return session.name || session.host + ":" + session.port;
}

function updateSessionBadge() {
    var badge = document.getElementById("session-count");
    if (badge) {
        badge.textContent = activeSessions.size + "/" + MAX_SESSIONS + " sessions";
        badge.className = "vdi-session-badge" + (activeSessions.size >= MAX_SESSIONS ? " full" : "");
    }
    if (typeof VDI.renderSessions === "function") VDI.renderSessions();
}

function setState(session, state, detail) {
    session.state = state;
    session.stateDetail = detail || "";
    updateSessionBadge();
}

function clearReconnect(session) {
    if (session.reconnectTimer) {
        window.clearTimeout(session.reconnectTimer);
        session.reconnectTimer = null;
    }
}

function teardownTransport(session) {
    if (session.adapter) {
        try { session.adapter.disconnect(); } catch (e) { /* already closed */ }
        session.adapter = null;
    }
    if (session.ws) {
        try { session.ws.close(); } catch (e) { /* already closed */ }
        session.ws = null;
    }
    session.connected = false;
}

async function startSession(host, port, protocol, password) {
    protocol = protocol || "vnc";
    var payload = { name: "Desktop", host: host, port: port, protocol: protocol, auth_type: "none" };
    if (password) {
        payload.auth_type = "password";
        payload.password = password;
    }
    try {
        var reg = await fetch("/api/desktop/connect", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        if (!reg.ok) throw new Error("registration failed");
        var regData = await reg.json();
        var sessionId = (regData.data && regData.data.id) || (regData.data && regData.data.connection_id) || regData.id;
        if (!sessionId) throw new Error("no session id returned");
        startSessionWithId(host, port, sessionId, protocol, { name: "Desktop" });
    } catch (e) {
        toast(t("vdi-connect-failed", "Could not connect: {error}", { error: e.message }), "error");
    }
}

/* One entry per registered proxy session: reattaching the same id resumes the
   existing transport instead of provisioning a second desktop. */
function startSessionWithId(host, port, sessionId, protocol, options) {
    protocol = protocol || "vnc";
    if (!sessionId) {
        toast(t("vdi-session-missing", "No session id available"), "error");
        return;
    }
    var existing = activeSessions.get(sessionId);
    if (existing) {
        existing.host = host || existing.host;
        existing.port = port || existing.port;
        existing.protocol = protocol || existing.protocol;
        if (options && options.name) existing.name = options.name;
        clearReconnect(existing);
        existing.manualClose = false;
        openTransport(existing);
        return;
    }
    if (activeSessions.size >= MAX_SESSIONS) {
        toast(t("vdi-session-limit", "Maximum {count} concurrent sessions", { count: MAX_SESSIONS }), "error");
        return;
    }
    var session = {
        id: sessionId,
        host: host,
        port: port,
        protocol: protocol,
        name: (options && options.name) || "Desktop",
        adapter: null,
        ws: null,
        connected: false,
        state: "connecting",
        attempts: 0,
        manualClose: false,
        reconnectTimer: null,
        frameCount: 0,
    };
    activeSessions.set(sessionId, session);
    openTransport(session);
    updateSessionBadge();
}

function openTransport(session) {
    clearReconnect(session);
    teardownTransport(session);
    var wsProto = location.protocol === "https:" ? "wss:" : "ws:";
    var wsUrl = wsProto + "//" + location.host + "/api/desktop/ws/proxy/" + session.id;
    setState(session, session.attempts ? "reconnecting" : "connecting");

    var statusEl = document.getElementById("connection-status");
    var infoEl = document.getElementById("connection-info");
    var loadingEl = document.getElementById("vnc-loading");
    if (statusEl) {
        statusEl.textContent = session.attempts
            ? t("vdi-reconnecting", "Reconnecting…")
            : t("vdi-connecting", "Connecting...");
        statusEl.className = "status-badge status-connecting";
    }
    if (infoEl) infoEl.textContent = session.host + ":" + session.port + " (" + session.protocol.toUpperCase() + ")";
    if (loadingEl) loadingEl.style.display = "";
    switchView("canvas");
    bindToolbar(session);

    if (session.protocol === "rdp" && typeof RDPAdapter !== "undefined") {
        connectWithRDP(session, wsUrl);
    } else if (typeof VNCAdapter !== "undefined") {
        connectWithNoVNC(session, wsUrl);
    } else {
        connectRawProxy(session, wsUrl);
    }
}

function markReady(session, label) {
    var loadingEl = document.getElementById("vnc-loading");
    if (loadingEl) loadingEl.style.display = "none";
    var statusEl = document.getElementById("connection-status");
    if (statusEl) {
        statusEl.textContent = label || t("vdi-connected", "Connected");
        statusEl.className = "status-badge status-connected";
    }
    session.connected = true;
    session.attempts = 0;
    setState(session, "ready");
}

function dropTransport(session, reason) {
    if (session.manualClose) return;
    session.connected = false;
    if (session.attempts >= RECONNECT_LIMIT) {
        setState(session, "ended", reason || "");
        var statusEl = document.getElementById("connection-status");
        if (statusEl) {
            statusEl.textContent = t("vdi-session-ended", "Session ended");
            statusEl.className = "status-badge status-disconnected";
        }
        toast(t("vdi-session-ended-hint", "Connection lost. Resume the session from the dashboard."), "error");
        return;
    }
    session.attempts += 1;
    var delay = RECONNECT_BASE_MS * Math.pow(2, session.attempts - 1);
    setState(session, "reconnecting");
    var statusEl = document.getElementById("connection-status");
    if (statusEl) {
        statusEl.textContent = t("vdi-reconnecting-attempt", "Reconnecting ({attempt}/{limit})…", {
            attempt: session.attempts,
            limit: RECONNECT_LIMIT
        });
        statusEl.className = "status-badge status-connecting";
    }
    clearReconnect(session);
    session.reconnectTimer = window.setTimeout(function () {
        session.reconnectTimer = null;
        openTransport(session);
    }, delay);
}

function connectWithNoVNC(session, wsUrl) {
    var container = document.getElementById("vnc-container");
    var adapter = new VNCAdapter(container, wsUrl, session.host, session.port);
    session.adapter = adapter;

    adapter.addEventListener("connect", function () {
        markReady(session, t("vdi-connected-host", "Connected to {host}:{port}", {
            host: session.host, port: session.port
        }));
    });
    adapter.addEventListener("disconnect", function () {
        dropTransport(session, t("vdi-connection-lost", "Connection lost"));
    });
    adapter.addEventListener("error", function (e) {
        var loadingEl = document.getElementById("vnc-loading");
        if (loadingEl) loadingEl.style.display = "none";
        var statusEl = document.getElementById("connection-status");
        if (statusEl) {
            statusEl.textContent = t("vdi-connection-error", "Error");
            statusEl.className = "status-badge status-error";
        }
        toast(t("vdi-vnc-error", "VNC error: {detail}", { detail: e.detail || "unknown" }), "error");
        if (/noVNC library not loaded/i.test(String(e.detail || ""))) {
            connectRawProxy(session, wsUrl);
            return;
        }
        dropTransport(session, String(e.detail || "error"));
    });
    adapter.connect();
}

function connectWithRDP(session, wsUrl) {
    var adapter = new RDPAdapter(document.getElementById("vnc-container"), wsUrl, session.host, session.port);
    session.adapter = adapter;

    adapter.addEventListener("connect", function () {
        markReady(session, t("vdi-connected-rdp", "Connected to {host}:{port} (RDP)", {
            host: session.host, port: session.port
        }));
    });
    adapter.addEventListener("disconnect", function () {
        dropTransport(session, t("vdi-connection-lost", "Connection lost"));
    });
    adapter.addEventListener("error", function (e) {
        var loadingEl = document.getElementById("vnc-loading");
        if (loadingEl) loadingEl.style.display = "none";
        var statusEl = document.getElementById("connection-status");
        if (statusEl) {
            statusEl.textContent = t("vdi-connection-error", "Error");
            statusEl.className = "status-badge status-error";
        }
        toast(t("vdi-rdp-error", "RDP error: {detail}", { detail: e.detail || "unknown" }), "error");
        dropTransport(session, String(e.detail || "error"));
    });
    adapter.connect();
}

function connectRawProxy(session, wsUrl) {
    var ws;
    try {
        ws = new WebSocket(wsUrl);
        ws.binaryType = "arraybuffer";
    } catch (e) {
        toast(t("vdi-websocket-failed", "WebSocket connection failed"), "error");
        dropTransport(session, "websocket");
        return;
    }
    session.ws = ws;
    session.frameCount = 0;
    var canvasEl = document.getElementById("vnc-canvas");

    ws.onopen = function () {
        ws.send(JSON.stringify({ host: session.host, port: session.port }));
    };
    ws.onmessage = function (event) {
        if (typeof event.data === "string") {
            try {
                var msg = JSON.parse(event.data);
                if (msg.status === "connected") {
                    markReady(session, t("vdi-connected-raw", "Connected (raw proxy)"));
                    if (canvasEl) drawStatusScreen(canvasEl, session.host, session.port, t("vdi-tunnel-waiting", "TCP tunnel established. Waiting for VNC data..."));
                } else if (msg.error) {
                    toast(t("vdi-connection-error-detail", "Connection error: {detail}", { detail: msg.error }), "error");
                    dropTransport(session, msg.error);
                }
            } catch (e) {
                /* binary frames follow the status line */
            }
            return;
        }
        if (event.data instanceof ArrayBuffer) {
            session.frameCount += 1;
            markReady(session, t("vdi-connected-frames", "Connected - {count} frames", { count: session.frameCount }));
            if (session.frameCount === 1 && canvasEl) {
                drawStatusScreen(canvasEl, session.host, session.port, t("vdi-receiving", "Receiving VNC data ({bytes} bytes)...", {
                    bytes: event.data.byteLength
                }));
            }
        }
    };
    ws.onclose = function () { dropTransport(session, t("vdi-connection-lost", "Connection lost")); };
    ws.onerror = function () {
        toast(t("vdi-websocket-error", "WebSocket error"), "error");
        dropTransport(session, "websocket");
    };
}

function bindToolbar(session) {
    currentSession = session;
    VDI.currentSession = session;
    var full = document.getElementById("btn-fullscreen");
    if (full) {
        full.onclick = function () { toggleFullscreen(); };
        syncFullscreenButton(inputMode() ? inputMode().isActive("vdi-input") : !!document.fullscreenElement);
    }
    var clipboard = document.getElementById("btn-clipboard");
    if (clipboard) clipboard.onclick = function () { toggleClipboard(session, clipboard); };
    var release = document.getElementById("btn-keyboard-release");
    if (release) release.onclick = function () { releaseKeyboard(session); };
    var cad = document.getElementById("btn-ctrl-alt-del");
    if (cad) cad.onclick = function () {
        if (session.adapter && session.connected && typeof session.adapter.sendCtrlAltDel === "function") {
            session.adapter.sendCtrlAltDel();
            toast(t("vdi-cad-sent", "Ctrl+Alt+Del sent"), "info");
        } else {
            toast(t("vdi-needs-connection", "This needs an active connection"), "info");
        }
    };
    var disconnect = document.getElementById("btn-disconnect");
    if (disconnect) disconnect.onclick = function () { disconnectSession(session.id); };
    var end = document.getElementById("btn-end-session");
    if (end) end.onclick = function () { confirmEnd(session); };
    var help = document.getElementById("btn-session-help");
    if (help) help.onclick = function () { askAboutSession(session); };
}

function syncFullscreenButton(active) {
    var button = document.getElementById("btn-fullscreen");
    if (!button) return;
    var key = active ? "window-exit-fullscreen" : "player-fullscreen";
    var fallback = active ? "Exit fullscreen" : "Fullscreen";
    var label = t(key, fallback);
    button.setAttribute("data-i18n-title", key);
    button.setAttribute("data-i18n-aria-label", key);
    button.setAttribute("title", label);
    button.setAttribute("aria-label", label);
    button.setAttribute("aria-pressed", active ? "true" : "false");
}

function toggleFullscreen() {
    var session = currentSession || VDI.currentSession;
    var IM = inputMode();
    var section = document.getElementById("vdi-canvas");
    var container = document.getElementById("vnc-container");
    var target = section || container;
    if (IM) {
        if (IM.isActive("vdi-input")) {
            IM.exit("vdi-input", { reason: "button" });
            return;
        }
        if (!session) {
            toast(t("vdi-needs-connection", "This needs an active connection"), "info");
            return;
        }
        if (!target || typeof target.requestFullscreen !== "function") {
            toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
            return;
        }
        IM.enter({
            name: "vdi-input",
            labelKey: "vdi-input-surface",
            labelFallback: "Remote desktop",
            destination: t("vdi-input-destination", "the remote desktop"),
            keyboard: true,
            escape: false,
            fullscreen: true,
            fullscreenElement: target,
            exitOnFullscreenLoss: true,
            exitLabelKey: "window-exit-fullscreen",
            exitFallback: "Exit fullscreen",
            onReleaseKeyboard: function () { doReleaseKeyboard(session, true); },
            onFullscreenChange: function (isFullscreen) {
                syncFullscreenButton(isFullscreen);
                if (!isFullscreen) doReleaseKeyboard(session, true);
            },
            onExit: function () { syncFullscreenButton(false); }
        });
        syncFullscreenButton(true);
        return;
    }
    if (document.fullscreenElement) {
        document.exitFullscreen().catch(function () { /* already left */ });
        syncFullscreenButton(false);
        return;
    }
    if (!target || typeof target.requestFullscreen !== "function") {
        toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
        return;
    }
    var attempt = target.requestFullscreen();
    if (attempt && typeof attempt.then === "function") {
        attempt.then(function () { syncFullscreenButton(true); }).catch(function () {
            toast(t("vdi-fullscreen-unavailable", "Fullscreen is not available in this window"), "error");
        });
    }
}

function clipboardSupported() {
    return !!(navigator.clipboard && typeof navigator.clipboard.readText === "function");
}

function toggleClipboard(session, button) {
    if (!clipboardSupported()) {
        toast(t("vdi-clipboard-unsupported", "Clipboard access is not available in this browser"), "error");
        return;
    }
    if (!session.adapter || !session.connected) {
        toast(t("vdi-clipboard-needs-connection", "Clipboard requires an active connection"), "info");
        return;
    }
    var grant = navigator.permissions && navigator.permissions.query
        ? navigator.permissions.query({ name: "clipboard-read" }).catch(function () { return null; })
        : Promise.resolve(null);
    grant.then(function () {
        return navigator.clipboard.readText();
    }).then(function (text) {
        if (!text) {
            toast(t("vdi-clipboard-empty", "The clipboard is empty"), "info");
            return;
        }
        session.adapter.clipboardPaste(text);
        if (button) button.setAttribute("aria-pressed", "true");
        toast(t("vdi-clipboard-sent", "Clipboard sent"), "info");
    }).catch(function () {
        if (button) button.setAttribute("aria-pressed", "false");
        toast(t("vdi-clipboard-denied", "Clipboard permission was denied. Use the keyboard shortcut to paste inside the desktop."), "error");
    });
}

function doReleaseKeyboard(session, quiet) {
    var released = false;
    if (session && session.adapter && typeof session.adapter.releaseKeyboard === "function") {
        session.adapter.releaseKeyboard();
        released = true;
    }
    if (document.exitPointerLock) {
        try { document.exitPointerLock(); } catch (e) { /* not locked */ }
    }
    var IM = inputMode();
    var release = document.getElementById("btn-keyboard-release");
    if (release && typeof release.focus === "function" && !(IM && IM.isActive("vdi-input"))) {
        release.focus();
    }
    if (session) session.keyboardReleased = true;
    if (!quiet) {
        toast(released
            ? t("vdi-keyboard-released", "Keyboard released. Click the desktop to send input again.")
            : t("vdi-keyboard-nothing", "No keyboard capture to release"), "info");
    }
    return released;
}

function releaseKeyboard(session) {
    var IM = inputMode();
    if (IM && IM.isActive("vdi-input")) {
        IM.releaseKeyboard();
        return;
    }
    doReleaseKeyboard(session || currentSession, false);
}

function disconnectSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session) return;
    session.manualClose = true;
    clearReconnect(session);
    teardownTransport(session);
    setState(session, "disconnected");
    var statusEl = document.getElementById("connection-status");
    if (statusEl) {
        statusEl.textContent = t("vdi-disconnected-resumable", "Disconnected — resume from the dashboard");
        statusEl.className = "status-badge status-disconnected";
    }
    switchView("dashboard");
    toast(t("vdi-disconnect-kept", "Session kept for resume. End it from the dashboard to release it."), "info");
}

function confirmEnd(session) {
    var region = document.getElementById("vdi-session-confirm");
    if (!region) {
        endSession(session.id);
        return;
    }
    region.textContent = "";
    var text = document.createElement("span");
    text.textContent = t("vdi-end-confirm", "End this session? Unsaved work inside the desktop is lost.");
    var confirm = document.createElement("button");
    confirm.type = "button";
    confirm.className = "btn btn-danger btn-xs";
    confirm.textContent = t("vdi-end-session", "End session");
    var cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn btn-secondary btn-xs";
    cancel.textContent = t("action-cancel", "Cancel");
    confirm.addEventListener("click", function () {
        region.classList.add("hidden");
        region.textContent = "";
        endSession(session.id);
    });
    cancel.addEventListener("click", function () {
        region.classList.add("hidden");
        region.textContent = "";
    });
    region.appendChild(text);
    region.appendChild(confirm);
    region.appendChild(cancel);
    region.classList.remove("hidden");
    confirm.focus();
}

async function endSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session) return;
    clearReconnect(session);
    teardownTransport(session);
    activeSessions.delete(sessionId);
    updateSessionBadge();
    try {
        await fetch("/api/desktop/connections/" + encodeURIComponent(sessionId), { method: "DELETE" });
    } catch (e) {
        toast(t("vdi-end-failed", "The session ended locally but the server could not be notified."), "error");
    }
    var rfbDiv = document.getElementById("rfb-container");
    if (rfbDiv) rfbDiv.remove();
    var canvasEl = document.getElementById("vnc-canvas");
    if (canvasEl) {
        canvasEl.style.display = "";
        var ctx = canvasEl.getContext("2d");
        if (ctx) ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
    }
    switchView("dashboard");
    toast(t("vdi-session-ended-toast", "Session ended"), "success");
}

function resumeSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session) return;
    session.manualClose = false;
    session.attempts = 0;
    openTransport(session);
}

function askAboutSession(session) {
    if (!window.GBEntityChat || !session || typeof window.GBEntityChat.mount !== "function") return;
    window.GBEntityChat.mount({
        id: "vdi-session",
        title: t("vdi-help-title", "Help with this desktop"),
        entity: {
            type: "app",
            id: "vdi",
            name: sessionName(session)
        },
        context: t("vdi-help-context", "Selected desktop session"),
        question: t("vdi-help-question", "How do I release the keyboard or reconnect to this desktop?"),
        recheck: function () {
            return activeSessions.has(session.id)
                ? { allowed: true }
                : { allowed: false, message: t("vdi-help-denied", "You no longer have access to this session.") };
        }
    });
}

document.addEventListener("fullscreenchange", function () {
    var IM = inputMode();
    if (IM && IM.isActive("vdi-input")) return;
    syncFullscreenButton(!!document.fullscreenElement);
});

VDI.startSession = startSession;
VDI.startSessionWithId = startSessionWithId;
VDI.disconnectSession = disconnectSession;
VDI.resumeSession = resumeSession;
VDI.endSession = endSession;
VDI.confirmEnd = confirmEnd;
VDI.releaseKeyboard = releaseKeyboard;
VDI.toggleClipboard = toggleClipboard;
VDI.toggleFullscreen = toggleFullscreen;
VDI.askAboutSession = askAboutSession;
VDI.sessions = activeSessions;
VDI.sessionStateLabels = {
    connecting: "vdi-state-connecting",
    ready: "vdi-state-ready",
    reconnecting: "vdi-state-reconnecting",
    disconnected: "vdi-state-disconnected",
    ended: "vdi-state-ended"
};
})();
