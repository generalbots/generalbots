"use strict";

var SDFlow = {
  PORTS: ["n", "e", "s", "w"],

  portPoint: function (node, port) {
    var x = node.x || 0;
    var y = node.y || 0;
    var w = node.w || 150;
    var h = node.h || 68;
    if (port === "n") return { x: x + w / 2, y: y };
    if (port === "e") return { x: x + w, y: y + h / 2 };
    if (port === "s") return { x: x + w / 2, y: y + h };
    return { x: x, y: y + h / 2 };
  },

  orthogonal: function (from, to, fromPort, toPort) {
    var a = this.portPoint(from, fromPort);
    var b = this.portPoint(to, toPort);
    var horizontal = (fromPort === "e" || fromPort === "w") && (toPort === "e" || toPort === "w");
    var vertical = (fromPort === "n" || fromPort === "s") && (toPort === "n" || toPort === "s");
    if (horizontal) {
      var mx = (a.x + b.x) / 2;
      return [[a.x, a.y], [mx, a.y], [mx, b.y], [b.x, b.y]];
    }
    if (vertical) {
      var my = (a.y + b.y) / 2;
      return [[a.x, a.y], [a.x, my], [b.x, my], [b.x, b.y]];
    }
    return [[a.x, a.y], [b.x, a.y], [b.x, b.y]];
  },

  autoPorts: function (from, to) {
    var ax = (from.x || 0) + (from.w || 150) / 2;
    var ay = (from.y || 0) + (from.h || 68) / 2;
    var bx = (to.x || 0) + (to.w || 150) / 2;
    var by = (to.y || 0) + (to.h || 68) / 2;
    if (Math.abs(bx - ax) >= Math.abs(by - ay)) {
      return bx >= ax ? ["e", "w"] : ["w", "e"];
    }
    return by >= ay ? ["s", "n"] : ["n", "s"];
  },

  recompute: function (diagram) {
    if (!diagram || !Array.isArray(diagram.nodes) || !Array.isArray(diagram.connectors)) return;
    var map = {};
    diagram.nodes.forEach(function (node) { map[node.id] = node; });
    diagram.connectors.forEach(function (connector) {
      var from = map[connector.from];
      var to = map[connector.to];
      if (!from || !to) {
        connector.path = [];
        return;
      }
      var ports = SDFlow.autoPorts(from, to);
      var fromPort = connector.fromPort || ports[0];
      var toPort = connector.toPort || ports[1];
      connector.path = SDFlow.orthogonal(from, to, fromPort, toPort);
    });
  },

  pathD: function (connector) {
    var points = (connector && connector.path) || [];
    if (!points.length) return "";
    return "M " + points.map(function (point) {
      return point[0] + " " + point[1];
    }).join(" L ");
  },

  updateSvg: function (diagram, svg) {
    if (!svg || !diagram || !Array.isArray(diagram.connectors)) return;
    var paths = sd$$("path[data-connector-id]", svg);
    paths.forEach(function (element) {
      var id = element.getAttribute("data-connector-id");
      var connector = null;
      diagram.connectors.forEach(function (candidate) {
        if (candidate.id === id) connector = candidate;
      });
      if (connector) element.setAttribute("d", SDFlow.pathD(connector));
    });
  },

  buildSvg: function (diagram) {
    var ns = "http://www.w3.org/2000/svg";
    var svg = document.createElementNS(ns, "svg");
    svg.setAttribute("class", "sl-diag-connectors");
    svg.setAttribute("viewBox", "0 0 " + (typeof SLIDE_W === "number" ? SLIDE_W : 960) + " " +
      (typeof SLIDE_H === "number" ? SLIDE_H : 540));
    svg.setAttribute("preserveAspectRatio", "none");
    svg.setAttribute("aria-hidden", "true");
    (diagram.connectors || []).forEach(function (connector) {
      var path = document.createElementNS(ns, "path");
      path.setAttribute("class", "sl-diag-connector");
      path.setAttribute("data-connector-id", connector.id);
      path.setAttribute("d", SDFlow.pathD(connector));
      path.setAttribute("fill", "none");
      path.setAttribute("stroke", "currentColor");
      path.setAttribute("stroke-width", "2");
      svg.appendChild(path);
      var arrow = document.createElementNS(ns, "circle");
      arrow.setAttribute("class", "sl-diag-connector-tip");
      arrow.setAttribute("data-tip-id", connector.id);
      var points = connector.path || [];
      if (points.length) {
        arrow.setAttribute("cx", points[points.length - 1][0]);
        arrow.setAttribute("cy", points[points.length - 1][1]);
      }
      arrow.setAttribute("r", "3");
      svg.appendChild(arrow);
    });
    return svg;
  },

  refreshTips: function (diagram, svg) {
    if (!svg) return;
    (diagram.connectors || []).forEach(function (connector) {
      var points = connector.path || [];
      if (!points.length) return;
      var tip = sd$('circle[data-tip-id="' + connector.id + '"]', svg);
      if (!tip) return;
      tip.setAttribute("cx", points[points.length - 1][0]);
      tip.setAttribute("cy", points[points.length - 1][1]);
    });
  },

  validateDiagram: function (diagram) {
    if (!diagram || typeof diagram !== "object") {
      return { ok: false, code: "invalid-diagram", message: "Diagram is missing." };
    }
    if (diagram.version != null && Number(diagram.version) !== 1) {
      return { ok: false, code: "unsupported-diagram-version", message: "Unsupported diagram version." };
    }
    var rules = window.GBSlidesDiagramRules;
    if (rules && typeof rules.layout === "function") {
      var outcome = rules.layout(diagram);
      if (!outcome || !outcome.ok) {
        return { ok: false, code: (outcome && outcome.code) || "invalid-diagram",
          message: (outcome && outcome.message) || "" };
      }
      return { ok: true, scene: outcome.scene };
    }
    var ids = {};
    var nodes = Array.isArray(diagram.nodes) ? diagram.nodes : [];
    for (var i = 0; i < nodes.length; i++) {
      var id = nodes[i] && nodes[i].id;
      if (!id) return { ok: false, code: "invalid-node-id", message: "Node id is required." };
      if (ids[id]) return { ok: false, code: "duplicate-node-id", message: "Duplicate node id." };
      ids[id] = true;
    }
    var edges = Array.isArray(diagram.connectors) ? diagram.connectors : [];
    var edgeIds = {};
    for (var j = 0; j < edges.length; j++) {
      var edge = edges[j] || {};
      if (!edge.id) return { ok: false, code: "invalid-edge-id", message: "Connector id is required." };
      if (edgeIds[edge.id]) return { ok: false, code: "duplicate-edge-id", message: "Duplicate connector id." };
      edgeIds[edge.id] = true;
      if (!ids[edge.from] || !ids[edge.to]) {
        return { ok: false, code: "dangling-edge", message: "Connector endpoint is missing." };
      }
      if (edge.from === edge.to) {
        return { ok: false, code: "self-loop", message: "Connector cannot join a node to itself." };
      }
      var fromPort = edge.fromPort;
      var toPort = edge.toPort;
      if (fromPort && this.PORTS.indexOf(String(fromPort).toLowerCase()) < 0) {
        return { ok: false, code: "invalid-port", message: "Connector port is invalid." };
      }
      if (toPort && this.PORTS.indexOf(String(toPort).toLowerCase()) < 0) {
        return { ok: false, code: "invalid-port", message: "Connector port is invalid." };
      }
    }
    return { ok: true };
  },

  encodeRequest: function (diagram) {
    var rules = window.GBSlidesDiagramRules;
    if (!rules || typeof rules.encodeRequest !== "function") return "";
    var payload = diagram || {};
    var nodes = (payload.nodes || []).map(function (node) {
      return {
        id: node.id, text: node.text, x: node.x, y: node.y,
        w: node.w, h: node.h, color: node.color, level: node.level
      };
    });
    var edges = (payload.connectors || []).map(function (edge) {
      return {
        id: edge.id, from: edge.from, to: edge.to,
        fromPort: edge.fromPort, toPort: edge.toPort
      };
    });
    return rules.encodeRequest(nodes, edges);
  },

  layoutClient: function () {
    if (this._layoutClient) return this._layoutClient;
    var api = window.GBSlidesDiagram;
    if (!api || typeof api.createWorker !== "function") return null;
    if (typeof window.Worker !== "function") return null;
    try { this._layoutClient = api.createWorker({}); } catch (e) { this._layoutClient = null; }
    return this._layoutClient;
  },

  /// Requests a worker preview for one diagram revision. A stale response is
  /// discarded by the client (revision-bound) and never saves anything.
  previewLayout: function (diagram, revision, onDone) {
    var encoded = this.encodeRequest(diagram);
    var client = this.layoutClient();
    if (!encoded || !client) return null;
    return client.preview(encoded, revision, function (record) {
      if (typeof onDone !== "function") return;
      if (record && record.saved !== false) return;
      var decoded = window.GBSlidesDiagramRules &&
        typeof window.GBSlidesDiagramRules.outcomeFromText === "function"
        ? window.GBSlidesDiagramRules.outcomeFromText(record.output) : null;
      onDone({ diagramId: diagram && diagram.id, revision: revision, record: record, outcome: decoded });
    });
  },

  applyScene: function (diagram, scene) {
    if (!diagram || !scene || !Array.isArray(scene.nodes)) return false;
    var nodesById = {};
    scene.nodes.forEach(function (node) { nodesById[node.id] = node; });
    (diagram.nodes || []).forEach(function (node) {
      var next = nodesById[node.id];
      if (!next) return;
      node.x = next.x;
      node.y = next.y;
      if (next.w > 0) node.w = next.w;
      if (next.h > 0) node.h = next.h;
    });
    var edgesById = {};
    (scene.edges || []).forEach(function (edge) { edgesById[edge.id] = edge; });
    (diagram.connectors || []).forEach(function (connector) {
      var next = edgesById[connector.id];
      if (!next) return;
      if (next.fromPort) connector.fromPort = String(next.fromPort).toLowerCase();
      if (next.toPort) connector.toPort = String(next.toPort).toLowerCase();
      if (Array.isArray(next.path)) connector.path = next.path.map(function (point) {
        return [point[0], point[1]];
      });
    });
    return true;
  }
};

// #4850 — deleting a node removes its incident connectors in the same graph
// operation while preserving every surviving node's explicit position. One
// undo restores the node and both incident connectors from the checkpoint.
if (typeof SDPresets !== "undefined" && SDPresets) {
  SDPresets.removeNode = function (diagram, id) {
    if (!diagram || !Array.isArray(diagram.nodes)) return false;
    var at = this.indexOf(diagram, id);
    if (at < 0) return false;
    diagram.nodes.splice(at, 1);
    diagram.nodes.forEach(function (node) {
      if (node.parentId === id) node.parentId = null;
    });
    if (Array.isArray(diagram.connectors)) {
      diagram.connectors = diagram.connectors.filter(function (connector) {
        return connector.from !== id && connector.to !== id;
      });
    }
    if (SDFlow && typeof SDFlow.recompute === "function") {
      SDFlow.recompute(diagram);
    }
    return true;
  };
}
