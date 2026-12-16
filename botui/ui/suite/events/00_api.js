"use strict";
(function (window) {
  "use strict";
  var NS = (window.GBEvents = window.GBEvents || {});
  // Wire status values, never rendered text.
  var STATUS_LIVE = "live";
  var STATUS_UNAVAILABLE = "unavailable";

  function token() {
    try {
      if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        return window.GBSecurity.getToken() || "";
      }
      if (window.GBSession && typeof window.GBSession.token === "function") {
        return window.GBSession.token() || "";
      }
    } catch (e) { /* shared session unavailable */ }
    return "";
  }

  function requestHeaders(withBody) {
    var value = withBody ? { "Content-Type": "application/json" } : {};
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      return security.buildAuthHeaders(value);
    }
    var bearer = token();
    if (bearer) value.Authorization = "Bearer " + bearer;
    return value;
  }

  function request(path, options) {
    var opts = options || {};
    return fetch(path, {
      method: opts.method || "GET",
      headers: requestHeaders(!!opts.body),
      body: opts.body ? JSON.stringify(opts.body) : undefined,
      cache: "no-store"
    }).then(function (response) {
      if (!response.ok) {
        // #3363 — callers distinguish denied (401/403) from unavailable
        // (network/5xx), so the HTTP status travels with the error.
        var error = new Error("events API " + response.status);
        error.status = response.status;
        throw error;
      }
      return response.json();
    }).catch(function (error) {
      if (typeof error.status !== "number") error.status = 0;
      throw error;
    });
  }

  function list() {
    return request("/api/events/dead-letters");
  }

  function replay(idempotencyKey) {
    return request("/api/events/replay", {
      method: "POST",
      body: { idempotency_key: idempotencyKey }
    });
  }

  function publish(eventType, options) {
    var body = { event_type: eventType };
    var opts = options || {};
    ["doc_id", "workspace_id", "actor_id", "webhook_url"].forEach(function (key) {
      if (opts[key]) body[key] = opts[key];
    });
    return request("/api/events/publish", { method: "POST", body: body });
  }

  function streamUrl(types) {
    var scheme = window.location.protocol === "https:" ? "wss:" : "ws:";
    var host = window.location.port === "3000" ? "localhost:8080" : window.location.host;
    // #3475 — "" subscribes to every type (the admin timeline); an omitted
    // argument keeps the historical sheet.exported default.
    var selected = types === undefined ? "sheets.exported" : types;
    /* #3622 — the event socket is same-origin (the suite's /ws proxy forwards
     * the HttpOnly `gb-access-token` cookie to the backend), so the session
     * token never goes in the query string. */
    var query = "?types=" + encodeURIComponent(selected);
    return scheme + "//" + host + "/ws/events" + query;
  }

  // #3475 — the administrator inspector reports its own connection state, so
  // the socket exposes an optional status callback. Filtered consumers
  // (ApiQueue) keep the #2503 automation-status fallback.
  function openStream(types, onEnvelope, options) {
    var opts = options || {};
    var socket;
    try {
      socket = new WebSocket(streamUrl(types));
    } catch (error) {
      if (typeof opts.onStatus === "function") opts.onStatus(STATUS_UNAVAILABLE);
      return function () {};
    }
    var streamFailed = false;
    var intentionalClose = false;
    var fallback = "An unexpected error occurred. Please try again.";
    function notify(status) {
      if (intentionalClose) return;
      if (typeof opts.onStatus === "function") opts.onStatus(status);
    }
    function reportStreamFailure() {
      if (streamFailed || intentionalClose) return;
      streamFailed = true;
      var app = document.getElementById("events-app");
      if (app) app.dataset.source = "stream-error";
      notify(STATUS_UNAVAILABLE);
      if (typeof opts.onStatus === "function") return;
      var status = document.getElementById("events-automation-status");
      if (status) {
        status.textContent = typeof window.gbT === "function"
          ? window.gbT("error-unexpected", fallback)
          : fallback;
      }
    }
    socket.onopen = function () { notify(STATUS_LIVE); };
    socket.onmessage = function (message) {
      var envelope;
      try {
        envelope = JSON.parse(message.data);
      } catch (error) {
        return;
      }
      if (envelope && envelope.event_type) onEnvelope(envelope);
    };
    socket.onerror = function () {
      reportStreamFailure();
    };
    socket.onclose = function () {
      reportStreamFailure();
    };
    return function () {
      intentionalClose = true;
      if (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING) {
        socket.close();
      }
    };
  }

  function ApiDelivery() {
    this.cache = [];
    this.counts = {};
    this.lastKey = "";
    this.deliveredEvents = {};
    this.deliveredKeys = {};
  }
  ApiDelivery.prototype.list = function () {
    return this.cache;
  };
  ApiDelivery.prototype.refresh = function () {
    var self = this;
    return list().then(function (letters) {
      var seen = {};
      var unique = [];
      (letters || []).forEach(function (letter) {
        var key = letter && letter.idempotency_key;
        if (!key || seen[key]) return;
        seen[key] = true;
        unique.push(letter);
        if (letter.event_id && self.deliveredEvents[letter.event_id]) {
          delete self.deliveredEvents[letter.event_id];
          delete self.deliveredKeys[letter.event_id];
        }
      });
      self.cache = unique;
      if (self.cache.length) self.lastKey = self.cache[0].idempotency_key;
      return self.cache;
    });
  };
  ApiDelivery.prototype.replay = function (idempotencyKey) {
    var self = this;
    return replay(idempotencyKey).then(function (result) {
      self.lastKey = idempotencyKey;
      var current = self.counts[idempotencyKey] || 0;
      self.counts[idempotencyKey] = result.deduped ? Math.max(1, current) : Math.max(1, current + 1);
      if (result.event_id) {
        self.deliveredEvents[result.event_id] = true;
        self.deliveredKeys[result.event_id] = idempotencyKey;
      }
      return self.refresh().then(function () {
        return {
          status: result.deduped ? "idempotent" : "delivered",
          key: idempotencyKey,
          count: self.counts[idempotencyKey],
          event_id: result.event_id || ""
        };
      });
    });
  };
  ApiDelivery.prototype.countFor = function (idempotencyKey) {
    return this.counts[idempotencyKey] || 0;
  };
  ApiDelivery.prototype.isDelivered = function (eventId) {
    return !!this.deliveredEvents[eventId];
  };
  ApiDelivery.prototype.deliveredKeyFor = function (eventId) {
    return this.deliveredKeys[eventId] || "";
  };

  function ApiQueue() {
    this.listeners = [];
    this.pollCount = 0;
    this.closeStream = null;
  }
  ApiQueue.prototype.subscribe = function (subscription) {
    this.listeners.push(subscription);
    if (this.closeStream) return;
    var self = this;
    var types = this.listeners
      .map(function (listener) { return listener.event_type; })
      .join(",");
    this.closeStream = openStream(types, function (envelope) {
      self.listeners.forEach(function (listener) {
        if (listener.event_type === envelope.event_type &&
            typeof listener.onEnvelope === "function") {
          listener.onEnvelope(envelope);
        }
      });
    });
  };
  ApiQueue.prototype.publish = function (event) {
    return publish(event.type, {
      doc_id: event.doc_id,
      workspace_id: event.workspace_id,
      actor_id: event.actor_id
    });
  };
  ApiQueue.prototype.pending = function () {
    return 0;
  };

  NS.api = {
    list: list,
    replay: replay,
    publish: publish,
    streamUrl: streamUrl,
    openStream: openStream,
    openAllStream: function (onEnvelope, onStatus) {
      return openStream("", onEnvelope, { onStatus: onStatus });
    },
    ApiDelivery: ApiDelivery,
    ApiQueue: ApiQueue
  };
})(window);
