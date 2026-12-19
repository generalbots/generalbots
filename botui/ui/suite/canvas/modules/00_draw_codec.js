"use strict";
/*
 * #3467 — lossless canvas storage codec.
 *
 * The `.draw` document is the canvas/whiteboard storage format. Version 2
 * repeated every long field name on every element and wrote both the bounding
 * box and the line endpoints without trimming irrelevant fields. Version 3
 * keeps the same values but stores them under documented short keys and a
 * numeric element-type code. Nothing is rounded, quantised or recomputed:
 * numbers pass through `JSON.stringify` untouched (the one exception is the
 * values JSON cannot represent — `NaN`, the infinities and negative zero —
 * which are encoded as sentinels and decoded back to the identical number).
 *
 * Schema version 3 (`kind: "canvas-draw"`):
 *
 *   document: { kind, version: 3, title?, elements: Element[],
 *               layers?, activeLayerId?, connectors?, generated?, "$x"?: object }
 *   element:  { i: id, t: type-code, x?, y?, w?, h?, a?/b?/c?/d?,
 *               s?: stroke, f?: fill, k?: strokeWidth, r?: rotation,
 *               o?: opacity, z?: fontSize, e?: text, p?: number[],
 *               m?: imgSrc, l?: layer, "$t"?: original-type, "$x"?: object }
 *
 * `a b c d` are x1 y1 x2 y2; `p` is a flat [x, y, x, y, ...] path. Decoding
 * restores the long keys (`width`, `height`, `strokeWidth`, ...) and the array
 * of `{x, y}` points, so callers keep using the in-memory element shape. A
 * version 2 document is normalized on load and written back as version 3 by
 * the next save. Unknown keys are kept verbatim under `"$x"`, which makes the
 * compaction reversible even for fields this module does not know about.
 */
(function (root) {
  var TYPE_CODES = {
    rectangle: 1,
    ellipse: 2,
    line: 3,
    arrow: 4,
    connector: 5,
    text: 6,
    image: 7,
    sticky: 8,
    frame: 9,
    pencil: 10,
    brush: 11,
    eraser: 12,
    freehand_path: 13,
  };
  var CODE_TYPES = {};
  Object.keys(TYPE_CODES).forEach(function (label) {
    CODE_TYPES[TYPE_CODES[label]] = label;
  });

  var KEYS = [
    ["id", "i"],
    ["type", "t"],
    ["x", "x"],
    ["y", "y"],
    ["x1", "a"],
    ["y1", "b"],
    ["x2", "c"],
    ["y2", "d"],
    ["width", "w"],
    ["height", "h"],
    ["stroke", "s"],
    ["fill", "f"],
    ["strokeWidth", "k"],
    ["rotation", "r"],
    ["opacity", "o"],
    ["fontSize", "z"],
    ["text", "e"],
    ["points", "p"],
    ["imgSrc", "m"],
    ["layer", "l"],
  ];
  var SHORT = {};
  var LONG = {};
  KEYS.forEach(function (pair) {
    SHORT[pair[0]] = pair[1];
    LONG[pair[1]] = pair[0];
  });

  var NUMBER_FIELDS = [
    "x", "y", "x1", "y1", "x2", "y2", "width", "height",
    "strokeWidth", "rotation", "opacity", "fontSize",
  ];
  var NUMBER_SENTINELS = {
    "~-0": -0,
    "~nan": NaN,
    "~inf": Infinity,
    "~-inf": -Infinity,
  };

  function has(obj, key) {
    return Object.prototype.hasOwnProperty.call(obj, key);
  }

  function isPlainObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }

  function encodeNumber(value) {
    if (typeof value !== "number") return value;
    if (Number.isNaN(value)) return "~nan";
    if (value === Infinity) return "~inf";
    if (value === -Infinity) return "~-inf";
    if (Object.is(value, -0)) return "~-0";
    return value;
  }

  function decodeNumber(value) {
    if (typeof value !== "string" || !has(NUMBER_SENTINELS, value)) return value;
    return NUMBER_SENTINELS[value];
  }

  function encodePoints(points) {
    if (!Array.isArray(points)) return points;
    if (points.length && typeof points[0] === "object") {
      var pairs = [];
      points.forEach(function (point) {
        pairs.push(encodeNumber(point.x));
        pairs.push(encodeNumber(point.y));
      });
      return pairs;
    }
    return points.map(encodeNumber);
  }

  function decodePoints(points) {
    if (!Array.isArray(points)) return points;
    if (!points.length || typeof points[0] === "object") {
      return points.map(function (point) {
        if (point && typeof point === "object") {
          return { x: decodeNumber(point.x), y: decodeNumber(point.y) };
        }
        return decodeNumber(point);
      });
    }
    var out = [];
    for (var i = 0; i < points.length; i += 2) {
      out.push({ x: decodeNumber(points[i]), y: decodeNumber(points[i + 1]) });
    }
    return out;
  }

  function encodeType(type, target) {
    var code = TYPE_CODES[type];
    if (code) {
      target.t = code;
      return;
    }
    target.t = 0;
    if (type !== undefined) target.$t = String(type);
  }

  function encodeElement(element) {
    var source = isPlainObject(element) ? element : {};
    var target = {};
    var handled = {};
    KEYS.forEach(function (pair) {
      var longKey = pair[0];
      var shortKey = pair[1];
      handled[longKey] = true;
      if (longKey === "type") {
        encodeType(source.type, target);
        return;
      }
      if (longKey === "points") {
        if (source.points !== undefined) target.p = encodePoints(source.points);
        return;
      }
      if (!has(source, longKey) || source[longKey] === undefined) return;
      if (longKey === "imgSrc") target.m = source[longKey];
      else if (NUMBER_FIELDS.indexOf(longKey) !== -1) target[shortKey] = encodeNumber(source[longKey]);
      else target[shortKey] = source[longKey];
    });
    if (source.img && source.img.src && target.m === undefined) target.m = source.img.src;
    var extras = {};
    Object.keys(source).forEach(function (key) {
      if (handled[key] || key === "img" || key === "$x") return;
      extras[key] = source[key];
    });
    if (Object.keys(extras).length) target.$x = extras;
    return target;
  }

  function decodeElement(element) {
    var source = isPlainObject(element) ? element : {};
    var compact = typeof source.t === "number" && !has(source, "type");
    if (!compact) {
      var legacy = {};
      Object.keys(source).forEach(function (key) {
        legacy[key] = source[key];
      });
      if (legacy.width === undefined && legacy.w !== undefined) {
        legacy.width = legacy.w;
        legacy.height = legacy.h;
      }
      return legacy;
    }
    var target = {};
    Object.keys(source).forEach(function (shortKey) {
      if (shortKey === "$x") return;
      if (shortKey === "t") {
        target.type = CODE_TYPES[source.t] || source.$t || "rectangle";
        return;
      }
      if (shortKey === "$t") return;
      var longKey = LONG[shortKey];
      if (!longKey) return;
      if (longKey === "points") target.points = decodePoints(source.p);
      else if (NUMBER_FIELDS.indexOf(longKey) !== -1) target[longKey] = decodeNumber(source[shortKey]);
      else target[longKey] = source[shortKey];
    });
    if (isPlainObject(source.$x)) {
      Object.keys(source.$x).forEach(function (key) {
        target[key] = source.$x[key];
      });
    }
    return target;
  }

  function encodeElements(elements) {
    return (Array.isArray(elements) ? elements : []).map(encodeElement);
  }

  function decodeElements(elements) {
    return (Array.isArray(elements) ? elements : []).map(decodeElement);
  }

  var DOCUMENT_KEYS = ["kind", "version", "title", "elements", "layers", "activeLayerId", "connectors", "generated"];

  function encodeDocument(document) {
    var source = isPlainObject(document) ? document : {};
    var out = {
      kind: source.kind || "canvas-draw",
      version: 3,
      elements: encodeElements(source.elements),
    };
    if (source.title !== undefined) out.title = source.title;
    if (source.layers !== undefined) out.layers = source.layers;
    if (source.activeLayerId !== undefined) out.activeLayerId = source.activeLayerId;
    if (source.connectors !== undefined) out.connectors = source.connectors;
    if (source.generated !== undefined) out.generated = source.generated;
    var extras = {};
    Object.keys(source).forEach(function (key) {
      if (DOCUMENT_KEYS.indexOf(key) !== -1 || key === "$x") return;
      extras[key] = source[key];
    });
    if (Object.keys(extras).length) out.$x = extras;
    return out;
  }

  function decodeDocument(input) {
    var parsed = input;
    if (typeof input === "string") parsed = JSON.parse(input);
    if (Array.isArray(parsed)) parsed = { elements: parsed };
    if (!isPlainObject(parsed)) throw new Error("canvas-draw: not an object");
    var out = {
      kind: parsed.kind || "canvas-draw",
      version: 3,
      elements: decodeElements(parsed.elements),
    };
    if (parsed.title !== undefined) out.title = parsed.title;
    if (parsed.layers !== undefined) out.layers = parsed.layers;
    if (parsed.activeLayerId !== undefined) out.activeLayerId = parsed.activeLayerId;
    if (parsed.connectors !== undefined) out.connectors = parsed.connectors;
    if (parsed.generated !== undefined) out.generated = parsed.generated;
    Object.keys(parsed).forEach(function (key) {
      if (DOCUMENT_KEYS.indexOf(key) !== -1 || key === "$x") return;
      out[key] = parsed[key];
    });
    if (isPlainObject(parsed.$x)) {
      Object.keys(parsed.$x).forEach(function (key) {
        if (DOCUMENT_KEYS.indexOf(key) !== -1) return;
        out[key] = parsed.$x[key];
      });
    }
    return out;
  }

  function byteLength(text) {
    if (typeof Buffer !== "undefined" && Buffer.byteLength) return Buffer.byteLength(text, "utf8");
    if (typeof TextEncoder !== "undefined") return new TextEncoder().encode(text).length;
    return unescape(encodeURIComponent(text)).length;
  }

  function legacyDocument(document) {
    var source = isPlainObject(document) ? document : {};
    return {
      kind: source.kind || "canvas-draw",
      version: 2,
      title: source.title,
      elements: Array.isArray(source.elements) ? source.elements : [],
      connectors: source.connectors === undefined ? [] : source.connectors,
      generated: source.generated,
    };
  }

  function measure(document) {
    var legacy = byteLength(JSON.stringify(legacyDocument(document)));
    var compact = byteLength(JSON.stringify(encodeDocument(document)));
    var saved = legacy - compact;
    return {
      before: legacy,
      after: compact,
      saved: saved,
      percent: legacy ? Math.round((saved / legacy) * 10000) / 100 : 0,
    };
  }

  function generatedBackgroundSnapshot(board) {
    var bg = board && board.byId ? board.byId("canvas-bg-svg") :
      (typeof document !== "undefined" ? document.getElementById("canvas-bg-svg") : null);
    var html = bg && bg.innerHTML ? bg.innerHTML.trim() : "";
    return html.indexOf("<svg") === 0 ? { svg: html } : null;
  }

  root.GBCanvasDrawCodec = {
    version: 3,
    typeCodes: TYPE_CODES,
    encodeElement: encodeElement,
    decodeElement: decodeElement,
    encodeElements: encodeElements,
    decodeElements: decodeElements,
    encodeDocument: encodeDocument,
    decodeDocument: decodeDocument,
    generatedBackgroundSnapshot: generatedBackgroundSnapshot,
    measure: measure,
  };
})(typeof window !== "undefined" ? window : this);
