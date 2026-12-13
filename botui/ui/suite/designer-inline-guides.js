(function () {
  "use strict";

  var S = window.GBDesignerState;
  var mount = null;
  var guides = null;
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
    var el = nodeEl(node.id);
    var w = node.w || (el ? el.offsetWidth : 160);
    var h = node.h || (el ? el.offsetHeight : 90);
    return { x: node.x, y: node.y, w: w, h: h };
  }

  function canvasSize() {
    var inner = document.getElementById("canvas-inner");
    return { w: inner ? inner.offsetWidth : 2000, h: inner ? inner.offsetHeight : 2000 };
  }

  function ensureLayer() {
    var inner = document.getElementById("canvas-inner");
    if (!inner) return null;
    var svg = document.getElementById("designer-guides");
    if (!svg) {
      svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      svg.setAttribute("id", "designer-guides");
      svg.setAttribute("class", "designer-guides");
      svg.setAttribute("aria-hidden", "true");
      inner.appendChild(svg);
    }
    return svg;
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
    if (guides) guides.innerHTML = "";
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
    if (!el) return;
    var box = measure(node);
    el.textContent = Math.round(box.w) + " × " + Math.round(box.h);
    el.hidden = false;
    var nodeDom = nodeEl(node.id);
    if (nodeDom) {
      var rect = nodeDom.getBoundingClientRect();
      var host = document.getElementById("canvas");
      if (host) {
        var hostRect = host.getBoundingClientRect();
        el.style.left = Math.max(4, rect.left - hostRect.left) + "px";
        el.style.top = Math.max(4, rect.top - hostRect.top - 28) + "px";
      }
    }
  }

  function alignmentFor(node, moving) {
    var box = measure(node);
    var size = canvasSize();
    var candidates = [];
    var self = { l: box.x, c: box.x + box.w / 2, r: box.x + box.w, t: box.y, m: box.y + box.h / 2, b: box.y + box.h };
    var others = [];
    S.nodes.forEach(function (other) {
      if (moving.indexOf(other.id) !== -1) return;
      others.push(measure(other));
    });
    var targets = [{ l: 0, c: size.w / 2, r: size.w, t: 0, m: size.h / 2, b: size.h, canvas: true }];
    others.forEach(function (o) {
      targets.push({ l: o.x, c: o.x + o.w / 2, r: o.x + o.w, t: o.y, m: o.y + o.h / 2, b: o.y + o.h });
    });
    var bestX = null;
    var bestY = null;
    targets.forEach(function (target) {
      ["l", "c", "r"].forEach(function (key) {
        var delta = target[key] - self[key];
        if (Math.abs(delta) <= 6 && (!bestX || Math.abs(delta) < Math.abs(bestX.delta))) {
          bestX = { delta: delta, at: target[key], canvas: target.canvas };
        }
      });
      ["t", "m", "b"].forEach(function (key) {
        var delta = target[key] - self[key];
        if (Math.abs(delta) <= 6 && (!bestY || Math.abs(delta) < Math.abs(bestY.delta))) {
          bestY = { delta: delta, at: target[key], canvas: target.canvas };
        }
      });
    });
    return { x: bestX, y: bestY, box: box, size: size };
  }

  function drawAlignment(info) {
    var svg = ensureLayer();
    if (!svg) return;
    clearGuides();
    var box = info.box;
    if (info.x) {
      setLine(svg, "gx", info.x.at, 0, info.x.at, info.size.h, info.x.canvas ? "designer-guide-line is-canvas" : "designer-guide-line");
    }
    if (info.y) {
      setLine(svg, "gy", 0, info.y.at, info.size.w, info.y.at, info.y.canvas ? "designer-guide-line is-canvas" : "designer-guide-line");
    }
    if (info.x && info.y) {
      var dot = svg.querySelector("#gdot");
      if (!dot) {
        dot = document.createElementNS("http://www.w3.org/2000/svg", "circle");
        dot.setAttribute("id", "gdot");
        dot.setAttribute("r", "3");
        dot.setAttribute("class", "designer-guide-dot");
        svg.appendChild(dot);
      }
      dot.setAttribute("cx", info.x.at);
      dot.setAttribute("cy", info.y.at);
    }
    drawSize(S.nodes.get(primary()));
  }

  function applyPositions(map) {
    Object.keys(map).forEach(function (id) {
      var node = S.nodes.get(id);
      var el = nodeEl(id);
      if (!node || !el) return;
      node.x = map[id].x;
      node.y = map[id].y;
      el.style.left = node.x + "px";
      el.style.top = node.y + "px";
    });
    updateConnections();
  }

  function begin(node) {
    var ids = selectedIds();
    if (ids.indexOf(node.id) === -1) ids = [node.id];
    var origins = {};
    ids.forEach(function (id) {
      var n = S.nodes.get(id);
      if (n && !n.locked) origins[id] = { x: n.x, y: n.y };
    });
    drag = { ids: Object.keys(origins), origins: origins, node: node, saved: false };
    document.addEventListener("keydown", onDragKey, true);
    return drag;
  }

  function move(dx, dy) {
    if (!drag) return;
    var base = drag.origins[drag.node.id];
    if (!base) return;
    var probe = { id: drag.node.id, x: base.x + dx, y: base.y + dy, w: drag.node.w, h: drag.node.h };
    var info = alignmentFor(probe, drag.ids);
    var finalDx = dx;
    var finalDy = dy;
    if (info.x) finalDx += info.x.delta;
    if (info.y) finalDy += info.y.delta;
    var map = {};
    drag.ids.forEach(function (id) {
      map[id] = { x: drag.origins[id].x + finalDx, y: drag.origins[id].y + finalDy };
    });
    applyPositions(map);
    info.box = { x: probe.x + (finalDx - dx), y: probe.y + (finalDy - dy), w: probe.w, h: probe.h };
    drawAlignment(info);
  }

  function onDragKey(e) {
    if (!drag || e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    cancel();
  }

  function finish() {
    if (!drag) return;
    var map = {};
    drag.ids.forEach(function (id) {
      var n = S.nodes.get(id);
      if (n) map[id] = { x: n.x, y: n.y };
    });
    drag = null;
    document.removeEventListener("keydown", onDragKey, true);
    clearGuides();
    Object.keys(map).forEach(function (id) {
      var n = S.nodes.get(id);
      if (n) { n.x = map[id].x; n.y = map[id].y; }
    });
    saveToHistory();
    renderHierarchy();
    updateChat();
  }

  function cancel() {
    if (!drag) return;
    var origins = drag.origins;
    drag = null;
    document.removeEventListener("keydown", onDragKey, true);
    applyPositions(origins);
    clearGuides();
    renderHierarchy();
  }

  function nudge(dx, dy) {
    var ids = selectedIds();
    if (!ids.length) return;
    var moved = false;
    ids.forEach(function (id) {
      var node = S.nodes.get(id);
      if (!node || node.locked) return;
      node.x += dx;
      node.y += dy;
      var el = nodeEl(id);
      if (el) el.style.left = node.x + "px";
      if (el) el.style.top = node.y + "px";
      moved = true;
    });
    if (!moved) {
      status(t("designer-locked", "Locked elements cannot be moved"));
      return;
    }
    updateConnections();
    saveToHistory();
    updatePropertiesPanel();
    renderHierarchy();
  }

  function align(mode) {
    var ids = selectedIds();
    if (ids.length < 2) {
      status(t("designer-align-needs-selection", "Select at least two components to align"));
      return;
    }
    var boxes = ids.map(function (id) { return measure(S.nodes.get(id)); });
    var left = Math.min.apply(null, boxes.map(function (b) { return b.x; }));
    var right = Math.max.apply(null, boxes.map(function (b) { return b.x + b.w; }));
    var top = Math.min.apply(null, boxes.map(function (b) { return b.y; }));
    var bottom = Math.max.apply(null, boxes.map(function (b) { return b.y + b.h; }));
    ids.forEach(function (id) {
      var node = S.nodes.get(id);
      if (!node || node.locked) return;
      var b = measure(node);
      if (mode === "left") node.x = left;
      else if (mode === "right") node.x = right - b.w;
      else if (mode === "center") node.x = left + (right - left - b.w) / 2;
      else if (mode === "top") node.y = top;
      else if (mode === "bottom") node.y = bottom - b.h;
      else if (mode === "middle") node.y = top + (bottom - top - b.h) / 2;
      var el = nodeEl(id);
      if (el) { el.style.left = node.x + "px"; el.style.top = node.y + "px"; }
    });
    updateConnections();
    saveToHistory();
    updatePropertiesPanel();
    renderHierarchy();
  }

  function status(message) {
    var el = document.getElementById("save-status");
    if (el) el.textContent = message;
  }

  function renderHierarchy() {
    var list = document.getElementById("designer-hierarchy");
    if (!list) return;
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
      var row = document.createElement("button");
      row.type = "button";
      row.className = "designer-hierarchy-row" + (selectedIds().indexOf(node.id) !== -1 ? " is-selected" : "");
      row.setAttribute("data-node-id", node.id);
      row.innerHTML = '<span class="designer-hierarchy-type"></span><span class="designer-hierarchy-id"></span><span class="designer-hierarchy-lock" aria-hidden="true"></span>';
      row.querySelector(".designer-hierarchy-type").textContent = node.type;
      row.querySelector(".designer-hierarchy-id").textContent = node.id;
      row.querySelector(".designer-hierarchy-lock").textContent = node.locked ? "🔒" : "";
      row.setAttribute("aria-pressed", selectedIds().indexOf(node.id) !== -1 ? "true" : "false");
      row.addEventListener("click", function (e) {
        selectNode(node.id, e.ctrlKey || e.metaKey || e.shiftKey);
      });
      list.appendChild(row);
    });
  }

  function applyAlignPreview(alignment) {
    var node = S.nodes.get(primary());
    if (!node || !alignment) return;
    if (alignment.x) node.x += alignment.x.delta;
    if (alignment.y) node.y += alignment.y.delta;
    var el = nodeEl(node.id);
    if (el) { el.style.left = node.x + "px"; el.style.top = node.y + "px"; }
    updateConnections();
    saveToHistory();
    updatePropertiesPanel();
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

  var chatHandle = null;

  function inlinePreviewApi() {
    var box = document.getElementById("designer-align-preview");
    function render(preview) {
      if (!box) return;
      box.innerHTML = "";
      box.hidden = !preview;
      if (!preview) return;
      var text = document.createElement("p");
      text.className = "designer-align-preview-text";
      text.textContent = preview.message || "";
      box.appendChild(text);
      if (preview.onApply) {
        var apply = document.createElement("button");
        apply.type = "button";
        apply.className = "designer-align-apply";
        apply.textContent = preview.applyLabel || t("entity-chat-apply-preview", "Apply preview");
        apply.addEventListener("click", function () { preview.onApply(); render(null); });
        box.appendChild(apply);
      }
      if (preview.onDiscard) {
        var discard = document.createElement("button");
        discard.type = "button";
        discard.className = "designer-align-discard";
        discard.textContent = t("entity-chat-discard-preview", "Discard");
        discard.addEventListener("click", function () { preview.onDiscard(); render(null); });
        box.appendChild(discard);
      }
    }
    return { showPreview: render };
  }

  function contextString() {
    var node = S.nodes.get(primary());
    if (!node) return t("designer-context-none", "No component selected");
    return t("designer-context-line", "Designer component {type} {id} at x={x}, y={y}, revision {rev}", {
      type: node.type, id: node.id, x: Math.round(node.x), y: Math.round(node.y), rev: S.historyIndex
    });
  }

  function mountChat() {
    if (!window.GBEntityChat || !window.GBEntityChat.attach) return;
    mount = document.getElementById("designer-chat-mount");
    if (!mount || mount.__gbChatBound) return;
    mount.__gbChatBound = true;
    mount.innerHTML = "";
    var wrap = document.createElement("div");
    wrap.className = "designer-chat-inline";
    var actions = document.createElement("div");
    actions.className = "designer-chat-actions";
    var suggest = document.createElement("button");
    suggest.type = "button";
    suggest.className = "designer-align-suggest";
    suggest.textContent = t("designer-suggest-alignment", "Suggest a better alignment");
    suggest.addEventListener("click", function () { suggestAlignment(inlinePreviewApi()); });
    actions.appendChild(suggest);
    var preview = document.createElement("div");
    preview.id = "designer-align-preview";
    preview.className = "designer-align-preview";
    preview.hidden = true;
    preview.setAttribute("role", "status");
    preview.setAttribute("aria-live", "polite");
    var target = document.createElement("div");
    wrap.appendChild(actions);
    wrap.appendChild(target);
    wrap.appendChild(preview);
    mount.appendChild(wrap);
    var config = {
      id: "designer",
      entity: { type: "app", id: "designer", name: "Designer" },
      question: t("designer-chat-question", "Suggest a better alignment for this component."),
      recheck: function () {
        if (!S.nodes.get(primary())) {
          return { allowed: false, message: t("designer-context-unavailable", "This component is no longer available. Select it again.") };
        }
        return { allowed: true };
      }
    };
    Object.defineProperty(config, "context", { get: contextString });
    chatHandle = window.GBEntityChat.attach(target, config);
  }

  function updateChat() {
    if (!chatHandle) return;
    var node = S.nodes.get(primary());
    chatHandle.update({
      entity: { name: node ? ("Designer · " + node.type + " " + node.id) : "Designer" },
      context: "selection"
    });
  }

  function installGeometry() {
    var base = window.updatePropertiesPanel;
    window.updatePropertiesPanel = function () {
      base();
      var node = S.nodes.get(primary());
      var content = document.getElementById("properties-content");
      if (!content || !node) return;
      var box = measure(node);
      var group = document.createElement("div");
      group.className = "property-group";
      group.innerHTML = '<div class="property-group-title">' + t("designer-geometry", "Geometry") + '</div>'
        + '<div class="property-field property-field-grid">'
        + '<label class="property-label">X<input type="number" class="property-input" data-geo="x" value="' + Math.round(box.x) + '"></label>'
        + '<label class="property-label">Y<input type="number" class="property-input" data-geo="y" value="' + Math.round(box.y) + '"></label>'
        + '<label class="property-label">W<input type="number" class="property-input" data-geo="w" min="40" value="' + Math.round(box.w) + '"></label>'
        + '<label class="property-label">H<input type="number" class="property-input" data-geo="h" min="30" value="' + Math.round(box.h) + '"></label>'
        + '</div>'
        + '<label class="property-lock"><input type="checkbox" data-geo="locked"' + (node.locked ? " checked" : "") + '> '
        + t("designer-lock", "Lock position") + '</label>';
      content.appendChild(group);
      group.querySelectorAll("[data-geo]").forEach(function (input) {
        input.addEventListener("change", function () {
          var n = S.nodes.get(primary());
          if (!n) return;
          var key = input.getAttribute("data-geo");
          if (key === "locked") n.locked = input.checked;
          else if (key === "w" || key === "h") {
            n[key] = Math.max(key === "w" ? 40 : 30, parseInt(input.value, 10) || 0);
            var el = nodeEl(n.id);
            if (el) el.style[key === "w" ? "width" : "height"] = n[key] + "px";
          } else n[key] = parseInt(input.value, 10) || 0;
          var el = nodeEl(n.id);
          if (el && key !== "w" && key !== "h") {
            el.style.left = n.x + "px";
            el.style.top = n.y + "px";
          }
          updateConnections();
          saveToHistory();
          renderHierarchy();
        });
      });
    };
  }

  function selectNode(id, additive) {
    if (!S.selectedNodes) S.selectedNodes = new Set();
    if (additive) {
      if (S.selectedNodes.has(id)) S.selectedNodes.delete(id);
      else S.selectedNodes.add(id);
    } else {
      S.selectedNodes.clear();
      S.selectedNodes.add(id);
    }
    if (!S.selectedNodes.size) {
      S.selectedNode = null;
    } else if (S.selectedNodes.has(id)) {
      S.selectedNode = id;
    } else {
      S.selectedNode = Array.from(S.selectedNodes)[S.selectedNodes.size - 1];
    }
    S.nodes.forEach(function (node) {
      var el = nodeEl(node.id);
      if (el) el.classList.toggle("selected", S.selectedNodes.has(node.id));
    });
    updatePropertiesPanel();
    renderHierarchy();
    updateChat();
  }

  function startNodeDrag(e, node, el) {
    var nodeDom = el || nodeEl(node.id);
    if (!nodeDom || node.locked) {
      if (node.locked) status(t("designer-locked", "Locked elements cannot be moved"));
      return;
    }
    if (!S.selectedNodes || !S.selectedNodes.has(node.id)) selectNode(node.id, false);
    var box = measure(node);
    var dragState = begin(node);
    dragState.node.w = box.w;
    dragState.node.h = box.h;
    var pointerId = e.pointerId;
    var startX = e.clientX;
    var startY = e.clientY;
    var dom = nodeDom;
    if (window.gbCapturePointer) window.gbCapturePointer(dom, pointerId);
    function onMove(ev) {
      if (ev.pointerId !== pointerId || !drag) return;
      move((ev.clientX - startX) / S.zoom, (ev.clientY - startY) / S.zoom);
    }
    function onUp(ev) {
      if (ev.pointerId !== pointerId) return;
      dom.removeEventListener("pointermove", onMove);
      dom.removeEventListener("pointerup", onUp);
      dom.removeEventListener("pointercancel", onUp);
      if (window.gbReleasePointer) window.gbReleasePointer(dom, pointerId);
      finish();
    }
    dom.addEventListener("pointermove", onMove);
    dom.addEventListener("pointerup", onUp);
    dom.addEventListener("pointercancel", onUp);
    drawSize(node);
  }

  function init() {
    if (!document.getElementById("canvas-inner")) return;
    ensureLayer();
    renderHierarchy();
    mountChat();
    if (!window.__designerGuidesBound) {
      window.__designerGuidesBound = true;
      document.addEventListener("keydown", function (e) {
        if (e.altKey || e.ctrlKey || e.metaKey) return;
        var target = e.target;
        if (target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable)) return;
        var step = e.shiftKey ? 10 : 1;
        if (e.key === "ArrowLeft") { e.preventDefault(); nudge(-step, 0); }
        else if (e.key === "ArrowRight") { e.preventDefault(); nudge(step, 0); }
        else if (e.key === "ArrowUp") { e.preventDefault(); nudge(0, -step); }
        else if (e.key === "ArrowDown") { e.preventDefault(); nudge(0, step); }
      });
    }
  }

  window.GBDesignerGuides = {
    align: align,
    nudge: nudge,
    cancel: cancel,
    suggestAlignment: suggestAlignment,
    renderHierarchy: renderHierarchy,
    init: init
  };

  function layoutKey() {
    var input = document.getElementById("current-filename");
    return "gb.designer.layout." + ((input && input.value) || "untitled");
  }

  function saveLayout() {
    var nodes = Array.from(S.nodes.values()).map(function (node) {
      var box = measure(node);
      return { type: node.type, x: node.x, y: node.y, w: box.w, h: box.h, locked: !!node.locked };
    });
    try {
      window.localStorage.setItem(layoutKey(), JSON.stringify(nodes));
    } catch (e) {
      window.gbLogError && window.gbLogError(e, "designer.saveLayout");
    }
  }

  function restoreLayout() {
    var raw = null;
    try {
      raw = window.localStorage.getItem(layoutKey());
    } catch (e) {
      raw = null;
    }
    if (!raw) return;
    var saved = null;
    try {
      saved = JSON.parse(raw);
    } catch (e) {
      return;
    }
    if (!Array.isArray(saved)) return;
    Array.from(S.nodes.values()).forEach(function (node, index) {
      var item = saved[index];
      if (!item || item.type !== node.type) return;
      node.x = Number(item.x) || 0;
      node.y = Number(item.y) || 0;
      if (item.w) node.w = Number(item.w);
      if (item.h) node.h = Number(item.h);
      node.locked = !!item.locked;
      var el = nodeEl(node.id);
      if (el) {
        el.style.left = node.x + "px";
        el.style.top = node.y + "px";
        if (node.w) el.style.width = node.w + "px";
        if (node.h) el.style.height = node.h + "px";
      }
    });
    updateConnections();
    renderHierarchy();
  }

  installGeometry();
  var baseSave = window.saveDesign;
  if (typeof baseSave === "function") {
    window.saveDesign = function () {
      saveLayout();
      return baseSave.apply(this, arguments);
    };
  }
  var baseParse = window.parseBasicCodeToNodes;
  if (typeof baseParse === "function") {
    window.parseBasicCodeToNodes = function () {
      var result = baseParse.apply(this, arguments);
      restoreLayout();
      return result;
    };
  }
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
