(function () {
  "use strict";

  var G = window.GBDesignerGeometry;
  var S = window.GBDesignerState;
  if (!G || !S) return;

  var THRESHOLD = 6;
  var layer = null;
  var readout = null;
  var drag = null;

  function t(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback) : fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function nodeEl(id) {
    return document.getElementById(id);
  }

  function measure(node) {
    if (!node) return { x: 0, y: 0, w: 180, h: 90 };
    var el = nodeEl(node.id);
    return G.box({
      x: node.x,
      y: node.y,
      w: node.w || (el ? el.offsetWidth : 180),
      h: node.h || (el ? el.offsetHeight : 90)
    });
  }

  function canvasSize() {
    var inner = document.getElementById("canvas-inner");
    return { w: inner ? inner.offsetWidth : 3000, h: inner ? inner.offsetHeight : 2000 };
  }

  function ensureLayer() {
    var inner = document.getElementById("canvas-inner");
    if (!inner) return null;
    layer = document.getElementById("designer-guides");
    if (!layer || !layer.isConnected) {
      layer = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      layer.setAttribute("id", "designer-guides");
      layer.setAttribute("class", "designer-guides");
      layer.setAttribute("aria-hidden", "true");
      inner.appendChild(layer);
    }
    return layer;
  }

  function ensureReadout() {
    if (readout && readout.isConnected) return readout;
    var host = document.getElementById("canvas");
    if (!host) return null;
    readout = document.getElementById("designer-size-readout");
    if (!readout) {
      readout = document.createElement("div");
      readout.id = "designer-size-readout";
      readout.className = "designer-size-readout";
      readout.setAttribute("role", "status");
      readout.setAttribute("aria-live", "polite");
      readout.hidden = true;
      host.appendChild(readout);
    }
    return readout;
  }

  function setLine(svg, id, x1, y1, x2, y2, cls) {
    var line = svg.querySelector("#" + id);
    if (!line) {
      line = document.createElementNS("http://www.w3.org/2000/svg", "line");
      line.setAttribute("id", id);
      svg.appendChild(line);
    }
    line.setAttribute("x1", x1);
    line.setAttribute("y1", y1);
    line.setAttribute("x2", x2);
    line.setAttribute("y2", y2);
    line.setAttribute("class", cls || "designer-guide-line");
  }

  function clearGuides() {
    var svg = document.getElementById("designer-guides");
    if (svg) svg.innerHTML = "";
    if (readout) readout.hidden = true;
  }

  function selectedIds() {
    return S.selectedNodes ? Array.from(S.selectedNodes) : [];
  }

  function primary() {
    return S.selectedNode || selectedIds()[0] || null;
  }

  function drawSize(node) {
    var el = ensureReadout();
    if (!el || !node) return;
    var box = measure(node);
    el.textContent = Math.round(box.w) + " × " + Math.round(box.h);
    el.hidden = false;
    var nodeDom = nodeEl(node.id);
    var host = document.getElementById("canvas");
    if (!nodeDom || !host) return;
    var rect = nodeDom.getBoundingClientRect();
    var hostRect = host.getBoundingClientRect();
    el.style.left = Math.max(4, rect.left - hostRect.left + host.scrollLeft) + "px";
    el.style.top = Math.max(4, rect.top - hostRect.top + host.scrollTop - 28) + "px";
  }

  function targetsFor(exclude, size) {
    var targets = [{ x: 0, y: 0, w: size.w, h: size.h, canvas: true }];
    S.nodes.forEach(function (node) {
      if (exclude.indexOf(node.id) === -1) targets.push(measure(node));
    });
    return targets;
  }

  function alignmentFor(node, moving) {
    var box = measure(node);
    var size = canvasSize();
    var hit = G.snap(box, targetsFor(moving, size), THRESHOLD);
    return { x: hit.x, y: hit.y, box: box, size: size };
  }

  function drawAlignment(info) {
    var svg = ensureLayer();
    if (!svg) return;
    clearGuides();
    svg = ensureLayer();
    if (!svg) return;
    if (info.x) {
      setLine(svg, "gx", info.x.at, 0, info.x.at, info.size.h,
        info.x.canvas ? "designer-guide-line is-canvas" : "designer-guide-line");
    }
    if (info.y) {
      setLine(svg, "gy", 0, info.y.at, info.size.w, info.y.at,
        info.y.canvas ? "designer-guide-line is-canvas" : "designer-guide-line");
    }
    if (info.x && info.y) {
      var dot = document.createElementNS("http://www.w3.org/2000/svg", "circle");
      dot.setAttribute("id", "gdot");
      dot.setAttribute("r", "3");
      dot.setAttribute("class", "designer-guide-dot");
      dot.setAttribute("cx", info.x.at);
      dot.setAttribute("cy", info.y.at);
      svg.appendChild(dot);
    }
    var node = S.nodes.get(primary());
    if (node) drawSize(node);
  }

  function refreshProperties() {
    if (window.GBDesignerProperties && window.GBDesignerProperties.refresh) {
      window.GBDesignerProperties.refresh();
    }
  }

  function persistLayout() {
    if (window.GBDesignerChat && window.GBDesignerChat.saveLayout) window.GBDesignerChat.saveLayout();
  }

  function applyPositions(map) {
    Object.keys(map).forEach(function (id) {
      var node = S.nodes.get(id);
      var el = nodeEl(id);
      if (!node || !el) return;
      node.x = Math.round(map[id].x);
      node.y = Math.round(map[id].y);
      el.style.left = node.x + "px";
      el.style.top = node.y + "px";
    });
    updateConnections();
    refreshProperties();
  }

  function groupBounds(ids, dx, dy) {
    var entries = [];
    ids.forEach(function (id) {
      var origin = drag.origins[id];
      var node = S.nodes.get(id);
      if (!origin || !node) return;
      var box = measure(node);
      entries.push({ x: origin.x + dx, y: origin.y + dy, w: box.w, h: box.h });
    });
    return G.union(entries);
  }

  function begin(node) {
    var ids = selectedIds();
    if (ids.indexOf(node.id) === -1) ids = [node.id];
    var origins = {};
    ids.forEach(function (id) {
      var selected = S.nodes.get(id);
      if (selected && !selected.locked) origins[id] = { x: selected.x, y: selected.y };
    });
    var box = measure(node);
    drag = { ids: Object.keys(origins), origins: origins, node: node.id, w: box.w, h: box.h, moved: false };
    document.addEventListener("keydown", onDragKey, true);
    return drag;
  }

  function move(dx, dy, snapEnabled) {
    if (!drag) return;
    var base = drag.origins[drag.node];
    if (!base) return;
    var probe = { id: drag.node, x: base.x + dx, y: base.y + dy, w: drag.w, h: drag.h };
    var info = snapEnabled === false ? { x: null, y: null } : alignmentFor(probe, drag.ids);
    var finalDx = dx + (info.x ? info.x.delta : 0);
    var finalDy = dy + (info.y ? info.y.delta : 0);
    var bounds = groupBounds(drag.ids, finalDx, finalDy);
    var size = canvasSize();
    if (bounds.x < 0) finalDx -= bounds.x;
    else if (bounds.x + bounds.w > size.w) finalDx -= bounds.x + bounds.w - size.w;
    if (bounds.y < 0) finalDy -= bounds.y;
    else if (bounds.y + bounds.h > size.h) finalDy -= bounds.y + bounds.h - size.h;
    var map = {};
    drag.ids.forEach(function (id) {
      map[id] = { x: drag.origins[id].x + finalDx, y: drag.origins[id].y + finalDy };
    });
    applyPositions(map);
    drag.moved = true;
    info.box = { x: base.x + finalDx, y: base.y + finalDy, w: drag.w, h: drag.h };
    drawAlignment(info);
  }

  function onDragKey(event) {
    if (!drag || event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    cancel();
  }

  function finish() {
    if (!drag) return;
    var moved = drag.moved;
    drag = null;
    document.removeEventListener("keydown", onDragKey, true);
    clearGuides();
    if (moved) {
      saveToHistory();
      persistLayout();
    }
    renderHierarchy();
    refreshProperties();
    if (window.GBDesignerChat) window.GBDesignerChat.update();
  }

  function cancel() {
    if (!drag) return;
    var origins = drag.origins;
    drag = null;
    document.removeEventListener("keydown", onDragKey, true);
    applyPositions(origins);
    clearGuides();
    renderHierarchy();
    refreshProperties();
  }

  function align(mode) {
    var ids = selectedIds();
    if (ids.length < 2) {
      status(t("designer-align-needs-selection", "Select at least two components to align"));
      return;
    }
    var entries = ids.map(function (id) {
      var node = S.nodes.get(id);
      return { box: measure(node), locked: Boolean(node && node.locked) };
    });
    var positions = G.align(entries, mode);
    ids.forEach(function (id, index) {
      var node = S.nodes.get(id);
      var el = nodeEl(id);
      if (!node || !positions[index]) return;
      node.x = positions[index].x;
      node.y = positions[index].y;
      if (el) {
        el.style.left = node.x + "px";
        el.style.top = node.y + "px";
      }
    });
    updateConnections();
    saveToHistory();
    persistLayout();
    refreshProperties();
    renderHierarchy();
  }

  function status(message) {
    var el = document.getElementById("save-status");
    if (el) el.textContent = message;
  }

  function syncToolbar() {
    var toolbar = document.getElementById("designer-align-toolbar");
    if (!toolbar) return;
    var active = selectedIds().length >= 2;
    toolbar.setAttribute("data-active", active ? "true" : "false");
    Array.prototype.forEach.call(toolbar.querySelectorAll(".designer-align-btn"), function (button) {
      button.disabled = !active;
      button.setAttribute("aria-disabled", active ? "false" : "true");
    });
  }

  function renderHierarchy() {
    var list = document.getElementById("designer-hierarchy");
    if (!list) return;
    syncToolbar();
    var nodes = Array.from(S.nodes.values()).sort(function (a, b) {
      return (a.y - b.y) || (a.x - b.x) || a.id.localeCompare(b.id);
    });
    list.innerHTML = "";
    if (!nodes.length) {
      var empty = document.createElement("p");
      empty.className = "designer-hierarchy-empty";
      empty.textContent = t("designer-hierarchy-empty", "No components yet");
      list.appendChild(empty);
      return;
    }
    nodes.forEach(function (node) {
      var selected = selectedIds().indexOf(node.id) !== -1;
      var row = document.createElement("button");
      row.type = "button";
      row.className = "designer-hierarchy-row" + (selected ? " is-selected" : "");
      row.setAttribute("data-node-id", node.id);
      row.setAttribute("aria-pressed", selected ? "true" : "false");
      row.innerHTML = '<span class="designer-hierarchy-type"></span><span class="designer-hierarchy-id"></span><span class="designer-hierarchy-lock" aria-hidden="true"></span>';
      row.querySelector(".designer-hierarchy-type").textContent = node.type;
      row.querySelector(".designer-hierarchy-id").textContent = node.id;
      row.querySelector(".designer-hierarchy-lock").textContent = node.locked ? "🔒" : "";
      row.addEventListener("click", function (event) {
        selectNode(node.id, event.ctrlKey || event.metaKey || event.shiftKey);
      });
      list.appendChild(row);
    });
  }

  function applyAlignPreview(alignment) {
    var node = S.nodes.get(primary());
    if (!node || !alignment) return;
    if (alignment.x) node.x = Math.round(node.x + alignment.x.delta);
    if (alignment.y) node.y = Math.round(node.y + alignment.y.delta);
    var el = nodeEl(node.id);
    if (el) { el.style.left = node.x + "px"; el.style.top = node.y + "px"; }
    updateConnections();
    saveToHistory();
    persistLayout();
    refreshProperties();
    renderHierarchy();
  }

  function suggestAlignment(api) {
    var node = S.nodes.get(primary());
    if (!node) {
      api.showPreview({ message: t("designer-select-first", "Select a component first.") });
      return;
    }
    var info = alignmentFor(node, selectedIds());
    if (!info.x && !info.y) {
      api.showPreview({ message: t("designer-no-better-alignment", "This component is already aligned with its neighbours.") });
      return;
    }
    drawAlignment(info);
    var parts = [];
    if (info.x) parts.push(t("designer-align-x", "Move on X by") + " " + Math.round(info.x.delta) + "px");
    if (info.y) parts.push(t("designer-align-y", "Move on Y by") + " " + Math.round(info.y.delta) + "px");
    api.showPreview({
      message: t("designer-align-preview", "Preview applies only when you choose Apply.") + " " + parts.join(" · "),
      onApply: function () { applyAlignPreview(info); api.showPreview(null); },
      onDiscard: function () { clearGuides(); api.showPreview(null); }
    });
  }

  function selectNode(id, additive) {
    if (!S.selectedNodes) S.selectedNodes = new Set();
    var selected = S.selectedNodes.has(id);
    if (additive) {
      if (selected) S.selectedNodes.delete(id);
      else S.selectedNodes.add(id);
    } else if (!selected) {
      S.selectedNodes.clear();
      S.selectedNodes.add(id);
    }
    if (!S.selectedNodes.size) S.selectedNode = null;
    else if (S.selectedNodes.has(id)) S.selectedNode = id;
    else S.selectedNode = Array.from(S.selectedNodes)[S.selectedNodes.size - 1];
    S.nodes.forEach(function (node) {
      var el = nodeEl(node.id);
      if (el) el.classList.toggle("selected", S.selectedNodes.has(node.id));
    });
    updatePropertiesPanel();
    renderHierarchy();
    if (window.GBDesignerChat) window.GBDesignerChat.update();
  }

  function startNodeDrag(event, node, el) {
    var nodeDom = el || nodeEl(node.id);
    if (!nodeDom) return;
    if (node.locked) {
      status(t("designer-locked", "Locked elements cannot be moved"));
      return;
    }
    if (!S.selectedNodes || !S.selectedNodes.has(node.id)) selectNode(node.id, false);
    else S.selectedNode = node.id;
    var pointerId = event.pointerId;
    var startX = event.clientX;
    var startY = event.clientY;
    begin(node);
    if (window.gbCapturePointer) window.gbCapturePointer(nodeDom, pointerId);
    function onMove(ev) {
      if (ev.pointerId !== pointerId || !drag) return;
      move((ev.clientX - startX) / S.zoom, (ev.clientY - startY) / S.zoom, !ev.altKey);
    }
    function onUp(ev) {
      if (ev.pointerId !== pointerId) return;
      nodeDom.removeEventListener("pointermove", onMove);
      nodeDom.removeEventListener("pointerup", onUp);
      nodeDom.removeEventListener("pointercancel", onUp);
      if (window.gbReleasePointer) window.gbReleasePointer(nodeDom, pointerId);
      finish();
    }
    nodeDom.addEventListener("pointermove", onMove);
    nodeDom.addEventListener("pointerup", onUp);
    nodeDom.addEventListener("pointercancel", onUp);
    drawSize(node);
  }

  function init() {
    if (!document.getElementById("canvas-inner")) return;
    ensureLayer();
    renderHierarchy();
    if (window.GBDesignerChat) window.GBDesignerChat.mount();
    if (!window.__designerGuidesBound) {
      window.__designerGuidesBound = true;
      document.addEventListener("keydown", function (event) {
        if (event.altKey || event.ctrlKey || event.metaKey) return;
        var target = event.target;
        if (target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable)) return;
        var step = event.shiftKey ? 10 : 1;
        if (event.key === "ArrowLeft") { event.preventDefault(); nudge(-step, 0); }
        else if (event.key === "ArrowRight") { event.preventDefault(); nudge(step, 0); }
        else if (event.key === "ArrowUp") { event.preventDefault(); nudge(0, -step); }
        else if (event.key === "ArrowDown") { event.preventDefault(); nudge(0, step); }
      });
    }
  }

  function nudge(dx, dy) {
    if (window.GBDesignerProperties && window.GBDesignerProperties.nudge) window.GBDesignerProperties.nudge(dx, dy);
  }

  window.GBDesignerGuides = {
    align: align,
    cancel: cancel,
    suggestAlignment: suggestAlignment,
    renderHierarchy: renderHierarchy,
    measure: measure,
    nodeEl: nodeEl,
    primary: primary,
    syncToolbar: syncToolbar,
    init: init
  };

  window.selectNode = selectNode;
  window.startNodeDrag = startNodeDrag;
  var baseInit = window.initDesigner;
  if (typeof baseInit === "function") {
    window.initDesigner = function () {
      baseInit();
      init();
    };
  }
  if (document.readyState !== "loading") init();
})();
