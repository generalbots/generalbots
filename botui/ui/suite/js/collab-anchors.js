"use strict";
/*
 * Stable comment/range anchors for the office apps (#3210, second half).
 *
 * A comment thread is keyed by the literal cell ("sheet:cell:{id}:{ws}:{ref}"),
 * so inserting a row above it detaches the thread from the sentence it refers
 * to. This extends `window.GBUndoEngine` (loaded from collab-undo.js) with the
 * JS mirror of `botsheet/src/collaboration/anchors.rs`: an opaque monotonic
 * `AnchorId` bound to a logical point that is shifted by each structural edit,
 * orphaned when its cell is deleted, and never renumbered.
 */
(function (window) {
  var Engine = window.GBUndoEngine && window.GBUndoEngine.Engine;
  if (!Engine) return;
  var proto = Engine.prototype;

  proto.createAnchor = function (space, row, col) {
    var id = this.nextAnchor++;
    this.anchors[id] = {
      id: id,
      space: Number(space) || 0,
      row: Number(row) || 0,
      col: Number(col) || 0,
      status: "live"
    };
    return id;
  };

  /** Find the live anchor on a point, or create one (comment threads). */
  proto.anchorAt = function (space, row, col) {
    var s = Number(space) || 0;
    var r = Number(row) || 0;
    var c = Number(col) || 0;
    for (var id in this.anchors) {
      if (!Object.prototype.hasOwnProperty.call(this.anchors, id)) continue;
      var anchor = this.anchors[id];
      if (anchor.status === "live" && anchor.space === s && anchor.row === r && anchor.col === c) {
        return anchor.id;
      }
    }
    return this.createAnchor(s, r, c);
  };

  proto.resolveAnchor = function (id) {
    var anchor = this.anchors[id];
    if (!anchor || anchor.status !== "live") return null;
    return { space: anchor.space, row: anchor.row, col: anchor.col };
  };

  proto.anchorStatus = function (id) {
    var anchor = this.anchors[id];
    return anchor ? anchor.status : null;
  };

  proto.insertRows = function (space, at, count) {
    var n = Number(count) || 0;
    if (!n) return;
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.space === space && anchor.status === "live" && anchor.row >= at) anchor.row += n;
    }
  };

  proto.insertColumns = function (space, at, count) {
    var n = Number(count) || 0;
    if (!n) return;
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.space === space && anchor.status === "live" && anchor.col >= at) anchor.col += n;
    }
  };

  proto.deleteRows = function (space, at, count) {
    var n = Number(count) || 0;
    if (!n) return;
    var end = at + n;
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.space !== space || anchor.status !== "live") continue;
      if (anchor.row >= at && anchor.row < end) anchor.status = "orphaned";
      else if (anchor.row >= end) anchor.row -= n;
    }
  };

  proto.deleteColumns = function (space, at, count) {
    var n = Number(count) || 0;
    if (!n) return;
    var end = at + n;
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.space !== space || anchor.status !== "live") continue;
      if (anchor.col >= at && anchor.col < end) anchor.status = "orphaned";
      else if (anchor.col >= end) anchor.col -= n;
    }
  };

  /** A worksheet was created at `at`: anchors on it and after it shift right. */
  proto.insertSpace = function (at) {
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.status !== "live" || anchor.space < at) continue;
      anchor.space += 1;
    }
  };

  /** A worksheet was deleted at `at`: its anchors orphan, later ones shift up. */
  proto.deleteSpace = function (at) {
    for (var id in this.anchors) {
      var anchor = this.anchors[id];
      if (anchor.status !== "live") continue;
      if (anchor.space === at) anchor.status = "orphaned";
      else if (anchor.space > at) anchor.space -= 1;
    }
  };

  proto.anchorSnapshot = function () {    var out = { next: this.nextAnchor, anchors: {} };
    for (var id in this.anchors) {
      if (Object.prototype.hasOwnProperty.call(this.anchors, id)) {
        out.anchors[id] = Object.assign({}, this.anchors[id]);
      }
    }
    return out;
  };

  proto.restoreAnchors = function (snapshot) {
    if (!snapshot || !snapshot.anchors) return;
    this.anchors = {};
    for (var id in snapshot.anchors) {
      if (Object.prototype.hasOwnProperty.call(snapshot.anchors, id)) {
        this.anchors[id] = Object.assign({}, snapshot.anchors[id]);
      }
    }
    this.nextAnchor = Number(snapshot.next) || 1;
  };

  /** Anchors are per document; a reload must resolve the same thread ids. */
  proto.saveAnchors = function (docId) {
    if (!docId) return false;
    try {
      window.localStorage.setItem("gb-undo-anchors:" + docId, JSON.stringify(this.anchorSnapshot()));
      return true;
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-anchors:save");
      return false;
    }
  };

  proto.loadAnchors = function (docId) {
    if (!docId) return false;
    try {
      var raw = window.localStorage.getItem("gb-undo-anchors:" + docId);
      if (!raw) return false;
      this.restoreAnchors(JSON.parse(raw));
      return true;
    } catch (error) {
      if (window.gbLogError) window.gbLogError(error, "collab-anchors:load");
      return false;
    }
  };

  if (window.GBUndoEngine) window.GBUndoEngine.anchorsReady = true;
})(typeof window !== "undefined" ? window : globalThis);
