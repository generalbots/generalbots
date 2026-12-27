"use strict";
/*
 * #4850 — browser-side mirror of the shared Rust process-diagram layout.
 *
 * The Rust function `layout_process_graph` is the authority and compiles to
 * WASM (diagram-wasm). This dependency-free script is the fallback used when
 * the worker/WASM is unavailable and the worker's own fallback; it implements
 * the exact same deterministic rules and `gb-diagram-v1` text protocol.
 */
(function (root, factory) {
  "use strict";
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.GBSlidesDiagramRules = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";
  var HEADER = "gb-diagram-v1";
  var DEFAULT_NODE_W = 150;
  var DEFAULT_NODE_H = 68;
  var ORIGIN_X = 40;
  var ORIGIN_Y = 56;
  var GAP_X = 34;
  var MAX_NODES = 200;
  var MAX_EDGES = 400;
  var MAX_ID_BYTES = 128;
  var MAX_LABEL_CHARS = 400;
  var MAX_ABS_BOUNDS = 1000000;
  var PORTS = { n: 0, e: 3, s: 2, w: 1 };

  function portName(port) {
    if (typeof port !== "string") return null;
    var value = port.trim().toLowerCase();
    if (value === "n" || value === "north") return "n";
    if (value === "e" || value === "east") return "e";
    if (value === "s" || value === "south") return "s";
    if (value === "w" || value === "west") return "w";
    return null;
  }
  function validId(id) {
    return typeof id === "string" && id.length > 0 && id.length <= MAX_ID_BYTES &&
      id.trim().length > 0 && !/[\u0000-\u001f\u007f]/.test(id);
  }
  function validBound(value) {
    return typeof value === "number" && Number.isFinite(value) &&
      Math.abs(value) <= MAX_ABS_BOUNDS;
  }
  function round3(value) {
    var scaled = value * 1000;
    var rounded = scaled >= 0 ? Math.floor(scaled + 0.5) : Math.ceil(scaled - 0.5);
    return rounded / 1000;
  }
  function formatNumber(value) {
    var rounded = round3(value);
    if (rounded === 0) return "0";
    if (Math.floor(rounded) === rounded) return String(rounded);
    var text = rounded.toFixed(3);
    while (text.charAt(text.length - 1) === "0") text = text.slice(0, -1);
    if (text.charAt(text.length - 1) === ".") text = text.slice(0, -1);
    return text;
  }
  function escapeField(value) {
    return String(value == null ? "" : value)
      .replace(/%/g, "%25").replace(/\t/g, "%09")
      .replace(/\n/g, "%0A").replace(/\r/g, "%0D");
  }
  function unescapeField(value) {
    var text = String(value == null ? "" : value);
    var bytes = [];
    var encoder = typeof TextEncoder === "function" ? new TextEncoder() : null;
    for (var i = 0; i < text.length; i += 1) {
      var ch = text.charAt(i);
      if (ch !== "%") {
        var code = text.charCodeAt(i);
        if (code < 128) {
          bytes.push(code);
        } else if (encoder) {
          var point = text.codePointAt(i);
          var full = String.fromCodePoint(point);
          i += full.length - 1;
          encoder.encode(full).forEach(function (byte) { bytes.push(byte); });
        } else if (code < 2048) {
          bytes.push(192 | (code >> 6), 128 | (code & 63));
        } else {
          bytes.push(224 | (code >> 12), 128 | ((code >> 6) & 63), 128 | (code & 63));
        }
        continue;
      }
      if (!/^[0-9a-fA-F]{2}$/.test(text.slice(i + 1, i + 3))) return null;
      bytes.push(parseInt(text.slice(i + 1, i + 3), 16));
      i += 2;
    }
    try {
      if (typeof TextDecoder === "function") return new TextDecoder("utf-8").decode(new Uint8Array(bytes));
      var encoded = "";
      bytes.forEach(function (byte) { encoded += "%" + (byte < 16 ? "0" : "") + byte.toString(16); });
      return decodeURIComponent(encoded);
    } catch (error) { return null; }
  }
  function portPoint(node, port) {
    if (port === "n") return { x: node.x + node.w / 2, y: node.y };
    if (port === "e") return { x: node.x + node.w, y: node.y + node.h / 2 };
    if (port === "s") return { x: node.x + node.w / 2, y: node.y + node.h };
    return { x: node.x, y: node.y + node.h / 2 };
  }
  function autoPorts(from, to) {
    var ax = from.x + from.w / 2;
    var ay = from.y + from.h / 2;
    var bx = to.x + to.w / 2;
    var by = to.y + to.h / 2;
    if (Math.abs(bx - ax) >= Math.abs(by - ay)) {
      return bx >= ax ? ["e", "w"] : ["w", "e"];
    }
    return by >= ay ? ["s", "n"] : ["n", "s"];
  }
  function orthogonal(from, to, fromPort, toPort) {
    var a = portPoint(from, fromPort);
    var b = portPoint(to, toPort);
    var horizontal = (fromPort === "e" || fromPort === "w") &&
      (toPort === "e" || toPort === "w");
    var vertical = (fromPort === "n" || fromPort === "s") &&
      (toPort === "n" || toPort === "s");
    if (horizontal) {
      var mx = (a.x + b.x) / 2;
      return [[a.x, a.y], [mx, a.y], [mx, b.y], [b.x, b.y]];
    }
    if (vertical) {
      var my = (a.y + b.y) / 2;
      return [[a.x, a.y], [a.x, my], [b.x, my], [b.x, b.y]];
    }
    return [[a.x, a.y], [b.x, a.y], [b.x, b.y]];
  }

  function layout(diagram) {
    if (diagram && diagram.version != null && Number(diagram.version) !== 1) {
      return { ok: false, code: "unsupported-diagram-version", message: "unsupported diagram version" };
    }
    var rawNodes = diagram && Array.isArray(diagram.nodes) ? diagram.nodes : [];
    var rawEdges = diagram && Array.isArray(diagram.connectors) ? diagram.connectors :
      (diagram && Array.isArray(diagram.edges) ? diagram.edges : []);
    if (rawNodes.length > MAX_NODES) {
      return { ok: false, code: "too-many-nodes", message: "diagram has too many nodes" };
    }
    if (rawEdges.length > MAX_EDGES) {
      return { ok: false, code: "too-many-edges", message: "diagram has too many connectors" };
    }
    var seenIds = Object.create(null);
    var nodes = [];
    var byId = Object.create(null);
    for (var i = 0; i < rawNodes.length; i += 1) {
      var raw = rawNodes[i] || {};
      if (!validId(raw.id)) return { ok: false, code: "invalid-node-id", message: "node has an invalid id" };
      var text = raw.text == null ? "" : String(raw.text);
      if (Array.from(text).length > MAX_LABEL_CHARS) {
        return { ok: false, code: "invalid-node-text", message: "node text is too long" };
      }
      if (seenIds[raw.id]) return { ok: false, code: "duplicate-node-id", message: "duplicate node id '" + raw.id + "'" };
      seenIds[raw.id] = true;
      var w = raw.w == null ? DEFAULT_NODE_W : raw.w;
      var h = raw.h == null ? DEFAULT_NODE_H : raw.h;
      if (!validBound(w) || !validBound(h) || w <= 0 || h <= 0) {
        return { ok: false, code: "invalid-bounds", message: "node '" + raw.id + "' has invalid bounds" };
      }
      var x = raw.x == null ? ORIGIN_X + i * (DEFAULT_NODE_W + GAP_X) : raw.x;
      var y = raw.y == null ? ORIGIN_Y : raw.y;
      if (!validBound(x) || !validBound(y) || !validBound(x + w) || !validBound(y + h)) {
        return { ok: false, code: "invalid-bounds", message: "node '" + raw.id + "' has invalid bounds" };
      }
      var node = {
        id: raw.id, text: text, x: x, y: y, w: w, h: h,
        color: typeof raw.color === "string" && raw.color.trim() ? raw.color : null,
        level: typeof raw.level === "number" && Number.isFinite(raw.level) ? raw.level : 0
      };
      nodes.push(node);
      byId[node.id] = node;
    }
    var seenEdges = Object.create(null);
    var edges = [];
    for (var j = 0; j < rawEdges.length; j += 1) {
      var rawEdge = rawEdges[j] || {};
      if (!validId(rawEdge.id)) return { ok: false, code: "invalid-edge-id", message: "connector has an invalid id" };
      if (seenEdges[rawEdge.id]) {
        return { ok: false, code: "duplicate-edge-id", message: "duplicate connector id '" + rawEdge.id + "'" };
      }
      seenEdges[rawEdge.id] = true;
      if (seenIds[rawEdge.id]) {
        return { ok: false, code: "duplicate-object-id", message: "id '" + rawEdge.id + "' is used twice" };
      }
      var from = byId[rawEdge.from];
      if (!from) {
        return { ok: false, code: "dangling-edge", message: "connector source is not in this diagram" };
      }
      var to = byId[rawEdge.to];
      if (!to) {
        return { ok: false, code: "dangling-edge", message: "connector target is not in this diagram" };
      }
      if (rawEdge.from === rawEdge.to) {
        return { ok: false, code: "self-loop", message: "connector cannot join a node to itself" };
      }
      var fromRaw = rawEdge.fromPort == null ? "" : String(rawEdge.fromPort).trim();
      var toRaw = rawEdge.toPort == null ? "" : String(rawEdge.toPort).trim();
      var fromPort = fromRaw ? portName(fromRaw) : null;
      if (fromRaw && !fromPort) {
        return { ok: false, code: "invalid-port", message: "connector source port is invalid" };
      }
      var toPort = toRaw ? portName(toRaw) : null;
      if (toRaw && !toPort) {
        return { ok: false, code: "invalid-port", message: "connector target port is invalid" };
      }
      var auto = autoPorts(from, to);
      if (!fromPort) fromPort = auto[0];
      if (!toPort) toPort = auto[1];
      var path = orthogonal(from, to, fromPort, toPort);
      if (path.some(function (point) {
        return !Number.isFinite(point[0]) || !Number.isFinite(point[1]);
      })) {
        return { ok: false, code: "invalid-bounds", message: "connector geometry is not finite" };
      }
      edges.push({
        id: rawEdge.id, from: rawEdge.from, to: rawEdge.to,
        fromPort: fromPort, toPort: toPort,
        start: path[0], end: path[path.length - 1], path: path
      });
    }
    return { ok: true, scene: { nodes: nodes, edges: edges } };
  }

  function encodeRequest(nodes, edges) {
    var out = [HEADER];
    (nodes || []).forEach(function (node) {
      out.push([
        "N", escapeField(node.id), escapeField(node.text == null ? "" : node.text),
        node.x == null ? "" : formatNumber(node.x),
        node.y == null ? "" : formatNumber(node.y),
        formatNumber(node.w == null ? DEFAULT_NODE_W : node.w),
        formatNumber(node.h == null ? DEFAULT_NODE_H : node.h),
        node.color ? escapeField(node.color) : "",
        node.level == null ? 0 : node.level
      ].join("\t"));
    });
    (edges || []).forEach(function (edge) {
      out.push([
        "E", escapeField(edge.id), escapeField(edge.from), escapeField(edge.to),
        edge.fromPort == null ? "" : escapeField(edge.fromPort),
        edge.toPort == null ? "" : escapeField(edge.toPort)
      ].join("\t"));
    });
    return out.join("\n") + "\n";
  }
  function decodeRequest(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] !== HEADER) return { error: "unsupported diagram protocol" };
    var nodes = [];
    var edges = [];
    function number(field) {
      var value = Number(field);
      if (!field.length || !Number.isFinite(value)) return null;
      return value;
    }
    for (var i = 1; i < lines.length; i += 1) {
      var line = lines[i];
      if (!line) continue;
      var fields = line.split("\t");
      if (fields[0] === "N") {
        if (fields.length !== 9) return { error: "malformed node row" };
        var id = unescapeField(fields[1]);
        var label = unescapeField(fields[2]);
        if (id === null || label === null) return { error: "invalid escape" };
        var x = fields[3] === "" ? null : number(fields[3]);
        var y = fields[4] === "" ? null : number(fields[4]);
        var w = number(fields[5]);
        var h = number(fields[6]);
        var level = Number(fields[8]);
        if ((fields[3] !== "" && x === null) || (fields[4] !== "" && y === null) ||
            w === null || h === null || !Number.isFinite(level)) {
          return { error: "invalid node numbers" };
        }
        var color = fields[7] === "" ? null : unescapeField(fields[7]);
        if (fields[7] !== "" && color === null) return { error: "invalid escape" };
        nodes.push({ id: id, text: label, x: x, y: y, w: w, h: h, color: color, level: level });
      } else if (fields[0] === "E") {
        if (fields.length !== 6) return { error: "malformed connector row" };
        var edgeValues = fields.map(function (value, index) {
          return index === 0 ? value : unescapeField(value);
        });
        if (edgeValues.slice(1).some(function (value) { return value === null; })) {
          return { error: "invalid escape" };
        }
        edges.push({
          id: edgeValues[1], from: edgeValues[2], to: edgeValues[3],
          fromPort: edgeValues[4] || null, toPort: edgeValues[5] || null
        });
      } else {
        return { error: "unknown diagram row" };
      }
    }
    return { nodes: nodes, edges: edges };
  }
  function encodeScene(scene) {
    var out = ["ok"];
    scene.nodes.forEach(function (node) {
      out.push(["N", escapeField(node.id), formatNumber(node.x), formatNumber(node.y),
        formatNumber(node.w), formatNumber(node.h)].join("\t"));
    });
    scene.edges.forEach(function (edge) {
      var path = edge.path.map(function (point) {
        return formatNumber(point[0]) + "," + formatNumber(point[1]);
      }).join(";");
      out.push(["E", escapeField(edge.id), escapeField(edge.from), escapeField(edge.to),
        edge.fromPort, edge.toPort, path].join("\t"));
    });
    return out.join("\n") + "\n";
  }
  function encodeRefusal(code) {
    return "refused\t" + (code || "malformed-encoding") + "\n";
  }
  function outcomeFromText(text) {
    var lines = String(text || "").split("\n");
    if (lines[0] === "refused" || lines[0].indexOf("refused\t") === 0) {
      return { ok: false, code: lines[0].split("\t")[1] || "malformed-encoding" };
    }
    if (lines[0] !== "ok") return { ok: false, code: "malformed-encoding" };
    var nodes = [];
    var edges = [];
    for (var i = 1; i < lines.length; i += 1) {
      if (!lines[i]) continue;
      var fields = lines[i].split("\t");
      if (fields[0] === "N" && fields.length === 6) {
        var id = unescapeField(fields[1]);
        if (id === null) return { ok: false, code: "malformed-encoding" };
        nodes.push({
          id: id, x: Number(fields[2]), y: Number(fields[3]),
          w: Number(fields[4]), h: Number(fields[5])
        });
      } else if (fields[0] === "E" && fields.length === 7) {
        var ids = [1, 2, 3].map(function (index) { return unescapeField(fields[index]); });
        if (ids.some(function (value) { return value === null; })) {
          return { ok: false, code: "malformed-encoding" };
        }
        var path = fields[6] ? fields[6].split(";").map(function (pair) {
          var xy = pair.split(",");
          return [Number(xy[0]), Number(xy[1])];
        }) : [];
        edges.push({
          id: ids[0], from: ids[1], to: ids[2],
          fromPort: fields[4], toPort: fields[5],
          start: path.length ? path[0] : null,
          end: path.length ? path[path.length - 1] : null,
          path: path
        });
      } else {
        return { ok: false, code: "malformed-encoding" };
      }
    }
    return { ok: true, scene: { nodes: nodes, edges: edges } };
  }
  function encodeOutcome(outcome) {
    if (!outcome) return encodeRefusal("malformed-encoding");
    if (outcome.ok === true && outcome.scene) return encodeScene(outcome.scene);
    return encodeRefusal(outcome.code || "malformed-encoding");
  }
  function planText(input) {
    var decoded = decodeRequest(input);
    if (decoded.error) return encodeRefusal("malformed-encoding");
    return encodeOutcome(layout({ nodes: decoded.nodes, connectors: decoded.edges }));
  }
  function sceneFromInspector(diagram) {
    var outcome = layout(diagram);
    if (!outcome.ok) return outcome;
    return { ok: true, scene: outcome.scene, text: encodeScene(outcome.scene) };
  }
  return {
    HEADER: HEADER,
    MAX_NODES: MAX_NODES,
    MAX_EDGES: MAX_EDGES,
    PORTS: PORTS,
    DISPLAY_W: DEFAULT_NODE_W,
    DISPLAY_H: DEFAULT_NODE_H,
    portPoint: portPoint,
    autoPorts: autoPorts,
    orthogonal: orthogonal,
    layout: layout,
    encodeRequest: encodeRequest,
    decodeRequest: decodeRequest,
    encodeScene: encodeScene,
    encodeOutcome: encodeOutcome,
    encodeRefusal: encodeRefusal,
    outcomeFromText: outcomeFromText,
    planText: planText,
    sceneFrom: sceneFromInspector
  };
});
