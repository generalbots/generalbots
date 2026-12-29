"use strict";

// #2430/#4847 — local object-model canvas drawing helpers, split out of
// 48_om_canvas.js to keep every module under the 450-line limit.
(function () {
  var OM = window.GBSlidesOM;
  var svgNS = "http://www.w3.org/2000/svg";

  function paint(value, fallbackKey) {
    var T = window.GBIdentityTokens;
    if (!T || typeof T.resolve !== "function") return value || "";
    return T.resolve(value) || (fallbackKey ? T.color(fallbackKey) : "");
  }
  function el(tag, cls) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    return node;
  }
  function svg(tag) { return document.createElementNS(svgNS, tag); }

  function drawNode(node, host) {
    var r = { x: OM.num(node.x, 0), y: OM.num(node.y, 0), w: OM.num(node.w, 0), h: OM.num(node.h, 0) };
    var box = el("div", "sl-om-node sl-om-" + (node.type || "shape"));
    if (node.source === "server") box.classList.add("sl-om-imported");
    box.setAttribute("data-om-id", node.id);
    box.tabIndex = 0;
    box.setAttribute("role", "button");
    box.setAttribute("aria-label", node.alt || node.text ||
      OM.t("slides-om-node-default", "Object"));
    if (node.decorative) box.setAttribute("aria-hidden", "true");
    box.style.left = r.x + "px"; box.style.top = r.y + "px";
    box.style.width = r.w + "px"; box.style.height = r.h + "px";
    box.style.zIndex = String(node.z || 1);
    if (node.source === "server") {
      host.appendChild(box);
      return box;
    }
    if (node.fill) box.style.background = paint(node.fill, "accent");
    if (node.stroke) box.style.borderColor = paint(node.stroke, "line");
    if (node.opacity != null) box.style.opacity = String(node.opacity);
    if (node.locked) box.classList.add("is-locked");
    if (node.hidden) box.classList.add("is-hidden");
    if (OM.isSelected(node.id)) box.classList.add("is-selected");
    if (node.type === "text" && node.text) box.appendChild(el("span", "sl-om-text", node.text));
    if (node.type === "image" && node.src) {
      var img = el("img", "sl-om-image");
      img.setAttribute("src", node.src);
      img.setAttribute("alt", node.decorative ? "" : (node.alt || ""));
      box.appendChild(img);
    }
    if (node.crop && node.crop.shape && node.crop.shape !== "none") {
      box.classList.add("sl-om-mask-" + node.crop.shape);
    }
    if (node.type === "freeform" && Array.isArray(node.points) && node.points.length > 1) {
      var path = svg("svg");
      path.setAttribute("class", "sl-om-freeform");
      path.setAttribute("viewBox", "0 0 " + Math.max(1, r.w) + " " + Math.max(1, r.h));
      var line = svg("polyline");
      line.setAttribute("points", node.points.map(function (p) {
        return (p.x - r.x) + "," + (p.y - r.y);
      }).join(" "));
      line.setAttribute("fill", "none");
      line.setAttribute("stroke", paint(node.stroke || "token:accent", "accent"));
      line.setAttribute("stroke-width", String(node.strokeWidth || 2));
      path.appendChild(line);
      box.appendChild(path);
    }
    host.appendChild(box);
    return box;
  }

  function drawGroup(group, s, host) {
    var r = OM.rect(s, group.id);
    if (!r || !OM.descendants(s, group.id).length) return null;
    var box = el("div", "sl-om-node sl-om-group");
    box.setAttribute("data-om-id", group.id);
    box.setAttribute("role", "button");
    box.tabIndex = 0;
    box.setAttribute("aria-label", OM.t("slides-om-group-label", "Group"));
    box.style.left = r.x + "px"; box.style.top = r.y + "px";
    box.style.width = r.w + "px"; box.style.height = r.h + "px";
    box.style.zIndex = String(group.z || 1);
    if (group.locked) box.classList.add("is-locked");
    if (group.hidden) box.classList.add("is-hidden");
    if (OM.isSelected(group.id)) box.classList.add("is-selected");
    host.appendChild(box);
    return box;
  }

  function drawConnectors(s, svgRoot) {
    while (svgRoot.firstChild) svgRoot.removeChild(svgRoot.firstChild);
    OM.updateConnectors(s);
    (s.objects || []).forEach(function (o) {
      if (o.type !== "connector" || o.hidden || !o._a || !o._b) return;
      var line = svg("line");
      line.setAttribute("x1", String(o._a.x)); line.setAttribute("y1", String(o._a.y));
      line.setAttribute("x2", String(o._b.x)); line.setAttribute("y2", String(o._b.y));
      line.setAttribute("stroke", paint(o.stroke || "token:muted", "muted"));
      line.setAttribute("stroke-width", String(o.strokeWidth || 2));
      if (o.lineStyle === "dashed") line.setAttribute("stroke-dasharray", "8 5");
      if (o.lineStyle === "dotted") line.setAttribute("stroke-dasharray", "2 4");
      if (o.arrowEnd) line.setAttribute("marker-end", "url(#sl-om-arrow)");
      svgRoot.appendChild(line);
    });
    if (!svgRoot.querySelector("defs")) {
      var defs = svg("defs");
      var marker = svg("marker");
      marker.setAttribute("id", "sl-om-arrow");
      marker.setAttribute("markerWidth", "8"); marker.setAttribute("markerHeight", "8");
      marker.setAttribute("refX", "7"); marker.setAttribute("refY", "4");
      marker.setAttribute("orient", "auto");
      var triangle = svg("path");
      triangle.setAttribute("d", "M0,0 L8,4 L0,8 z");
      marker.appendChild(triangle); defs.appendChild(marker);
      svgRoot.insertBefore(defs, svgRoot.firstChild);
    }
  }

  function drawGuides(s, host, smart) {
    while (host.firstChild) host.removeChild(host.firstChild);
    (s.guides || []).concat(smart || []).forEach(function (g) {
      var line = el("div", "sl-om-guide sl-om-guide-" + g.axis);
      if (g.axis === "x") line.style.left = g.at + "px";
      else line.style.top = g.at + "px";
      host.appendChild(line);
    });
  }

  function drawGrid(layer, s) {
    var grid = layer.querySelector(".sl-om-grid");
    var settings = OM.settings();
    layer.classList.toggle("show-grid", !!settings.grid);
    layer.classList.toggle("show-rulers", !!settings.rulers);
    layer.classList.toggle("snap-grid", !!settings.snap);
    if (grid) {
      grid.style.backgroundSize = (settings.gridSize || 10) + "px " + (settings.gridSize || 10) + "px";
    }
  }

  window.GBSlidesOMDraw = {
    paint: paint,
    el: el,
    svg: svg,
    drawNode: drawNode,
    drawGroup: drawGroup,
    drawConnectors: drawConnectors,
    drawGuides: drawGuides,
    drawGrid: drawGrid
  };
}());
