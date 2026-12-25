"use strict";
(function (window) {
  var CONNECTING = 0;
  var OPEN = 1;
  var CLOSING = 2;
  var CLOSED = 3;
  var WATCHDOG_MS = 1000;
  var CONNECT_TIMEOUT_MS = 15000;
  var PONG_TIMEOUT_MS = 10000;

  function closeIfOpen(socket) {
    if (!socket) return;
    if (socket.readyState !== CONNECTING && socket.readyState !== OPEN) return;
    try {
      socket.close();
    } catch (_) {
    }
  }

  function stopWatchdog(host) {
    if (!host || !host._watchdogTimer) return;
    clearInterval(host._watchdogTimer);
    host._watchdogTimer = null;
  }

  // A browser WebSocket can stay in CLOSING without ever emitting `close`
  // (for example when the close handshake is stalled by a proxy). Poll the
  // socket state so a stale connection is recycled instead of leaving the
  // client stuck as connected with no reconnect timer.
  function startWatchdog(host, socket, generation) {
    stopWatchdog(host);
    var timer = setInterval(function () {
      if (host._watchdogTimer !== timer) { clearInterval(timer); return; }
      if (host.disposed || host._manualClose || generation !== host._wsGeneration || socket !== host.ws) {
        stopWatchdog(host);
        return;
      }
      var state = socket.readyState;
      if (state === CLOSING || state === CLOSED) {
        recycleSocket(host, socket);
        return;
      }
      if (state === CONNECTING && Date.now() - (host._socketStartedAt || 0) >= CONNECT_TIMEOUT_MS) {
        recycleSocket(host, socket);
        return;
      }
      if (state === OPEN && host._pingOutstanding &&
          (host._pongSupported || (host.opts && host.opts.requirePong)) &&
          Date.now() - (host._pingSentAt || 0) >= PONG_TIMEOUT_MS) {
        recycleSocket(host, socket);
      }
    }, WATCHDOG_MS);
    host._watchdogTimer = timer;
  }

  function resetPresence(host) {
    if (!host) return;
    if (host.knownUsers) host.knownUsers.clear();
    if (host._audienceIds) host._audienceIds.clear();
    host._audienceCount = 0;
    if (typeof host._renderPresence === "function") host._renderPresence();
    if (host.callbacks && typeof host.callbacks.onPresence === "function") host.callbacks.onPresence([]);
  }

  function socketDown(host, ev) {
    host.connected = false;
    if (typeof host._stopHeartbeat === "function") host._stopHeartbeat();
    stopWatchdog(host);
    host._pingOutstanding = false;
    host._pingSentAt = 0;
    host.resync = null;
    if (host._ephemeral) host._ephemeral.clear();
    if (host.callbacks && typeof host.callbacks.onDisconnect === "function") host.callbacks.onDisconnect();
    resetPresence(host);
    if (!host._manualClose && typeof host._scheduleReconnect === "function") host._scheduleReconnect(ev);
  }

  function recycleSocket(host, socket, ev) {
    if (!host) return;
    if (socket && socket !== host.ws) return;
    host._wsGeneration = (host._wsGeneration || 0) + 1;
    host.ws = null;
    if (socket) {
      try {
        if (socket.readyState !== CLOSED) socket.close();
      } catch (_) {
      }
    }
    socketDown(host, ev);
  }

  // Ephemeral cursor/selection updates are coalesced per frame type so a
  // burst of pointer or selection events never floods the socket. Sending is
  // still bounded to one pending frame per type; acknowledged edits and
  // presence/typing frames never pass through this queue.
  function createEphemeralQueue(delayMs, send) {
    var pending = new Map();
    var timer = null;
    function flush() {
      if (timer) {
        clearTimeout(timer);
        timer = null;
      }
      if (!pending.size) return;
      var batch = pending;
      pending = new Map();
      batch.forEach(function (message) {
        try { send(message); } catch (_) { /* a closed socket drops the stale frame */ }
      });
    }
    return {
      push: function (message) {
        if (!message || !message.msg_type) return false;
        // Refresh insertion order so a newer frame of a coalesced kind is
        // flushed after older frames of other kinds (selection vs cursor).
        pending.delete(message.msg_type);
        pending.set(message.msg_type, message);
        if (!timer) timer = setTimeout(flush, delayMs);
        return true;
      },
      flush: flush,
      clear: function () {
        if (timer) {
          clearTimeout(timer);
          timer = null;
        }
        pending.clear();
      },
      size: function () { return pending.size; }
    };
  }

  function resyncInfo(message) {
    var payload = null;
    if (message && typeof message.content === "string") {
      try { payload = JSON.parse(message.content); } catch (_) { payload = null; }
    }
    return {
      reason: payload && payload.reason ? String(payload.reason) : "lagged",
      skipped: payload && typeof payload.skipped === "number" ? payload.skipped : Number(payload && payload.skipped) || 0
    };
  }

  window.GBCollabSocket = {
    closeIfOpen: closeIfOpen,
    startWatchdog: startWatchdog,
    stopWatchdog: stopWatchdog,
    recycleSocket: recycleSocket,
    socketDown: socketDown,
    resetPresence: resetPresence
  };
  window.GBCollabSocket.createEphemeralQueue = createEphemeralQueue;
  window.GBCollabSocket.resyncInfo = resyncInfo;
})(window);

(function (window) {
  function pickColor(seed) {
    const palette = [
      "#FF6B6B", "#4ECDC4", "#45B7D1", "#96CEB4", "#FFEAA7", "#DDA0DD",
      "#98D8C8", "#F7DC6F", "#BB8FCE", "#85C1E9", "#F1948A", "#82E0AA"
    ];
    let h = 0;
    for (let i = 0; i < seed.length; i++) h = (h * 31 + seed.charCodeAt(i)) | 0;
    return palette[Math.abs(h) % palette.length];
  }

  function el(tag, attrs, children) {
    const node = document.createElement(tag);
    if (attrs) for (const k in attrs) {
      if (k === "style" && typeof attrs[k] === "object") Object.assign(node.style, attrs[k]);
      else if (k === "class") node.className = attrs[k];
      else if (k === "html") node.innerHTML = attrs[k];
      else if (k.startsWith("on") && typeof attrs[k] === "function") node.addEventListener(k.slice(2), attrs[k]);
      else if (k === "data" && typeof attrs[k] === "object") {
        for (const dk in attrs[k]) node.dataset[dk] = attrs[k][dk];
      } else node.setAttribute(k, attrs[k]);
    }
    if (children) {
      const list = Array.isArray(children) ? children : [children];
      list.forEach(function (c) {
        if (c == null) return;
        node.appendChild(typeof c === "string" ? document.createTextNode(c) : c);
      });
    }
    return node;
  }

  function avatar(user, size) {
    const px = size || 28;
    const initial = (user.user_name || user.name || "?").trim().charAt(0).toUpperCase();
    const label = user.user_name || user.name || user.user_id;
    return el("span", {
      class: "gb-collab-avatar", title: label,
      role: "img", "aria-label": label,
      data: { userId: user.user_id, color: user.user_color || user.color },
      style: {
        display: "inline-flex", alignItems: "center", justifyContent: "center",
        width: px + "px", height: px + "px", borderRadius: "50%",
        background: user.user_color || user.color || "#3b82f6", color: "#fff",
        fontWeight: "600", fontSize: Math.max(10, Math.floor(px * 0.45)) + "px",
        marginLeft: "-6px", border: "2px solid #0f172a",
        boxShadow: "0 1px 3px rgba(0,0,0,0.4)", position: "relative"
      }, html: escapeHtml(initial)
    });
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c];
    });
  }

  function renderAvatars(container, users) {
    if (!container) return;
    container.innerHTML = "";
    if (!users || !users.length) return;
    const max = container.dataset.maxAvatars ? parseInt(container.dataset.maxAvatars, 10) : 5;
    const overflow = users.length - max;
    const visible = users.slice(0, max);
    visible.forEach(function (u) { container.appendChild(avatar(u)); });
    if (overflow > 0) container.appendChild(el("span", {
      class: "gb-collab-avatar gb-collab-overflow",
      style: {
        display: "inline-flex", alignItems: "center", justifyContent: "center",
        width: "28px", height: "28px", borderRadius: "50%",
        background: "#334155", color: "#f8fafc", fontSize: "11px", fontWeight: "600",
        marginLeft: "-6px", border: "2px solid #0f172a"
      }, html: "+" + overflow
    }));
    container.dataset.userCount = String(users.length);
  }

  function renderPresenceCount(container, count) {
    if (!container) return;
    container.innerHTML = "";
    if (!count || count < 1) return;
    container.appendChild(el("span", {
      class: "gb-collab-count",
      role: "status",
      "aria-live": "polite",
      style: {
        display: "inline-flex", alignItems: "center", justifyContent: "center",
        height: "28px", padding: "0 10px", borderRadius: "999px",
        background: "#334155", color: "#f8fafc", fontSize: "11px", fontWeight: "600"
      },
      html: escapeHtml(tr("collab-collaborators", "Collaborators ({count})", { count: count }))
    }));
    container.dataset.userCount = String(count);
  }

  function tr(key, fallback, vars) {
    var text = fallback;
    if (window.i18n && typeof window.i18n.t === "function") {
      var value = window.i18n.t(key, vars);
      if (value && value !== key) text = value;
    }
    if (vars) Object.keys(vars).forEach(function (name) {
      var pattern = new RegExp("\\{\\s*\\$?" + name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "\\s*\\}", "g");
      text = text.replace(pattern, vars[name]);
    });
    return text;
  }
  function renderTypingIndicator(container, users) {
    if (!container) return;
    container.innerHTML = "";
    if (!users || !users.length) return;
    const names = users.slice(0, 3).map(function (u) { return escapeHtml(u.user_name || u.name); });
    const text = names.length === 1
      ? tr("collab-typing-one", "{name} is typing…", { name: names[0] })
      : names.length === 2
        ? tr("collab-typing-two", "{first} and {second} are typing…", { first: names[0], second: names[1] })
        : tr("collab-typing-many", "{name} and {count} others are typing…", { name: names[0], count: users.length - 1 });
    container.appendChild(el("div", { class: "gb-typing-text", style: { color: "#94a3b8", fontSize: "12px", padding: "4px 8px", fontStyle: "italic" }, html: text }));
  }
  window.GBCollabRender = {
    pickColor: pickColor,
    el: el,
    avatar: avatar,
    escapeHtml: escapeHtml,
    renderAvatars: renderAvatars,
    renderPresenceCount: renderPresenceCount,
    renderTypingIndicator: renderTypingIndicator,
    tr: tr
  };
})(window);
