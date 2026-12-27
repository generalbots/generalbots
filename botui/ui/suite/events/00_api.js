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
    if (withBody) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) value["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      var secured = security.buildAuthHeaders(value);
      if (!secured["X-CSRF-Token"] && value["X-CSRF-Token"]) {
        secured["X-CSRF-Token"] = value["X-CSRF-Token"];
      }
      return secured;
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
      credentials: "same-origin",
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

  // #4321 — confirmed replay receipts live module-wide so a controller or
  // queue refresh never resets the last server outcome. This is a receipt
  // cache, not a delivery counter; the server ledger is the authority.
  var sharedOutcomes = {};
  var sharedEventKeys = {};
  var sharedLastOutcome = null;

  function ApiDelivery() {
    this.cache = [];
    this.lastKey = sharedLastOutcome ? sharedLastOutcome.key : "";
    this.lastOutcome = sharedLastOutcome;
    this.listStale = false;
    this.refreshErrorStatus = 0;
  }
  ApiDelivery.prototype.list = function () {
    return this.cache;
  };
  ApiDelivery.prototype.isStale = function () {
    return !!this.listStale;
  };
  ApiDelivery.prototype.adopt = function (letters) {
    var seen = {};
    var unique = [];
    (letters || []).forEach(function (letter) {
      var key = letter && letter.idempotency_key;
      if (!key || seen[key]) return;
      seen[key] = true;
      unique.push(letter);
    });
    this.cache = unique;
    if (!this.lastKey && this.cache.length) this.lastKey = this.cache[0].idempotency_key;
    return this.cache;
  };
  ApiDelivery.prototype.refresh = function () {
    var self = this;
    return list().then(function (letters) {
      self.listStale = false;
      self.refreshErrorStatus = 0;
      return self.adopt(letters);
    }, function (error) {
      self.listStale = true;
      self.refreshErrorStatus = error && typeof error.status === "number" ? error.status : 0;
      throw error;
    });
  };
  ApiDelivery.prototype.replay = function (idempotencyKey) {
    var self = this;
    self.lastKey = idempotencyKey;
    return replay(idempotencyKey).then(function (result) {
      var outcome = {
        status: result && result.deduped ? "idempotent" : "delivered",
        key: idempotencyKey,
        deduped: !!(result && result.deduped),
        event_id: (result && result.event_id) || "",
        receipt: {
          idempotency_key: idempotencyKey,
          event_id: (result && result.event_id) || "",
          subscription_id: (result && result.subscription_id) || "",
          status_code: result && typeof result.status_code === "number" ? result.status_code : 0,
          attempt_count: result && typeof result.attempt_count === "number" ? result.attempt_count : 0,
          delivered_at: (result && result.delivered_at) || ""
        },
        stale: false
      };
      self.lastKey = idempotencyKey;
      self.lastOutcome = outcome;
      sharedLastOutcome = outcome;
      sharedOutcomes[idempotencyKey] = outcome;
      if (outcome.event_id) sharedEventKeys[outcome.event_id] = idempotencyKey;
      // A confirmed replay resolves even when the following list read fails.
      // The stale marker is separate from the receipt.
      return self.refresh().then(function () {
        return outcome;
      }, function (error) {
        outcome.stale = true;
        outcome.refresh_status = error && typeof error.status === "number" ? error.status : 0;
        return outcome;
      });
    });
  };
  ApiDelivery.prototype.countFor = function (idempotencyKey) {
    return sharedOutcomes[idempotencyKey] ? 1 : 0;
  };
  ApiDelivery.prototype.outcomeFor = function (idempotencyKey) {
    return sharedOutcomes[idempotencyKey] || null;
  };
  ApiDelivery.prototype.isDelivered = function (eventId) {
    return !!sharedEventKeys[eventId];
  };
  ApiDelivery.prototype.deliveredKeyFor = function (eventId) {
    return sharedEventKeys[eventId] || "";
  };

  function ApiQueue() {
    this.listeners = [];
    this.pollCount = 0;
    this.closeStream = null;
    this.status = "idle";
    this.onStatus = null;
  }
  ApiQueue.prototype.subscribe = function (subscription) {
    this.listeners.push(subscription);
    if (this.closeStream) return;
    var self = this;
    var types = this.listeners
      .map(function (listener) { return listener.event_type; })
      .join(",");
    this.status = "connecting";
    this.closeStream = openStream(types, function (envelope) {
      self.listeners.forEach(function (listener) {
        if (listener.event_type === envelope.event_type &&
            typeof listener.onEnvelope === "function") {
          listener.onEnvelope(envelope);
        }
      });
    }, {
      onStatus: function (status) {
        self.status = status;
        if (typeof self.onStatus === "function") self.onStatus(status);
      }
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
  ApiQueue.prototype.close = function () {
    if (typeof this.closeStream === "function") this.closeStream();
    this.closeStream = null;
    this.listeners = [];
    this.status = "idle";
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
