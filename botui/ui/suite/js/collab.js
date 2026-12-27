(function (window) {
  const RECONNECT_DELAY_MS = 2000;
  const BACKOFF_MAX_MS = 30000;
  const MAX_RECONNECT_ATTEMPTS = 5;
  const TERMINAL_REASON = /(?:policy|forbidden|unauthori[sz]ed|not found|denied|reject|\b(?:401|403|404|405)\b)/i;
  const HEARTBEAT_MS = 25000;
  const TYPING_AWAY_MS = 4000;
  const STATUS_ID = "gb-collab-status";
  const STORAGE_KEYS = { TOKEN: "gb-access-token", WS_TOKEN: "gb-ws-token", USER: "gb-user-data" };
  function readUser() {
    try {
      const raw = localStorage.getItem(STORAGE_KEYS.USER);
      if (raw) {
        const u = JSON.parse(raw);
        if (u && (u.id || u.sub || u.user_id)) return {
          id: u.id || u.sub || u.user_id,
          name: u.display_name || u.name || u.email || "User",
          color: u.color || pickColor(u.id || u.sub || u.user_id)
        };
      }
    } catch (_) { window.gbLogError ? gbLogError(_, "readUser") : console.error("readUser", _); }
    const id = "anon-" + Math.random().toString(36).slice(2, 10);
    return { id: id, name: "Guest", color: pickColor(id) };
  }
  // #3705 — a cookie-only SSO session has no JS-readable token: the
  // `gb-access-token` cookie is HttpOnly on purpose. Ask the shared
  // `GBSession` helper first (it may legitimately hold one on an embedded or
  // legacy host), and fall back to the old storage keys only for those hosts.
  // An empty result is not a failure: the browser sends the cookie with the
  // same-origin WebSocket upgrade and the server authenticates from it.
  function readToken() {
    try {
      const session = window.GBSession;
      if (session && typeof session.token === "function") {
        const live = session.token();
        if (live) return live;
      }
      const ws = localStorage.getItem(STORAGE_KEYS.WS_TOKEN) ||
        sessionStorage.getItem(STORAGE_KEYS.WS_TOKEN) || "";
      if (ws) return ws;
      const rest = localStorage.getItem(STORAGE_KEYS.TOKEN) ||
        sessionStorage.getItem(STORAGE_KEYS.TOKEN) || "";
      return rest.indexOf("eyJ") === 0 ? rest : "";
    } catch (_) { return ""; }
  }
  window.setGBWSToken = function (token) {
    try {
      ["localStorage", "sessionStorage"].forEach(function (name) {
        const store = window[name];
        if (!store) return;
        if (token) store.setItem(STORAGE_KEYS.WS_TOKEN, token);
        else store.removeItem(STORAGE_KEYS.WS_TOKEN);
      });
    } catch (_) {   }
  };
  var R = window.GBCollabRender;
  var pickColor = R.pickColor;
  var el = R.el;
  var avatar = R.avatar;
  var escapeHtml = R.escapeHtml;
  var renderAvatars = R.renderAvatars;
  var renderPresenceCount = R.renderPresenceCount;
  var renderTypingIndicator = R.renderTypingIndicator;
  var tr = R.tr;
  function T(key, fallback) { return window.gbT ? window.gbT(key, fallback) : fallback; }
  function audienceApi() { return window.GBCollabAudience || null; }
  function audienceInput(opts) {
    return {
      classification: opts && (opts.classification || opts.classificationLevel),
      role: opts && (opts.role || opts.audienceRole),
      isGuest: !!(opts && opts.isGuest),
      isAnonymous: !!(opts && opts.isAnonymous)
    };
  }
  function defaultUrl(app, docId) {
    const loc = window.location;
    const proto = loc.protocol === "https:" ? "wss:" : "ws:";
    return proto + "//" + loc.host + "/ws/" + app + "/" + encodeURIComponent(docId);
  }
  function GBCollab() { this.opts = {}; this.user = readUser(); this.knownUsers = new Map(); this._audienceIds = new Set(); this._audience = audienceInput({}); this._audienceCount = 0; this.callbacks = {}; this.collaboratorsEl = null; this.typingEl = null; this.connected = false; this.ws = null; this.disposed = false; this.reconnectAttempts = 0; this.terminal = false; this._manualClose = false; this._ephemeral = null; this.resync = null; this._watchdogTimer = null; this._pongSupported = false; this._pingOutstanding = false; this._pingSentAt = 0; this._socketStartedAt = 0; }
  GBCollab.prototype._init = function (opts) {
    this._stopHeartbeat();
    if (window.GBCollabSocket && window.GBCollabSocket.stopWatchdog) window.GBCollabSocket.stopWatchdog(this);
    if (this.reconnectTimer) { clearTimeout(this.reconnectTimer); this.reconnectTimer = null; }
    if (this.typingTimer) { clearTimeout(this.typingTimer); this.typingTimer = null; }
    if (this._ephemeral) this._ephemeral.clear();
    if (this.ws) { this._wsGeneration = (this._wsGeneration || 0) + 1; var oldSocket = this.ws; this.ws = null; try { oldSocket.close(); } catch (_) {} }
    this.opts = opts || {};
    this.app = this.opts.app; this.docId = this.opts.docId;
    this.url = this.opts.url || defaultUrl(this.app, this.docId);
    this.ws = null; this.connected = false; this.reconnectTimer = null; this.heartbeatTimer = null; this.typingTimer = null; this._watchdogTimer = null;
    this._pongSupported = false; this._pingOutstanding = false; this._pingSentAt = 0; this._socketStartedAt = 0;
    this.host = this.opts.host || null; this.statusNode = null; this.disposed = false;
    this.reconnectAttempts = 0; this.terminal = false; this._manualClose = false;
    this.user = readUser(); this.lastSeq = this.opts.lastSeq || 0; this.resync = null;
    this.knownUsers = new Map(); this._audienceIds = new Set(); this._audience = audienceInput(this.opts); this._audienceCount = 0;
    this.callbacks = {
      onPresence: this.opts.onPresence || function () {},
      onTyping: this.opts.onTyping || function () {},
      onSelection: this.opts.onSelection || function () {},
      onMessage: this.opts.onMessage || function () {},
      onEdit: this.opts.onEdit || function () {},
      onConnect: this.opts.onConnect || function () {},
      onDisconnect: this.opts.onDisconnect || function () {},
      onResync: this.opts.onResync || null
    };
    if (this._ephemeral) this._ephemeral.clear(); this._ephemeral = window.GBCollabSocket && window.GBCollabSocket.createEphemeralQueue
      ? window.GBCollabSocket.createEphemeralQueue(33, function (message) { this._sendRaw(message); }.bind(this))
      : null;
    this.collaboratorsEl = this.opts.collaboratorsEl || document.getElementById("collaborators");
    this.typingEl = this.opts.typingEl || document.getElementById("typing-indicator");
  };
  GBCollab.prototype._policy = function () {
    var A = audienceApi();
    return A ? A.policy(this._audience || {}) : null;
  };
  GBCollab.prototype.setAudience = function (input) {
    var A = audienceApi();
    this._audience = Object.assign({}, this._audience || {}, input || {});
    if (A && typeof A.setContext === "function") A.setContext(this._audience);
    if (!this._audienceIds) this._audienceIds = new Set(); if (!this.knownUsers) this.knownUsers = new Map();
    this._audienceIds.clear(); this.knownUsers.clear();
    this._audienceCount = 0;
    this._renderPresence();
    if (this.callbacks && this.callbacks.onPresence) this.callbacks.onPresence([]);
    return this._policy();
  };
  GBCollab.prototype.getAudience = function () { return this._policy(); };
  GBCollab.prototype._audienceCountOf = function () { return this._audienceIds.size; };
  GBCollab.prototype.connect = function (opts) {
    this._init(opts || this.opts);
    this.setAudience(this._audience);
    if (!this.app || !this.docId) {
      console.warn("[GBCollab] app and docId required");
      return null;
    }
    var HAS_REALTIME = { docs: true, sheet: true, slides: true, canvas: true };
    if (!this.opts.url && HAS_REALTIME[this.app] !== true) {
      console.info("[GBCollab] no realtime route for '" + this.app + "'; using REST presence");
      this.callbacks.onDisconnect();
      return null;
    }
    this.reconnectAttempts = 0; this.terminal = false; this._manualClose = false; this._clearUnavailable();
    this._open();
    return this;
  };
  GBCollab.prototype._open = function () {
    this._manualClose = false;
    if (this.reconnectTimer) { clearTimeout(this.reconnectTimer); this.reconnectTimer = null; }
    this._stopHeartbeat();
    if (window.GBCollabSocket && window.GBCollabSocket.stopWatchdog) window.GBCollabSocket.stopWatchdog(this);
    this._wsGeneration = (this._wsGeneration || 0) + 1;
    var previous = this.ws; this.ws = null;
    if (previous) { try { if (previous.readyState !== 3) previous.close(); } catch (_) {} }
    if (previous || (this.knownUsers && this.knownUsers.size) || (this._audienceIds && this._audienceIds.size) || this.resync) {
      if (window.GBCollabSocket && window.GBCollabSocket.resetPresence) window.GBCollabSocket.resetPresence(this);
    }
    this.resync = null; this._pongSupported = false; this._pingOutstanding = false; this._pingSentAt = 0;
    const token = readToken();
    // Never duplicate a token that an explicit `url` already carries. When
    // there is no readable token, connect clean and let the HttpOnly cookie
    // authenticate the upgrade (#3705) — no credential in the URL.
    const hasTokenParam = /(?:^\?|[?&])token=/.test(this.url);
    const sep = this.url.indexOf("?") === -1 ? "?" : "&";
    const wsUrl = token && !hasTokenParam
      ? this.url + sep + "token=" + encodeURIComponent(token)
      : this.url;
    this._socketStartedAt = Date.now();
    let ws;
    try { ws = new WebSocket(wsUrl); }
    catch (e) { console.warn("[GBCollab] WebSocket ctor failed", e); this._scheduleReconnect(); return; }
    this.ws = ws; const generation = this._wsGeneration;
    if (window.GBCollabSocket && window.GBCollabSocket.startWatchdog) window.GBCollabSocket.startWatchdog(this, ws, generation);
    ws.addEventListener("open", function () {
      if (generation !== this._wsGeneration || ws !== this.ws) return;
      this.connected = true;
      this.reconnectAttempts = 0;
      this.terminal = false;
      this.resync = null; this._pongSupported = false; this._pingOutstanding = false; this._pingSentAt = 0;
      if (this._ephemeral) this._ephemeral.clear();
      this._clearUnavailable();
      this._sendRaw({ msg_type: "hello", user_id: this.user.id, user_name: this.user.name, user_color: this.user.color, doc_id: this.docId });
      this._startHeartbeat(ws, generation);
      this._catchUp();
      this.callbacks.onConnect(this.user);
    }.bind(this));
    ws.addEventListener("message", function (ev) {
      if (generation !== this._wsGeneration || ws !== this.ws) return;
      let msg = null;
      try { msg = JSON.parse(ev.data); } catch (_) { return; }
      if (!msg || !msg.msg_type) return;
      if (msg.msg_type === "pong") { this._pongSupported = true; this._pingOutstanding = false; this._lastPongAt = Date.now(); }
      this._dispatch(msg);
    }.bind(this));
    ws.addEventListener("close", function (ev) {
      if (generation !== this._wsGeneration || ws !== this.ws) return;
      this._wsGeneration = (this._wsGeneration || 0) + 1;
      this.ws = null;
      window.GBCollabSocket.socketDown(this, ev);
    }.bind(this));
    ws.addEventListener("error", function () {
      if (generation !== this._wsGeneration || ws !== this.ws) return;
      window.GBCollabSocket.recycleSocket(this, ws);
    }.bind(this));
  };
  GBCollab.prototype._isTerminalClose = function (ev) {
    if (!ev) return false;
    const code = ev.code;
    const reason = ev.reason || "";
    return code === 1008 || (code === 1006 && TERMINAL_REASON.test(reason));
  };
  GBCollab.prototype._showUnavailable = function () {
    if (this.disposed) return;
    var host = typeof this.host === "function" ? this.host() : this.host; if (!host && !this.host) host = document.body;
    if (!host || !host.isConnected) return;
    let node = this.statusNode || document.getElementById(STATUS_ID);
    if (!node) node = el("div", { id: STATUS_ID, class: "gb-collab-status", role: "status", "aria-live": "polite", style: { position: host === document.body ? "fixed" : "absolute", right: "12px", bottom: "12px", zIndex: "9999", display: "flex", alignItems: "center", gap: "10px", padding: "10px 14px", borderRadius: "8px", background: "#7f1d1d", color: "#f8fafc", font: "13px sans-serif", boxShadow: "0 4px 16px rgba(0,0,0,.4)" } });
    if (node.parentNode !== host) host.appendChild(node);
    this.statusNode = node; node.innerHTML = "";
    node.appendChild(el("span", { class: "gb-collab-status-text" },
      T("collab-unavailable", "Collaboration unavailable")));
    node.appendChild(el("button", { type: "button", class: "gb-collab-retry",
      onclick: function () { this.retry(); }.bind(this) }, T("collab-retry", "Retry")));
  };
  GBCollab.prototype._clearUnavailable = function () {
    const node = this.statusNode || document.getElementById(STATUS_ID); if (node && node.parentNode) node.parentNode.removeChild(node); this.statusNode = null;
  };
  GBCollab.prototype.retry = function () {
    if (this.reconnectTimer) { clearTimeout(this.reconnectTimer); this.reconnectTimer = null; }
    this.reconnectAttempts = 0;
    this.terminal = false;
    this._clearUnavailable();
    this._open();
  };
  GBCollab.prototype._scheduleReconnect = function (ev) {
    if (this.disposed || this.reconnectTimer || this.terminal) return;
    if (this._isTerminalClose(ev) || this.reconnectAttempts >= MAX_RECONNECT_ATTEMPTS) {
      this.terminal = true;
      this._showUnavailable();
      return;
    }
    const wait = Math.min(RECONNECT_DELAY_MS * Math.pow(2, this.reconnectAttempts), BACKOFF_MAX_MS);
    this.reconnectAttempts += 1;
    this.reconnectTimer = setTimeout(function () {
      this.reconnectTimer = null;
      this._open();
    }.bind(this), wait);
  };
  GBCollab.prototype._startHeartbeat = function (ws, generation) {
    this._stopHeartbeat();
    var timer = setInterval(function () {
      if (this.heartbeatTimer !== timer) { clearInterval(timer); return; }
      if (this.disposed || this._manualClose || generation !== this._wsGeneration || ws !== this.ws || ws.readyState !== 1) {
        clearInterval(timer); this.heartbeatTimer = null; return;
      }
      if (this._pingOutstanding && (this._pongSupported || (this.opts && this.opts.requirePong))) {
        window.GBCollabSocket.recycleSocket(this, ws); return;
      }
      this._pingOutstanding = true; this._pingSentAt = Date.now();
      this._sendRaw({ msg_type: "ping" });
    }.bind(this), HEARTBEAT_MS);
    this.heartbeatTimer = timer;
  };
  GBCollab.prototype._stopHeartbeat = function () {
    if (this.heartbeatTimer) { clearInterval(this.heartbeatTimer); this.heartbeatTimer = null; }
  };
  GBCollab.prototype._catchUp = function () {
    if (!this.opts.opLogUrl || !this.callbacks.onEdit || !this.lastSeq) return;
    const url = this.opts.opLogUrl(this.docId, this.lastSeq);
    fetch(url)
      .then(function (r) { return r.ok ? r.json() : null; })
      .catch(function () { return null; })
      .then(function (data) {
        if (!data || !data.ops || !data.ops.length) return;
        const seqOf = this.opts.opSeqOf || function (op) { return op.seq; };
        data.ops.forEach(function (op) {
          const seq = seqOf(op);
          if (seq && seq <= this.lastSeq) return;
          if (seq) this.lastSeq = seq;
          this.callbacks.onEdit(op);
        }.bind(this));
      }.bind(this));
  };
  GBCollab.prototype._visibleUsers = function () {
    var A = audienceApi();
    var users = Array.from(this.knownUsers.values());
    return A ? A.visibleUsers(this._policy(), users, this.user.id) : users;
  };
  GBCollab.prototype._allows = function (kind) {
    var A = audienceApi();
    if (!A) return true;
    var pol = this._policy();
    if (kind === "cursor") return A.cursorAllowed(pol);
    if (kind === "selection") return A.selectionAllowed(pol);
    if (kind === "typing") return A.typingAllowed(pol);
    if (kind === "mention") return A.mentionsAllowed(pol);
    return true;
  };
  GBCollab.prototype._dispatch = function (msg) {
    const t = msg.msg_type;
    var A = audienceApi();
    var pol = this._policy();
    if (t === "resync") {
      this.resync = window.GBCollabSocket.resyncInfo(msg);
      if (this.callbacks.onResync) this.callbacks.onResync(this.resync);
      else this.callbacks.onMessage(msg);
      return;
    }
    if (t === "join" || t === "leave" || t === "presence" || t === "pong") {
      if (msg.user_id && msg.user_id !== this.user.id) {
        if (t === "leave") this._audienceIds.delete(msg.user_id);
        else this._audienceIds.add(msg.user_id);
        if (pol && pol.presence === "full") {
          if (t === "leave") this.knownUsers.delete(msg.user_id);
          else this.knownUsers.set(msg.user_id, msg);
        } else if (t === "leave") {
          this.knownUsers.delete(msg.user_id);
        } else {
          this.knownUsers.set(msg.user_id, msg);
        }
      }
      this._audienceCount = this._audienceIds.size;
      if (pol && (pol.presence === "count" || pol.presence === "none")) this.knownUsers.clear();
      this._renderPresence();
      this.callbacks.onPresence(this._visibleUsers());
      return;
    }
    if (A && (t === "cursor" || t === "cell_select") && !A.cursorAllowed(pol)) return;
    if (A && t === "selection" && !A.selectionAllowed(pol)) return;
    if (A && (t === "typing_start" || t === "typing_stop") && !A.typingAllowed(pol)) return;
    if (A && t === "mention" && !A.mentionsAllowed(pol)) return;
    if (t === "typing_start" || t === "typing_stop") this.callbacks.onTyping(msg);
    else if (t === "selection") this.callbacks.onSelection(msg);
    else if (t === "edit" || t === "cell_update" || t === "slide_update" || t === "plan_update") {
      if (typeof msg.seq === "number" && msg.seq > this.lastSeq) this.lastSeq = msg.seq;
      this.callbacks.onEdit(msg);
    } else if (t === "mention") this._toastMention(msg);
    else this.callbacks.onMessage(msg);
  };
  GBCollab.prototype._renderPresence = function () {
    var pol = this._policy();
    if (pol && (pol.presence === "count" || pol.presence === "none") && typeof renderPresenceCount === "function") {
      renderPresenceCount(this.collaboratorsEl, this._audienceCount || 0);
      return;
    }
    if (this.collaboratorsEl) renderAvatars(this.collaboratorsEl, this._visibleUsers());
  };
  GBCollab.prototype._toastMention = function (msg) {
    const text = (msg.from_user_name || msg.user_name || "Someone") + " mentioned you: " + (msg.content || msg.data || "");
    if (window.GBSuite && window.GBSuite.toast) window.GBSuite.toast(text, "info");
    else console.info("[GBCollab mention]", text);
  };
  GBCollab.prototype._sendRaw = function (obj) {
    if (!this.ws || this.ws.readyState !== 1) return false;
    try { this.ws.send(JSON.stringify(obj)); return true; }
    catch (e) { return false; }
  };
  GBCollab.prototype.send = function (type, payload) {
    if (type === "cursor" || type === "cell_select") { if (!this._allows("cursor")) return false; }
    else if (type === "selection") { if (!this._allows("selection")) return false; }
    else if (type === "typing_start" || type === "typing_stop") { if (!this._allows("typing")) return false; }
    else if (type === "mention") { if (!this._allows("mention")) return false; }
    const msg = Object.assign({ msg_type: type, user_id: this.user.id, user_name: this.user.name, user_color: this.user.color, doc_id: this.docId, timestamp: Date.now() }, payload || {});
    if ((type === "cursor" || type === "cell_select" || type === "selection") && this.ws && this.ws.readyState === 1 && this._ephemeral) return this._ephemeral.push(msg);
    return this._sendRaw(msg);
  };
  function positionPayload(position, col) {
    const payload = {};
    if (col === undefined) payload.position = position;
    else { payload.row = position; payload.col = col; }
    return payload;
  }
  GBCollab.prototype.sendCursor = function (position, col) {
    if (!this._allows("cursor")) return false;
    if (position === undefined || position === null) return this.send("cursor", {});
    return this.send("cursor", positionPayload(position, col));
  };
  GBCollab.prototype.sendTypingStart = function (position, col) {
    if (!this._allows("typing")) return false;
    this._typingActive = true;
    if (position === undefined || position === null) return this.send("typing_start", {});
    return this.send("typing_start", positionPayload(position, col));
  };
  GBCollab.prototype.sendTypingStop = function () {
    this._typingActive = false;
    return this.send("typing_stop");
  };
  GBCollab.prototype.debouncedTypingStart = function (position, col) {
    if (!this._allows("typing")) return false;
    this.sendTypingStart(position, col);
    if (this.typingTimer) clearTimeout(this.typingTimer);
    this.typingTimer = setTimeout(function () { this.sendTypingStop(); }.bind(this), TYPING_AWAY_MS);
    return true;
  };
  GBCollab.prototype.sendSelection = function (start, end, extra) {
    if (!this._allows("selection")) return false;
    const data = Object.assign({ start: start, end: end }, extra || {});
    return this.send("selection", { position: start, content: JSON.stringify(data) });
  };
  GBCollab.prototype.sendMention = function (toUserId, message, position) {
    if (!this._allows("mention")) return false;
    return this.send("mention", { position: position, content: JSON.stringify({ to_user_id: toUserId, message: message }) });
  };
  GBCollab.prototype.sendEdit = function (opts) {
    opts = opts || {};
    if (opts.row !== undefined && opts.col !== undefined) {
      const payload = { row: opts.row, col: opts.col, content: opts.content, value: opts.content, length: opts.length, format: opts.format, removeLength: opts.removeLength };
      return this.send("edit", payload);
    }
    return this.send("edit", { position: opts.position, content: opts.content, value: opts.content, length: opts.length, format: opts.format, removeLength: opts.removeLength });
  };
  GBCollab.prototype.disconnect = function () {
    if (this.reconnectTimer) { clearTimeout(this.reconnectTimer); this.reconnectTimer = null; }
    this._manualClose = true; this.terminal = false;
    this._stopHeartbeat();
    window.GBCollabSocket.stopWatchdog(this);
    if (this.typingTimer) { clearTimeout(this.typingTimer); this.typingTimer = null; }
    if (this._ephemeral) this._ephemeral.clear();
    this.connected = false; this._pingOutstanding = false; this.resync = null;
    this._wsGeneration = (this._wsGeneration || 0) + 1;
    var ws = this.ws; this.ws = null;
    if (ws) { try { if (ws.readyState !== 3) ws.close(); } catch (_) { window.gbLogError ? gbLogError(_, "disconnect") : console.error("disconnect", _); } }
    window.GBCollabSocket.resetPresence(this);
    if (this.callbacks && this.callbacks.onDisconnect) this.callbacks.onDisconnect();
    this._clearUnavailable();
  };
  // #4128 — window teardown: retire the notice and every pending retry.
  GBCollab.prototype.dispose = function () {
    this.disposed = true; this._manualClose = true; this.terminal = false;
    if (this.reconnectTimer) { clearTimeout(this.reconnectTimer); this.reconnectTimer = null; } if (this.typingTimer) { clearTimeout(this.typingTimer); this.typingTimer = null; }
    this._stopHeartbeat(); window.GBCollabSocket.stopWatchdog(this); this.connected = false;
    this._pingOutstanding = false; this.resync = null;
    if (this._ephemeral) this._ephemeral.clear();
    this._wsGeneration = (this._wsGeneration || 0) + 1;
    var ws = this.ws; this.ws = null;
    if (ws) { try { if (ws.readyState !== 3) ws.close(); } catch (_) { window.gbLogError ? gbLogError(_, "dispose") : console.error("dispose", _); } }
    this._clearUnavailable(); this.host = null;
  };
  GBCollab.prototype.getUser = function () { return this.user; };
  GBCollab.prototype.getKnownUsers = function () { return this._visibleUsers(); };
  GBCollab.prototype.getAudienceCount = function () { return this._audienceCountOf(); };
  GBCollab.prototype.isConnected = function () { return !!(this.connected && this.ws && this.ws.readyState === 1); };
  GBCollab.prototype.getResyncState = function () { return this.resync; };
  GBCollab.helpers = { renderAvatars: renderAvatars, renderPresenceCount: renderPresenceCount, renderTypingIndicator: renderTypingIndicator, avatar: avatar, pickColor: pickColor, escapeHtml: escapeHtml, el: el };
  window.GBCollab = new GBCollab();
  window.GBCollab.helpers = GBCollab.helpers;
})(window);
