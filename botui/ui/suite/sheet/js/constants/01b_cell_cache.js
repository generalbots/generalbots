"use strict";

// #3702 — bounded, recency-ordered cache for virtual grid cells.
//
// A clean tile is a cell the server delivered for a viewport. Clean tiles are
// evicted oldest-first by count and by measured bytes. A cell written locally
// stays pinned until a later server response re-delivers the same key, so a
// dirty off-screen edit survives any amount of scrolling and refetching.
(function () {
  var D = window.SheetDefaults = window.SheetDefaults || {};

  var CELL_CACHE_MAX_ENTRIES = 2048;
  var CELL_CACHE_MAX_BYTES = 1024 * 1024;
  D.CELL_CACHE_MAX_ENTRIES = CELL_CACHE_MAX_ENTRIES;
  D.CELL_CACHE_MAX_BYTES = CELL_CACHE_MAX_BYTES;

  function jsonBytes(value) {
    try {
      var text = JSON.stringify(value);
      return text ? text.length * 2 : 0;
    } catch (e) {
      return 0;
    }
  }

  function cellByteSize(value) {
    if (value == null) return 16;
    if (typeof value !== "object") return 32 + String(value).length * 2;
    var size = 32;
    for (var key in value) {
      if (!Object.prototype.hasOwnProperty.call(value, key)) continue;
      var part = value[key];
      if (typeof part === "string") size += 4 + (key.length + part.length) * 2;
      else if (typeof part === "number" || typeof part === "boolean") size += 16;
      else if (part && typeof part === "object") size += 4 + key.length * 2 + jsonBytes(part);
    }
    return size;
  }

  D.cellByteSize = cellByteSize;
  D.cellCacheSessionScope = function () {
    var auth = window.__GB_SESSION__ || {};
    return JSON.stringify([auth.user_id, auth.session_id, auth.organization_id, auth.bot_id]);
  };

  class BoundedCellCache extends Map {
    constructor(maxEntries, maxBytes) {
      super();
      this.maxEntries = maxEntries > 0 ? maxEntries : CELL_CACHE_MAX_ENTRIES;
      this.maxBytes = maxBytes > 0 ? maxBytes : CELL_CACHE_MAX_BYTES;
      this.bytes = 0;
      this.evictions = 0;
      this._weights = new Map();
      this._pins = new Map();
    }

    _touch(key) {
      var value = super.get(key);
      super.delete(key);
      super.set(key, value);
    }

    get(key) {
      if (!super.has(key)) return undefined;
      this._touch(key);
      return super.get(key);
    }

    // Any plain set is a local mutation: keep it independent of the clean
    // budget until a server response delivers the same cell again.
    set(key, value) {
      this._store(key, value);
      this._pins.set(key, (this._pins.get(key) || 0) + 1);
      this._evict();
      return this;
    }

    applyServer(key, value) {
      this._store(key, value);
      this._pins.delete(key);
      this._evict();
      return this;
    }

    // One viewport reply is the live tile: its cells are inserted together and
    // protected while the surplus is evicted. A tile that is itself larger than
    // the budget (4K/zoomed-out viewport) is kept whole — the visible range is
    // the floor, so a clean tile is never blanked by its own insertion.
    applyServerBatch(entries, keepLocal) {
      if (!entries || typeof entries !== "object") return this;
      var keys = Object.keys(entries);
      var live = new Set(keys);
      for (var i = 0; i < keys.length; i++) {
        if (keepLocal && this._pins.has(keys[i])) continue;
        this._store(keys[i], entries[keys[i]]);
        this._pins.delete(keys[i]);
      }
      this._evict(live);
      return this;
    }

    loadClean(entries) {
      this.clear();
      if (entries && typeof entries === "object") {
        Object.keys(entries).forEach(function (key) {
          this.applyServer(key, entries[key]);
        }, this);
      }
      return this;
    }

    _store(key, value) {
      if (super.has(key)) {
        this.bytes -= this._weights.get(key) || 0;
        super.delete(key);
      }
      var weight = cellByteSize(value);
      super.set(key, value);
      this._weights.set(key, weight);
      this.bytes += weight;
    }

    _remove(key) {
      if (!super.has(key)) return false;
      this.bytes -= this._weights.get(key) || 0;
      this._weights.delete(key);
      this._pins.delete(key);
      super.delete(key);
      this.evictions++;
      return true;
    }

    _evict(protectedKeys) {
      while (this.size > this.maxEntries || this.bytes > this.maxBytes) {
        var victim = null;
        var keys = super.keys();
        for (var step = keys.next(); !step.done; step = keys.next()) {
          var key = step.value;
          if (this._pins.has(key)) continue;
          if (protectedKeys && protectedKeys.has(key)) continue;
          victim = key;
          break;
        }
        if (victim === null) break;
        this._remove(victim);
      }
    }

    delete(key) { return this._remove(key); }

    clear() {
      super.clear();
      this.bytes = 0;
      this.evictions = 0;
      this._weights.clear();
      this._pins.clear();
    }

    pin(key) { this._pins.set(key, (this._pins.get(key) || 0) + 1); }

    unpin(key) {
      var count = this._pins.get(key) || 0;
      if (count <= 1) this._pins.delete(key);
      else this._pins.set(key, count - 1);
    }

    isPinned(key) { return this._pins.has(key); }

    dirtySize() { return this._pins.size; }
  }

  D.createCellCache = function (maxEntries, maxBytes) {
    return new BoundedCellCache(maxEntries, maxBytes);
  };
})();
