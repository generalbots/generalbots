"use strict";
/*
 * Reconnect replay for the sheet (#3210).
 *
 * The shared undo engine buffers offline edits keyed by a stable anchor. On
 * reconnect it hands that batch here instead of writing one REST cell at a
 * time: the batch travels as one `offline_replay` control frame, the server
 * ranks it by the client's claim and answers `offline_merged`, so two authors
 * reconnecting from the same cursor converge instead of racing the version
 * cursor. The reply is addressed to this connection, so this module owns the
 * one-shot resolver and repaints only the cells the server kept.
 */
(function (window) {
  function create(ctx) {
    var pending = null;

    function flush(items) {
      var ops = [];
      (items || []).forEach(function (item) {
        var point = null;
        if (typeof ctx.pointOf === "function") point = ctx.pointOf(item.key);
        if (!point) {
          var parts = String(item.key == null ? "" : item.key).split(",");
          var row = parseInt(parts[0], 10);
          var col = parseInt(parts[1], 10);
          if (!isNaN(row) && !isNaN(col)) {
            point = { space: ctx.sheetIndex(), row: row, col: col };
          }
        }
        if (!point) return;
        ops.push({
          worksheet_index: point.space,
          row: point.row,
          col: point.col,
          value: item.value,
          clock: Number(item.clock) || 0,
        });
      });
      if (!ops.length) return Promise.resolve({ ok: true, applied: 0, lost: 0 });
      return new Promise(function (resolve) {
        pending = resolve;
        if (!ctx.send({ since: ctx.cursor(), ops: ops })) {
          pending = null;
          resolve({ ok: false });
          return;
        }
        setTimeout(function () {
          if (pending === resolve) {
            pending = null;
            resolve({ ok: false });
          }
        }, 15000);
      });
    }

    function consume(msg) {
      if (!pending || !msg) return false;
      if (msg.msg_type !== "offline_merged" && msg.msg_type !== "refused") return false;
      var resolve = pending;
      pending = null;
      if (msg.msg_type === "offline_merged") {
        (msg.applied || []).forEach(function (cell) {
          if (cell && typeof ctx.apply === "function") ctx.apply(cell);
        });
        if (Number(msg.lost) > 0 && typeof ctx.refresh === "function") ctx.refresh();
        resolve({ ok: true, applied: (msg.applied || []).length, lost: Number(msg.lost) || 0 });
      } else {
        if (typeof ctx.reload === "function") {
          try { ctx.reload(); } catch (error) { /* reload is best effort */ }
        }
        resolve({
          ok: false,
          refused: msg.code || msg.reason || "refused",
          reason: msg.reason || null,
          worksheet: msg.worksheet || null,
          address: msg.address || null,
          message: msg.message || null,
          current_value: msg.current_value
        });
      }
      return true;
    }

    return { flush: flush, consume: consume };
  }

  /**
   * Installs the sheet adapter: anchors -> coordinates, one batched frame,
   * reconcile-before-replay on reconnect. Returns null when the page did not
   * load this module (the caller keeps the per-cell REST path).
   */
  function wireSheet(docId, SV, gridFn, D) {
    var api = create({
      sheetIndex: function () { return D.WORKSHEET_INDEX; },
      cursor: function () { return SV && typeof SV.cursor === "function" ? SV.cursor(docId) : 0; },
      pointOf: function (key) {
        return window.SheetAnchors && typeof window.SheetAnchors.pointOf === "function"
          ? window.SheetAnchors.pointOf(key) : null;
      },
      send: function (payload) { return window.GBCollab.send("offline_replay", payload); },
      apply: function (cell) {
        if (!SV) return;
        SV.applyRemote(docId, gridFn(), {
          row: cell.row,
          col: cell.col,
          worksheet_index: cell.worksheet_index,
          value: cell.value,
          formula: cell.formula,
          display_value: cell.display_value,
          seq: cell.seq,
        });
      },
      refresh: function () { if (SV && typeof SV.refresh === "function") SV.refresh(docId); },
      reload: function () {
        if (typeof window.loadSheet === "function" && docId) return window.loadSheet(docId);
        var g = typeof gridFn === "function" ? gridFn() : null;
        if (g && typeof g.requestRange === "function") return g.requestRange();
        return null;
      },
    });

    api.catchUp = function (shared, noteReconciled, toast, options) {
      var force = !!(options && options.force);
      var ready = Promise.resolve();
      if (SV) {
        if (force || SV.isStale(docId)) {
          ready = Promise.resolve(SV.reconcile(docId, gridFn));
          if (typeof noteReconciled === "function") ready = ready.then(noteReconciled);
        } else if (!SV.hasCursor(docId)) {
          ready = Promise.resolve(SV.refresh(docId));
        }
      }
      // Reconcile first so applyRemote lifts this client's clocks above the
      // peer's; only then replay the queue as one merged batch.
      return ready.catch(function () {}).then(function () {
        if (!shared || typeof shared.flush !== "function") return null;
        if (typeof shared.setOnline === "function") shared.setOnline(true, { deferFlush: true });
        return shared.flush();
      }).then(function (result) {
        if (result && result.synced && typeof toast === "function") toast(result.synced);
        return result;
      }).catch(function () {});
    };

    api.reconnect = function (shared, noteReconciled, toast) {
      return api.catchUp(shared, noteReconciled, toast, { force: false });
    };

    api.resync = function (shared, noteReconciled, toast) {
      return api.catchUp(shared, noteReconciled, toast, { force: true });
    };

    if (window.GBUndoEngine && typeof window.GBUndoEngine.configure === "function") {
      window.GBUndoEngine.configure({ flushBatch: api.flush });
    }
    return api;
  }

  window.SheetOfflineReplay = { create: create, wireSheet: wireSheet };
})(typeof window !== "undefined" ? window : globalThis);
