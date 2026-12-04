"use strict";

var harness = require("./webtest-slides-diagram/00_harness");

require("./webtest-slides-diagram/10_diagram");

harness.test("cycle connectors attach to the edges facing the next node", function () {
  var gb = harness.loadModules();
  var ns = [];
  for (var i = 0; i < 6; i++) {
    ns.push({ id: "c" + i, text: "c" + i, icon: "", color: "", level: 0, parentId: null,
      x: 0, y: 0, w: gb.presets.NODE_W, h: gb.presets.NODE_H });
  }
  var cs = gb.presets.layout("cycle", ns);
  gb.flow.recompute({ nodes: ns, connectors: cs });
  cs.forEach(function (c) {
    var from = gb.presets.byId({ nodes: ns }, c.from);
    var to = gb.presets.byId({ nodes: ns }, c.to);
    var ports = gb.flow.autoPorts(from, to);
    harness.assert(JSON.stringify(c.path[0]) === JSON.stringify([
      gb.flow.portPoint(from, ports[0]).x, gb.flow.portPoint(from, ports[0]).y
    ]), "cycle source port wrong for " + c.id);
    harness.assert(JSON.stringify(c.path[c.path.length - 1]) === JSON.stringify([
      gb.flow.portPoint(to, ports[1]).x, gb.flow.portPoint(to, ports[1]).y
    ]), "cycle target port wrong for " + c.id);
  });
});

harness.finish();
