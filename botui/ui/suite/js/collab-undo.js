"use strict";
/*
 * Per-user undo, stable anchors and offline merge for the office apps (#3210).
 *
 * The sheet and slides clients each keep ONE browser-wide undo stack, so an
 * undo re-applies the last snapshot — whoever produced it — and persists it
 * with a blind write that reverts a peer's newer value. This module is the JS
 * mirror of the server-side primitives that already exist in
 * `botserver/crates/botsheet/src/collaboration/`:
 *
 *   - `merge.rs`   -> the LWW register ranked by (clock, actor, op id).
 *   - `undo.rs`    -> a stack PER AUTHOR; undo only reverts the caller's own
 *                     edit and only while that actor still wins the register.
 *   - `anchors.rs` -> stable anchor ids that survive row/column shifts and
 *                     become orphaned when the anchored cell is deleted.
 *   - `offline.rs` -> an edit queue replayed on reconnect; offline intent wins
 *                     on a key another actor touched while we were away, and is
 *                     rebased above the highest observed clock so two clients
 *                     that reconnect with the same set converge.
 *
 * Contract for consumers: the app registers adapters (`read`, `apply`,
 * `persist`) once, records every local change with `noteLocal`/`noteBulk`,
 * feeds peer ops to `observeRemote`, and calls `undo()`/`redo()`. Those return
 * `{ ok, applied, skipped, reason }`; the adapter performs the write, so undo
 * is an ordinary inverse op through the same transport — never a REST
 * overwrite of the whole snapshot.
 */
(function (window) {
  var MAX_DEPTH = 100;

  function T(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    if (window.i18n && typeof window.i18n.tOr === "function") {
      return window.i18n.tOr(key, fallback, params);
    }
    return fallback || key;
  }

  function normalize(value) {
    if (value === null || value === undefined) return "";
    return String(value);
  }

  function rank(entry) {
    return [Number(entry.clock) || 0, String(entry.actor || ""), String(entry.id || "")];
  }

  function dominates(a, b) {
    var left = rank(a);
    var right = rank(b);
    for (var i = 0; i < left.length; i++) {
      if (left[i] > right[i]) return true;
      if (left[i] < right[i]) return false;
    }
    return false;
  }

  function Engine() {
    this.reset();
    this.maxDepth = MAX_DEPTH;
  }

  Engine.prototype.reset = function () {
    this.opts = this.opts || {};
    this.actorId = this.opts.actor || "local";
    this.clock = 0;
    this.known = {};
    this.stacks = {};
    this.anchors = {};
    this.nextAnchor = 1;
    this.online = true;
    this.queue = [];
    this.superseded = 0;
    return this;
  };

  Engine.prototype.configure = function (opts) {
    this.opts = Object.assign({}, this.opts, opts || {});
    if (opts && opts.actor) this.actorId = String(opts.actor);
    if (opts && typeof opts.maxDepth === "number" && opts.maxDepth > 0) {
      this.maxDepth = Math.floor(opts.maxDepth);
    }
    return this;
  };

  Engine.prototype.setActor = function (actor) {
    if (actor) this.actorId = String(actor);
    return this.actorId;
  };

  Engine.prototype.actor = function () { return this.actorId; };

  Engine.prototype.tick = function () {
    this.clock += 1;
    return this.clock;
  };

  Engine.prototype.observeClock = function (value) {
    var next = Number(value);
    if (isFinite(next) && next > this.clock) this.clock = next;
    return this.clock;
  };

  Engine.prototype.clockValue = function () { return this.clock; };

  Engine.prototype.stacksFor = function (actor) {
    var id = String(actor || this.actorId);
    if (!this.stacks[id]) this.stacks[id] = { undo: [], redo: [] };
    return this.stacks[id];
  };

  /* ---------------------------------------------------------------- register */

  Engine.prototype.register = function (key) { return this.known[key] || null; };

  /** True while the caller still wins the register for `key`. */
  Engine.prototype.owns = function (key) {
    var winner = this.known[key];
    return !!winner && winner.actor === this.actorId;
  };

  /** Peer op for `key` (from the collaboration socket / op log). */
  Engine.prototype.observeRemote = function (key, op) {
    if (!key || !op) return null;
    var clock = op.clock !== undefined ? op.clock : op.seq;
    var incoming = {
      id: String(op.id || (String(op.actor || "") + ":" + normalize(clock))),
      actor: String(op.actor || ""),
      clock: Number(clock) || 0,
      value: op.value === undefined ? null : op.value
    };
    this.observeClock(incoming.clock);
    var current = this.known[key];
    if (!current || dominates(incoming, current)) {
      this.known[key] = incoming;
      return incoming;
    }
    return current;
  };

  /* ------------------------------------------------------------------ stacks */

  /** Record one local change (inverse kept on the caller's own undo stack). */
  Engine.prototype.noteLocal = function (key, before, after) {
    return this.noteBulk([{ key: key, before: before, after: after }]);
  };

  /** Record an atomic group of local changes (a fill, a paste, a bulk edit). */
  Engine.prototype.noteBulk = function (changes) {
    if (!changes || !changes.length) return null;
    var record = { author: this.actorId, timestamp: Date.now(), changes: [] };
    for (var i = 0; i < changes.length; i++) {
      var change = changes[i] || {};
      if (!change.key) continue;
      var before = change.before === undefined ? null : change.before;
      var after = change.after === undefined ? null : change.after;
      record.changes.push({ key: String(change.key), before: before, after: after });
      var clock = this.tick();
      this.known[change.key] = {
        id: this.actorId + ":" + clock,
        actor: this.actorId,
        clock: clock,
        value: after
      };
      // An edit made while disconnected is buffered for the reconnect replay,
      // so it reaches the server only once the merge policy has been applied.
      if (!this.online) this.enqueue(change.key, after);
    }
    if (!record.changes.length) return null;
    var stacks = this.stacksFor(this.actorId);
    stacks.undo.push(record);
    while (stacks.undo.length > this.maxDepth) stacks.undo.shift();
    stacks.redo.length = 0;
    return record;
  };

  Engine.prototype.matches = function (key, expected) {
    if (!this.opts.read) return true;
    try {
      return normalize(this.opts.read(key)) === normalize(expected);
    } catch (_) {
      return false;
    }
  };

  Engine.prototype.apply = function (key, value) {
    if (!this.opts.apply) return;
    try {
      this.opts.apply(key, value);
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-undo:apply");
    }
  };

  Engine.prototype.persist = function (key, value) {
    if (!this.online) {
      this.enqueue(key, value);
      return;
    }
    if (!this.opts.persist) return;
    var result = null;
    try {
      result = this.opts.persist(key, value);
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-undo:persist");
      this.enqueue(key, value);
      return;
    }
    if (result && typeof result.catch === "function") {
      result.catch(this.enqueue.bind(this, key, value));
    }
  };

  /** Undo/redo one record of the caller's own stack. */
  Engine.prototype.step = function (direction) {
    var stacks = this.stacksFor(this.actorId);
    var undo = direction !== "redo";
    var source = undo ? stacks.undo : stacks.redo;
    var target = undo ? stacks.redo : stacks.undo;
    var record = source.pop();
    if (!record) return { ok: false, reason: "empty", applied: [], skipped: [] };
    var applied = [];
    var skipped = [];
    for (var i = 0; i < record.changes.length; i++) {
      var change = record.changes[i];
      var expected = undo ? change.after : change.before;
      var next = undo ? change.before : change.after;
      if (!this.owns(change.key) || !this.matches(change.key, expected)) {
        skipped.push(change.key);
        continue;
      }
      var clock = this.tick();
      this.known[change.key] = {
        id: this.actorId + ":" + clock,
        actor: this.actorId,
        clock: clock,
        value: next
      };
      this.apply(change.key, next);
      this.persist(change.key, next);
      applied.push({ key: change.key, value: next });
    }
    if (!applied.length) {
      // Keep an honest, unspent step when every target was overwritten: the
      // caller can compare it and retry after the peer is out of the way.
      source.push(record);
      return { ok: false, reason: "overwritten", applied: [], skipped: skipped, retained: true };
    }
    target.push(record);
    return { ok: true, applied: applied, skipped: skipped };
  };

  Engine.prototype.undo = function () { return this.step("undo"); };
  Engine.prototype.redo = function () { return this.step("redo"); };

  /** Read-only preview of the next step; filled in by collab-undo-preview.js. */
  Engine.prototype.preview = function (direction, actor, describe) {
    if (typeof this.plan === "function") return this.plan(direction, actor, describe);
    return {
      ok: false, reason: "unavailable", direction: direction === "redo" ? "redo" : "undo",
      items: [], restorable: [], conflicts: [], gone: [], foreign: [], total: 0, needsReview: false,
    };
  };

  Engine.prototype.undoDepth = function (actor) {
    return this.stacksFor(actor || this.actorId).undo.length;
  };

  Engine.prototype.redoDepth = function (actor) {
    return this.stacksFor(actor || this.actorId).redo.length;
  };

  Engine.prototype.canUndo = function () { return this.undoDepth() > 0; };
  Engine.prototype.canRedo = function () { return this.redoDepth() > 0; };

  /* ----------------------------------------------------------------- offline */

  Engine.prototype.isOnline = function () { return this.online; };

  Engine.prototype.setOnline = function (flag, opts) {
    var was = this.online;
    this.online = flag !== false;
    // A reconnect first folds the ops it missed (so local clocks are above
    // them) and only then replays the queue; `deferFlush` lets the caller own
    // that order instead of flushing from this setter.
    if (!was && this.online && this.opts.autoFlush !== false && !(opts && opts.deferFlush)) {
      this.flush();
    }
    return this.online;
  };

  /** Buffer a local edit made while disconnected; one surviving edit per key. */
  Engine.prototype.enqueue = function (key, value) {
    if (!key) return;
    for (var i = 0; i < this.queue.length; i++) {
      if (this.queue[i].key === key) {
        this.queue[i].value = value;
        this.superseded += 1;
        return;
      }
    }
    this.queue.push({ key: key, value: value });
  };

  Engine.prototype.queueSize = function () { return this.queue.length; };

  /**
   * Fold remote ops (missed while disconnected) with the buffered local intent.
   * Policy: the last local edit per key survives; when another actor won that
   * key meanwhile the replay is rebased above every observed clock, so the
   * offline edit is not silently discarded and both sides converge.
   */
  Engine.prototype.reconcile = function (remote) {
    var state = {};
    var key;
    for (key in this.known) {
      if (Object.prototype.hasOwnProperty.call(this.known, key)) state[key] = this.known[key];
    }
    (remote || []).forEach(function (op) {
      if (op && op.key) state[op.key] = this.observeRemote(op.key, op);
    }.bind(this));

    var maxClock = this.clock;
    for (key in state) {
      if (Object.prototype.hasOwnProperty.call(state, key) && state[key].clock > maxClock) {
        maxClock = state[key].clock;
      }
    }

    var replay = [];
    this.queue.forEach(function (item) {
      var winner = state[item.key];
      // Always strictly above every observed clock: the buffered edit is
      // causally newer than anything the server accepted while we were away.
      var clock = Math.max(maxClock, winner ? winner.clock : 0) + 1;
      replay.push({ key: item.key, value: item.value, clock: clock });
    }.bind(this));

    return { replay: replay, dropped: this.superseded };
  };

  /** Push buffered offline edits through the transport; resolves a summary. */
  Engine.prototype.flush = function () {
    var self = this;
    if (!this.queue.length) {
      return Promise.resolve({ synced: 0, dropped: this.superseded });
    }
    var pending = this.reconcile([]).replay;
    this.queue = [];
    var dropped = this.superseded;
    this.superseded = 0;
    pending.forEach(function (item) {
      self.apply(item.key, item.value);
    });

    // A server that can merge a whole reconnecting batch (the sheet's
    // `offline_replay` frame) gets one request instead of one REST write per
    // cell; the merge decides the winner by the client's claim, not arrival.
    if (this.opts.flushBatch) {
      return Promise.resolve()
        .then(function () { return self.opts.flushBatch(pending); })
        .then(function (reply) {
          if (!reply || reply.ok === false) {
            pending.forEach(function (item) { self.enqueue(item.key, item.value); });
            self.setOnline(false);
            return { synced: 0, failed: pending.length, dropped: dropped };
          }
          return {
            synced: pending.length - (Number(reply.lost) || 0),
            failed: 0,
            dropped: dropped,
            lost: Number(reply.lost) || 0,
            applied: reply.applied,
          };
        })
        .catch(function () {
          pending.forEach(function (item) { self.enqueue(item.key, item.value); });
          self.setOnline(false);
          return { synced: 0, failed: pending.length, dropped: dropped };
        });
    }

    var failed = 0;
    var chain = Promise.resolve();
    pending.forEach(function (item) {
      var winner = self.known[item.key];
      if (winner && winner.actor !== self.actorId) {
        self.observeClock(item.clock);
        var clock = self.tick();
        self.known[item.key] = {
          id: self.actorId + ":" + clock,
          actor: self.actorId,
          clock: self.clock,
          value: item.value
        };
      }
      if (!self.opts.persist) return;
      chain = chain.then(function () {
        var result;
        try {
          result = self.opts.persist(item.key, item.value);
        } catch (_) {
          // A synchronous transport failure is just as much an offline
          // failure as a rejected promise. Keep the intent durable for the
          // next reconnect instead of rejecting flush and losing it.
          failed += 1;
          self.setOnline(false);
          self.enqueue(item.key, item.value);
          return null;
        }
        if (!result || typeof result.then !== "function") return null;
        return result.then(function (reply) {
          // A transport-level rejection must remain durable.  The queue was
          // optimistically drained above, so put this intent back before the
          // next reconnect rather than silently losing it (#3210).
          if (reply && reply.ok === false && !reply.queued) {
            failed += 1;
            self.setOnline(false);
            self.enqueue(item.key, item.value);
          }
          return reply;
        }).catch(function () {
          failed += 1;
          self.setOnline(false);
          self.enqueue(item.key, item.value);
          return null;
        });
      });
    });
    return chain.then(function () {
      return { synced: pending.length - failed, failed: failed, dropped: dropped };
    });
  };

  Engine.prototype.t = function (key, fallback, params) { return T(key, fallback, params); };

  if (!window.GBUndoEngine) {
    window.GBUndoEngine = new Engine();
    window.GBUndoEngine.Engine = Engine;
  }
  if (typeof window.addEventListener === "function" && window.GBUndoEngine && !window.GBUndoEngine.__onlineBound) {
    window.GBUndoEngine.__onlineBound = true;
    window.addEventListener("offline", function () { window.GBUndoEngine.setOnline(false); });
    window.addEventListener("online", function () { window.GBUndoEngine.setOnline(true); });
  }
})(typeof window !== "undefined" ? window : globalThis);
