"use strict";

/* Execution console — streaming progress (#3135 "Streaming").
 *
 * Transport: `GET /api/migrations/:id/events` (server-sent events, #3131).
 * The Migration backend sends an authorized initial snapshot and later durable
 * job snapshots when `updated_at` changes, then closes after a terminal state.
 * Parsed with `fetch` + a stream reader instead of `EventSource` on purpose:
 * EventSource cannot send an Authorization header, and the token must never be
 * appended to a URL. With fetch we send the bearer header 02_api.js already
 * knows how to build and we keep `Last-Event-ID` replay under our control.
 *
 * Reconnect policy — no polling storm:
 *   * the stream stays open until the job is terminal or the console closes;
 *   * on a dropped connection we ask for a replay (`Last-Event-ID`) and
 *     reconcile once with `GET /api/migrations/:id` before rendering again;
 *   * backoff 1 s, 2 s, 4 s, 8 s … capped at 30 s with jitter;
 *   * 401/403/404/405 stop the stream: the operator sees why (no token, no
 *     engine) instead of an endless retry every second. */

(function (namespace) {
  var M = namespace;
  var exec = M.exec;

  var MAX_BACKOFF = 30000;
  var MAX_ATTEMPTS = 8;
  var PREVIEW_TICK = 1200;

  var subscriber = null;
  var controller = null;
  var retryTimer = null;
  var previewTimer = null;
  var attempts = 0;
  var closedByUs = false;

  function notify() {
    if (typeof subscriber === "function") subscriber();
  }

  function setPhase(phase, detail) {
    exec.stream.phase = phase;
    exec.stream.detail = detail || "";
    notify();
  }

  function stopTimers() {
    if (retryTimer) { clearTimeout(retryTimer); retryTimer = null; }
    if (previewTimer) { clearInterval(previewTimer); previewTimer = null; }
  }

  function authHeaders() {
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      return security.buildAuthHeaders({});
    }
    if (window.GBShared && window.GBShared.auth && window.GBShared.auth.headers) {
      return window.GBShared.auth.headers(null, { management: true });
    }
    return {};
  }

  /* --- server-sent events framing -------------------------------------- */

  function parseFrame(raw) {
    var event = { data: "" };
    raw.split("\n").forEach(function (line) {
      if (!line || line.charAt(0) === ":") return;
      var index = line.indexOf(":");
      var field = index === -1 ? line : line.slice(0, index);
      var value = index === -1 ? "" : line.slice(index + 1).replace(/^ /, "");
      if (field === "data") event.data += (event.data ? "\n" : "") + value;
      else if (field === "id") event.id = value;
      else if (field === "event") event.type = value;
      else if (field === "retry") event.retry = Number(value);
    });
    if (!event.data) return null;
    var payload = {};
    try {
      payload = JSON.parse(event.data);
    } catch (err) {
      payload = { kind: "note", message: event.data.slice(0, 200) };
    }
    if (event.id !== undefined) payload.id = payload.id === undefined ? Number(event.id) || event.id : payload.id;
    if (event.type && !payload.kind) payload.kind = event.type;
    if (payload.kind === undefined) payload.kind = "note";
    return payload;
  }

  function applyLine(payload) {
    if (!payload) return;
    var before = exec.stream.lastEventId;
    M.execUtil.ingestEvent(payload);
    if (exec.stream.lastEventId > before) exec.stream.gap = exec.stream.lastEventId - before - 1;
    notify();
  }

  function drain(buffer, onFrame) {
    var separator = buffer.indexOf("\n\n");
    var rest = buffer;
    while (separator !== -1) {
      onFrame(rest.slice(0, separator));
      rest = rest.slice(separator + 2);
      separator = rest.indexOf("\n\n");
    }
    return rest;
  }

  /* --- connection ------------------------------------------------------ */

  var connectionGeneration = 0;
  var snapshotSequence = 0;

  function reconcile() {
    if (typeof M.execApi.snapshot !== "function") return Promise.resolve(null);
    var source = M.state.source;
    var jobId = M.state.jobId;
    var generation = connectionGeneration;
    var sequence = ++snapshotSequence;
    return M.execApi.snapshot().then(function (job) {
      if (source !== M.state.source || jobId !== M.state.jobId ||
          generation !== connectionGeneration || sequence !== snapshotSequence) return null;
      M.execUtil.applySnapshot(job);
      notify();
      return job;
    }).catch(function () {
      /* The reconcile is best-effort: the stream below still carries the truth
       * and the banner already explains an unreachable engine. */
      return null;
    });
  }

  function scheduleReconnect(status) {
    if (closedByUs) return;
    attempts += 1;
    if (attempts > MAX_ATTEMPTS) {
      setPhase("offline", M.t("migration-exec-stream-offline",
        "The live stream is offline. Progress shown below is the last state the server sent."));
      return;
    }
    var base = Math.min(MAX_BACKOFF, 1000 * Math.pow(2, attempts - 1));
    var wait = Math.round(base * (0.75 + Math.random() * 0.5));
    exec.stream.reconnects += 1;
    setPhase("reconnecting", M.t("migration-exec-stream-reconnecting",
      "Reconnecting to the live stream in {seconds} s (attempt {attempt}).", {
        seconds: Math.round(wait / 1000),
        attempt: attempts
      }));
    if (status && status.retry) wait = Math.max(1000, Math.min(MAX_BACKOFF, status.retry));
    retryTimer = setTimeout(function () {
      retryTimer = null;
      open();
    }, wait);
  }

  function open() {
    var url = M.execApi.eventsUrl();
    if (!url) {
      setPhase("unavailable", M.t("migration-exec-stream-no-job",
        "Open a migration job to follow its progress."));
      return;
    }
    stopTimers();
    closedByUs = false;
    setPhase(attempts ? "reconnecting" : "connecting", "");

    var headers = { Accept: "text/event-stream" };
    var auth = authHeaders();
    Object.keys(auth).forEach(function (key) { headers[key] = auth[key]; });
    if (exec.stream.lastEventId) headers["Last-Event-ID"] = String(exec.stream.lastEventId);

    controller = typeof AbortController === "function" ? new AbortController() : null;
    var options = { method: "GET", headers: headers, cache: "no-store" };
    if (controller) options.signal = controller.signal;

    fetch(url, options).then(function (response) {
      if (response.status === 401 || response.status === 403) {
        closedByUs = true;
        setPhase("denied", M.t("migration-exec-stream-denied",
          "The server refused the live stream (HTTP {status}). Sign in as an administrator and reload.", { status: response.status }));
        return null;
      }
      if (response.status === 404 || response.status === 405) {
        closedByUs = true;
        setPhase("unavailable", M.api.describe({ code: "engine_unavailable", status: response.status, path: url }));
        return null;
      }
      if (!response.ok || !response.body) {
        scheduleReconnect({ retry: 0 });
        return null;
      }
      attempts = 0;
      exec.stream.since = new Date().toISOString();
      setPhase("live", "");
      return response.body.getReader();
    }).then(function (reader) {
      if (!reader) return null;
      var decoder = new TextDecoder("utf-8");
      var buffer = "";
      function pump() {
        return reader.read().then(function (chunk) {
          if (chunk.done) {
            scheduleReconnect({ retry: 0 });
            return null;
          }
          buffer += decoder.decode(chunk.value, { stream: true });
          buffer = drain(buffer, function (frame) {
            applyLine(parseFrame(frame));
          });
          return pump();
        });
      }
      return pump();
    }).catch(function (error) {
      if (closedByUs) return null;
      if (error && error.name === "AbortError") return null;
      scheduleReconnect({ retry: 0 });
      return null;
    });
  }

  var previewScopeKey = null;

  function previewScope() {
    return String(M.state.source || "") + "\u0000" +
      String(M.state.jobId === null || M.state.jobId === undefined ? "" : M.state.jobId);
  }

  function previewUnavailable() {
    setPhase("unavailable", M.t("migration-exec-stream-no-fixture",
      "Preview data is not loaded, so the console cannot show progress."));
  }

  /* Preview mode: a local timer stands in for the server stream, and it is the
   * only timer this module ever leaves running. It is cleared on close. */
  function openPreview() {
    var fixture = M.state.source === "preview" ? window.GBMigrationExecPreview : null;
    if (!fixture || typeof fixture.snapshot !== "function") {
      previewUnavailable();
      return;
    }
    var initial;
    try {
      initial = fixture.snapshot();
    } catch (err) {
      previewUnavailable();
      return;
    }
    if (!initial || typeof initial !== "object") {
      previewUnavailable();
      return;
    }
    closedByUs = false;
    previewScopeKey = previewScope();
    exec.stream.since = new Date().toISOString();
    setPhase("live", "");
    M.execUtil.applySnapshot(initial);
    notify();
    if (typeof fixture.tick !== "function") return;
    previewTimer = setInterval(function () {
      if (closedByUs) return;
      if (M.state.source !== "preview" || previewScopeKey !== previewScope()) {
        clearInterval(previewTimer);
        previewTimer = null;
        setPhase("idle", "");
        return;
      }
      if (M.execUtil.isTerminal()) {
        clearInterval(previewTimer);
        previewTimer = null;
        notify();
        return;
      }
      var next;
      try {
        next = fixture.tick();
      } catch (err) {
        clearInterval(previewTimer);
        previewTimer = null;
        previewUnavailable();
        return;
      }
      if (!next || typeof next !== "object") return;
      M.execUtil.applySnapshot(next);
      notify();
    }, PREVIEW_TICK);
  }

  function pollBundle(generation) {
    if (closedByUs || generation !== connectionGeneration) return;
    retryTimer = setTimeout(function () {
      retryTimer = null;
      reconcile().then(function (snapshot) {
        if (closedByUs || generation !== connectionGeneration) return;
        if (!snapshot) {
          setPhase("offline", M.t("migration-exec-stream-offline",
            "The live stream is offline. Progress shown below is the last state the server sent."));
        } else {
          setPhase("live", "");
          if (M.execUtil.isTerminal()) return;
        }
        pollBundle(generation);
      });
    }, 3000);
  }

  function connect() {
    disconnect();
    attempts = 0;
    exec.stream.reconnects = 0;
    exec.stream.gap = 0;
    if (M.state.source === "preview") {
      openPreview();
      return Promise.resolve(true);
    }
    var generation = connectionGeneration;
    return reconcile().then(function (snapshot) {
      if (generation !== connectionGeneration) return false;
      if (snapshot && snapshot.job && snapshot.job.bundle_worker === true) {
        closedByUs = false;
        setPhase("live", "");
        if (!M.execUtil.isTerminal()) pollBundle(generation);
      } else {
        open();
      }
      return true;
    });
  }

  function disconnect() {
    connectionGeneration += 1;
    closedByUs = true;
    stopTimers();
    if (controller) {
      try { controller.abort(); } catch (err) { /* already closed */ }
      controller = null;
    }
    if (exec.stream.phase !== "idle") setPhase("idle", "");
  }

  M.execStream = {
    connect: connect,
    disconnect: disconnect,
    reconcile: reconcile,
    subscribe: function (fn) { subscriber = fn; return M.execStream; },
    isLive: function () { return exec.stream.phase === "live"; }
  };
})(window.GBMigration = window.GBMigration || {});
