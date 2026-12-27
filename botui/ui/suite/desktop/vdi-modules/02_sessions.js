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

function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params || {}) : fallback;
    if (!params || typeof params !== "object") return text;
    return String(text == null ? "" : text).replace(/\{\s*\$?([A-Za-z_][A-Za-z0-9_]*)\s*\}/g, function (match, name) {
        return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match;
    });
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
function setStatus(text, className) {
    var statusEl = document.getElementById("connection-status");
    if (statusEl) { statusEl.textContent = text; statusEl.className = "status-badge " + className; }
}
function clearReconnect(session) {
    if (session.reconnectTimer) {
        window.clearTimeout(session.reconnectTimer);
        session.reconnectTimer = null;
    }
}
function teardownTransport(session) {
    var adapter = session.adapter;
    session.adapter = null;
    if (adapter) {
        try { adapter.disconnect(); } catch (e) { /* already closed */ }
    }
    var ws = session.ws;
    session.ws = null;
    if (ws) {
        try { ws.close(); } catch (e) { /* already closed */ }
    }
    session.connected = false;
}
async function startSession(host, port, protocol, password, displayName) {
    protocol = protocol || "vnc";
    displayName = displayName || "Desktop";
    var payload = { name: displayName, host: host, port: port, protocol: protocol, auth_type: "none" };
    if (password) { payload.auth_type = "password"; payload.password = password; }
    try {
        var reg = await fetch("/api/desktop/connect", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(payload),
        });
        if (!reg.ok) throw new Error("HTTP " + reg.status);
        var regData = await reg.json();
        var sessionId = (regData.data && regData.data.id) || (regData.data && regData.data.connection_id) || regData.id;
        if (!sessionId) throw new Error("no session id returned");
        startSessionWithId(host, port, sessionId, protocol, { name: displayName });
    } catch (e) {
        toast(t("vdi-connect-failed", "Could not connect: {error}", { error: e.message }), "error");
    }
}
/* One entry per registered proxy session: reattaching the same id resumes the
   existing transport instead of provisioning a second desktop. */
function startSessionWithId(host, port, sessionId, protocol, options) {
    protocol = protocol || "vnc";
    if (!sessionId) { toast(t("vdi-session-missing", "No session id available"), "error"); return; }
    var existing = activeSessions.get(sessionId);
    if (existing) {
        existing.host = host || existing.host;
        existing.port = port || existing.port;
        existing.protocol = protocol || existing.protocol;
        if (options && options.name) existing.name = options.name;
        if (existing.endPending) return;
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
        id: sessionId, host: host, port: port, protocol: protocol,
        name: (options && options.name) || "Desktop",
        adapter: null, ws: null, connected: false, state: "connecting",
        attempts: 0, manualClose: false, reconnectTimer: null,
        frameCount: 0, endPending: false, endOperation: null,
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
    var infoEl = document.getElementById("connection-info");
    var loadingEl = document.getElementById("vnc-loading");
    setStatus(session.attempts ? t("vdi-reconnecting", "Reconnecting…") : t("vdi-connecting", "Connecting..."), "status-connecting");
    if (infoEl) infoEl.textContent = session.host + ":" + session.port + " (" + session.protocol.toUpperCase() + ")";
    if (loadingEl) loadingEl.style.display = "";
    switchView("canvas");
    bindToolbar(session);
    if (session.protocol === "rdp" && typeof RDPAdapter !== "undefined") connectWithRDP(session, wsUrl);
    else if (typeof VNCAdapter !== "undefined") connectWithNoVNC(session, wsUrl);
    else connectRawProxy(session, wsUrl);
}
function markReady(session, label) {
    if (session.manualClose) return;
    var loadingEl = document.getElementById("vnc-loading");
    if (loadingEl) loadingEl.style.display = "none";
    setStatus(label || t("vdi-connected", "Connected"), "status-connected");
    session.connected = true;
    session.attempts = 0;
    setState(session, "ready");
}
function dropTransport(session, reason) {
    if (session.manualClose) return;
    if (session.reconnectTimer) return;
    session.adapter = null;
    session.ws = null;
    session.connected = false;
    if (session.attempts >= RECONNECT_LIMIT) {
        setState(session, "ended", reason || "");
        setStatus(t("vdi-session-ended", "Session ended"), "status-disconnected");
        toast(t("vdi-session-ended-hint", "Connection lost. Resume the session from the dashboard."), "error");
        return;
    }
    session.attempts += 1;
    var delay = RECONNECT_BASE_MS * Math.pow(2, session.attempts - 1);
    setState(session, "reconnecting");
    setStatus(t("vdi-reconnecting-attempt", "Reconnecting ({attempt}/{limit})…", {
        attempt: session.attempts,
        limit: RECONNECT_LIMIT
    }), "status-connecting");
    clearReconnect(session);
    session.reconnectTimer = window.setTimeout(function () {
        session.reconnectTimer = null;
        openTransport(session);
    }, delay);
}
function showTransportError(session, key, fallback, detail) {
    var loadingEl = document.getElementById("vnc-loading");
    if (loadingEl) loadingEl.style.display = "none";
    setStatus(t("vdi-connection-error", "Error"), "status-error");
    toast(t(key, fallback, { detail: detail }), "error");
}
function attachAdapter(session, wsUrl, adapter, readyKey, readyFallback, errorKey, errorFallback, fallbackToRaw) {
    session.adapter = adapter;
    adapter.addEventListener("connect", function () {
        if (session.adapter !== adapter || session.manualClose) return;
        markReady(session, t(readyKey, readyFallback, { host: session.host, port: session.port }));
    });
    adapter.addEventListener("disconnect", function () {
        if (session.adapter !== adapter || session.manualClose) return;
        dropTransport(session, t("vdi-connection-lost", "Connection lost"));
    });
    adapter.addEventListener("error", function (e) {
        if (session.adapter !== adapter || session.manualClose) return;
        var detail = e.detail || "unknown";
        showTransportError(session, errorKey, errorFallback, detail);
        if (fallbackToRaw && /noVNC library not loaded/i.test(String(detail))) {
            connectRawProxy(session, wsUrl);
            return;
        }
        dropTransport(session, String(e.detail || "error"));
    });
    adapter.connect();
}
function connectWithNoVNC(session, wsUrl) {
    var adapter = new VNCAdapter(document.getElementById("vnc-container"), wsUrl, session.host, session.port);
    attachAdapter(session, wsUrl, adapter, "vdi-connected-host", "Connected to {host}:{port}", "vdi-vnc-error", "VNC error: {detail}", true);
}
function connectWithRDP(session, wsUrl) {
    var adapter = new RDPAdapter(document.getElementById("vnc-container"), wsUrl, session.host, session.port);
    attachAdapter(session, wsUrl, adapter, "vdi-connected-rdp", "Connected to {host}:{port} (RDP)", "vdi-rdp-error", "RDP error: {detail}", false);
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
        if (session.ws !== ws || session.manualClose) return;
        ws.send(JSON.stringify({ host: session.host, port: session.port }));
    };
    ws.onmessage = function (event) {
        if (session.ws !== ws || session.manualClose) return;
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
            } catch (e) { /* binary frames follow the status line */ }
            return;
        }
        if (event.data instanceof ArrayBuffer) {
            session.frameCount += 1;
            markReady(session, t("vdi-connected-frames", "Connected - {count} frames", { count: session.frameCount }));
            if (session.frameCount === 1 && canvasEl) {
                drawStatusScreen(canvasEl, session.host, session.port, t("vdi-receiving", "Receiving VNC data ({bytes} bytes)...", { bytes: event.data.byteLength }));
            }
        }
    };
    ws.onclose = function () {
        if (session.ws !== ws) return;
        dropTransport(session, t("vdi-connection-lost", "Connection lost"));
    };
    ws.onerror = function () {
        if (session.ws !== ws) return;
        toast(t("vdi-websocket-error", "WebSocket error"), "error");
        dropTransport(session, "websocket");
    };
}
function bindToolbar(session) {
    VDI.currentSession = session;
    var full = document.getElementById("btn-fullscreen");
    if (full) {
        full.onclick = function () { VDI.toggleFullscreen(); };
        if (typeof VDI.syncFullscreenButton === "function") VDI.syncFullscreenButton();
    }
    var clipboard = document.getElementById("btn-clipboard");
    if (clipboard) clipboard.onclick = function () { VDI.toggleClipboard(session, clipboard); };
    var release = document.getElementById("btn-keyboard-release");
    if (release) release.onclick = function () { VDI.releaseKeyboard(session); };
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
    if (help) help.onclick = function () { VDI.askAboutSession(session); };
}
function disconnectSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session || session.endPending) return;
    session.manualClose = true;
    clearReconnect(session);
    teardownTransport(session);
    setState(session, "disconnected");
    setStatus(t("vdi-disconnected-resumable", "Disconnected — resume from the dashboard"), "status-disconnected");
    switchView("dashboard");
    toast(t("vdi-disconnect-kept", "Session kept for resume. End it from the dashboard to release it."), "info");
}
function releaseSessionSurface(session) {
    if (VDI.currentSession !== session) return false;
    var rfbDiv = document.getElementById("rfb-container");
    if (rfbDiv) rfbDiv.remove();
    var canvasEl = document.getElementById("vnc-canvas");
    if (canvasEl) {
        canvasEl.style.display = "";
        var ctx = typeof canvasEl.getContext === "function" ? canvasEl.getContext("2d") : null;
        if (ctx) ctx.clearRect(0, 0, canvasEl.width, canvasEl.height);
    }
    ["btn-disconnect", "btn-end-session", "btn-clipboard", "btn-keyboard-release", "btn-ctrl-alt-del", "btn-session-help"].forEach(function (id) {
        var button = document.getElementById(id);
        if (button) button.onclick = null;
    });
    VDI.currentSession = null;
    return true;
}
function isCurrentEnd(session, operation) {
    return activeSessions.get(session.id) === session && session.endOperation === operation;
}
async function readDeleteAck(response) {
    var body = null;
    try { body = await response.json(); } catch (e) { body = null; }
    if (response && response.ok && body && body.success === true) return { ok: true, kind: "ok", status: response.status };
    var status = response ? response.status : 0;
    if (status === 401 || status === 403) return { ok: false, kind: "refused", status: status };
    if (status === 404) return { ok: false, kind: "missing", status: status };
    if (response && !response.ok) return { ok: false, kind: status >= 500 || status === 0 ? "ambiguous" : "refused", status: status };
    return { ok: false, kind: "malformed", status: status };
}
async function reconcileEnd(session, operation) {
    var uncertain = { key: "vdi-end-uncertain", fallback: "The desktop may still be running. Refresh and check before trying again." };
    try {
        var response = await fetch("/api/desktop/connections/" + encodeURIComponent(session.id), {
            credentials: "same-origin", headers: { Accept: "application/json" }
        });
        if (!isCurrentEnd(session, operation)) return uncertain;
        if (response && response.status === 404) {
            return { key: "vdi-end-missing", fallback: "The server no longer reports this session. Its end could not be confirmed." };
        }
        if (response && response.ok) {
            var body = await response.json().catch(function () { return null; });
            if (body && body.success === true && body.data && body.data.id === session.id) {
                return { key: "vdi-end-still-active", fallback: "The desktop is still active on the server. Try ending it again." };
            }
        }
    } catch (e) { /* keep the uncertainty visible below */ }
    return uncertain;
}
async function failEnd(session, operation, ack) {
    if (!isCurrentEnd(session, operation)) return;
    var failures = {
        refused: { key: "vdi-end-refused", fallback: "The server refused to end this session ({status}). The desktop may still be running." },
        missing: { key: "vdi-end-missing", fallback: "The server no longer reports this session. Its end could not be confirmed." },
        malformed: { key: "vdi-end-malformed", fallback: "The server response could not be verified. The desktop may still be running." },
        ambiguous: { key: "vdi-end-uncertain", fallback: "The desktop may still be running. Refresh and check before trying again." }
    };
    var result = failures[ack.kind] || failures.ambiguous;
    if (ack.kind === "ambiguous" || ack.kind === "malformed") {
        var reconciled = await reconcileEnd(session, operation);
        if (ack.kind === "malformed" && reconciled.key === "vdi-end-uncertain") reconciled = failures.malformed;
        result = reconciled;
    }
    if (!isCurrentEnd(session, operation)) return;
    session.endPending = false;
    session.endOperation = null;
    var message = t(result.key, result.fallback, { status: ack.status || 0 });
    setState(session, "end_unconfirmed", message);
    if (VDI.currentSession === session) setStatus(t("vdi-session-end-unconfirmed", "End not confirmed"), "status-error");
    toast(message, "error");
}
function confirmEnd(session, opener) {
    if (!session || activeSessions.get(session.id) !== session || session.endPending) return;
    var inFind = typeof VDI.findActive === "function" && VDI.findActive();
    var region = document.getElementById(inFind ? "vdi-find-confirm" : "vdi-session-confirm");
    if (!region) return;
    var sessionId = session.id;
    region.textContent = "";
    var text = document.createElement("span");
    text.textContent = t("vdi-end-confirm", "End this session? Unsaved work inside the desktop is lost.");
    var confirm = document.createElement("button");
    confirm.type = "button"; confirm.className = "btn btn-danger btn-xs";
    confirm.textContent = t("vdi-end-session", "End session");
    var cancel = document.createElement("button");
    cancel.type = "button"; cancel.className = "btn btn-secondary btn-xs";
    cancel.textContent = t("action-cancel", "Cancel");
    confirm.addEventListener("click", function () {
        if (confirm.disabled || session.endPending || activeSessions.get(sessionId) !== session) return;
        confirm.disabled = true;
        region.classList.add("hidden");
        region.textContent = "";
        endSession(sessionId);
    });
    cancel.addEventListener("click", function () {
        region.classList.add("hidden");
        region.textContent = "";
        var target = opener && opener.isConnected ? opener
            : Array.from(document.querySelectorAll("[data-session-end]")).find(function (button) {
                return button.dataset.sessionEnd === sessionId;
            });
        if (!target) target = document.getElementById("vdi-session-search");
        if (target) target.focus();
    });
    region.appendChild(text);
    region.appendChild(confirm);
    region.appendChild(cancel);
    region.classList.remove("hidden");
    cancel.focus();
}
async function endSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session) {
        toast(t("vdi-end-missing", "The server no longer reports this session. Its end could not be confirmed."), "error");
        return;
    }
    if (session.endPending) return;
    var operation = {};
    session.endOperation = operation; session.endPending = true;
    session.manualClose = true;
    clearReconnect(session); teardownTransport(session);
    setState(session, "ending");
    if (VDI.currentSession === session) setStatus(t("vdi-session-ending", "Ending session…"), "status-connecting");
    var ack;
    try {
        var response = await fetch("/api/desktop/connections/" + encodeURIComponent(sessionId), {
            method: "DELETE", credentials: "same-origin", headers: { Accept: "application/json" }
        });
        if (!isCurrentEnd(session, operation)) return;
        ack = await readDeleteAck(response);
    } catch (e) {
        if (!isCurrentEnd(session, operation)) return;
        ack = { ok: false, kind: "ambiguous", status: 0 };
    }
    if (!isCurrentEnd(session, operation)) return;
    if (ack.ok) {
        session.endPending = false;
        session.endOperation = null;
        if (activeSessions.get(sessionId) === session) activeSessions.delete(sessionId);
        var released = releaseSessionSurface(session);
        updateSessionBadge();
        if (released) switchView("dashboard");
        toast(t("vdi-session-ended-toast", "Session ended"), "success");
        if (typeof VDI.loadConnections === "function") await Promise.resolve(VDI.loadConnections()).catch(function () { return null; });
        return;
    }
    await failEnd(session, operation, ack);
}
function resumeSession(sessionId) {
    var session = activeSessions.get(sessionId);
    if (!session || session.endPending) return;
    session.manualClose = false;
    session.attempts = 0;
    openTransport(session);
}
VDI.startSession = startSession;
VDI.startSessionWithId = startSessionWithId;
VDI.disconnectSession = disconnectSession;
VDI.resumeSession = resumeSession;
VDI.endSession = endSession;
VDI.confirmEnd = confirmEnd;
VDI.sessions = activeSessions;
VDI.sessionStateLabels = {
    connecting: "vdi-state-connecting",
    ready: "vdi-state-ready",
    reconnecting: "vdi-state-reconnecting",
    disconnected: "vdi-state-disconnected",
    ended: "vdi-state-ended",
    ending: "vdi-state-ending",
    end_unconfirmed: "vdi-state-end-unconfirmed"
};
})();
