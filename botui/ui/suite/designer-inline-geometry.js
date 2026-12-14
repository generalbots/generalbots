(function () {
  "use strict";

  var DEFAULT_W = 180;
  var DEFAULT_H = 90;

  function finite(value, fallback) {
    var number = Number(value);
    return isFinite(number) ? number : fallback;
  }

  function box(source) {
    var node = source || {};
    return {
      x: finite(node.x, 0),
      y: finite(node.y, 0),
      w: Math.max(1, finite(node.w, DEFAULT_W)),
      h: Math.max(1, finite(node.h, DEFAULT_H))
    };
  }

  function edges(source) {
    var b = box(source);
    return {
      left: b.x,
      center: b.x + b.w / 2,
      right: b.x + b.w,
      top: b.y,
      middle: b.y + b.h / 2,
      bottom: b.y + b.h
    };
  }

  function roundBox(source) {
    var b = box(source);
    return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.w), h: Math.round(b.h) };
  }

  function clamp(source, size) {
    var b = box(source);
    var maxX = Math.max(0, finite(size && size.w, 0) - b.w);
    var maxY = Math.max(0, finite(size && size.h, 0) - b.h);
    return {
      x: Math.min(Math.max(0, b.x), maxX),
      y: Math.min(Math.max(0, b.y), maxY),
      w: b.w,
      h: b.h
    };
  }

  function targetLines(targets, axis) {
    var lines = [];
    (targets || []).forEach(function (target) {
      var e = edges(target);
      var canvas = Boolean(target && target.canvas);
      if (axis === "x") {
        lines.push({ kind: "left", at: e.left, canvas: canvas });
        lines.push({ kind: "center", at: e.center, canvas: canvas });
        lines.push({ kind: "right", at: e.right, canvas: canvas });
      } else {
        lines.push({ kind: "top", at: e.top, canvas: canvas });
        lines.push({ kind: "middle", at: e.middle, canvas: canvas });
        lines.push({ kind: "bottom", at: e.bottom, canvas: canvas });
      }
    });
    return lines;
  }

  function nearest(values, lines, threshold) {
    var best = null;
    Object.keys(values).forEach(function (kind) {
      var value = values[kind];
      lines.forEach(function (line) {
        if (line.kind !== kind) return;
        var delta = line.at - value;
        if (Math.abs(delta) > threshold) return;
        if (!best || Math.abs(delta) < Math.abs(best.delta)) {
          best = { delta: delta, at: line.at, canvas: line.canvas, kind: kind };
        }
      });
    });
    return best;
  }

  function snap(source, targets, threshold) {
    var b = box(source);
    var e = edges(b);
    var limit = Math.max(0, finite(threshold, 6));
    return {
      x: nearest({ left: e.left, center: e.center, right: e.right }, targetLines(targets, "x"), limit),
      y: nearest({ top: e.top, middle: e.middle, bottom: e.bottom }, targetLines(targets, "y"), limit)
    };
  }

  function align(entries, mode) {
    var list = (entries || []).map(function (entry) {
      return { box: box(entry.box || entry), locked: Boolean(entry.locked) };
    });
    if (!list.length) return [];
    var left = Math.min.apply(null, list.map(function (entry) { return entry.box.x; }));
    var right = Math.max.apply(null, list.map(function (entry) { return entry.box.x + entry.box.w; }));
    var top = Math.min.apply(null, list.map(function (entry) { return entry.box.y; }));
    var bottom = Math.max.apply(null, list.map(function (entry) { return entry.box.y + entry.box.h; }));
    return list.map(function (entry) {
      var b = entry.box;
      var x = b.x;
      var y = b.y;
      if (!entry.locked) {
        if (mode === "left") x = left;
        else if (mode === "right") x = right - b.w;
        else if (mode === "center") x = left + (right - left - b.w) / 2;
        else if (mode === "top") y = top;
        else if (mode === "bottom") y = bottom - b.h;
        else if (mode === "middle") y = top + (bottom - top - b.h) / 2;
        x = Math.round(x);
        y = Math.round(y);
      }
      return { x: x, y: y };
    });
  }

  function union(entries) {
    var list = (entries || []).map(function (entry) { return box(entry.box || entry); });
    if (!list.length) return { x: 0, y: 0, w: 0, h: 0 };
    var left = Math.min.apply(null, list.map(function (b) { return b.x; }));
    var top = Math.min.apply(null, list.map(function (b) { return b.y; }));
    var right = Math.max.apply(null, list.map(function (b) { return b.x + b.w; }));
    var bottom = Math.max.apply(null, list.map(function (b) { return b.y + b.h; }));
    return { x: left, y: top, w: right - left, h: bottom - top };
  }

  var api = {
    box: box,
    edges: edges,
    roundBox: roundBox,
    clamp: clamp,
    snap: snap,
    align: align,
    union: union
  };

  if (typeof module === "object" && module.exports) module.exports = api;
  if (typeof window !== "undefined") window.GBDesignerGeometry = api;
})();
