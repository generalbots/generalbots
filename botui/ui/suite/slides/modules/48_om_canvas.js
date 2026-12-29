"use strict";

(function () {
  var OM = window.GBSlidesOM;
  var Ops = window.GBSlidesOMOps;
  var Draw = window.GBSlidesOMDraw;
  var smart = [];
  var drag = null;

  function canvas() {
    if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
      var active = window.SlideCanvas.activeCanvas();
      if (active) return active;
    }
    return (window.SlideCanvas && window.SlideCanvas.canvas) ||
      (typeof document !== "undefined" && document.getElementById("slide-canvas")) || null;
  }

  function el(tag, cls) { return Draw.el(tag, cls); }
  function svg(tag) { return Draw.svg(tag); }

  function ensureLayer() {
    var host = canvas();
    if (!host) return null;
    var layer = host.querySelector(".sl-om-layer");
    if (layer) {
      updateLocalBadge(layer);
      return layer;
    }
    layer = el("div", "sl-om-layer");
    layer.setAttribute("role", "group");
    layer.setAttribute("aria-label", OM.t("slides-om-layer-aria", "Object layer (local only)"));
    var rulers = el("div", "sl-om-rulers");
    rulers.appendChild(el("div", "sl-om-ruler sl-om-ruler-x"));
    rulers.appendChild(el("div", "sl-om-ruler sl-om-ruler-y"));
    layer.appendChild(rulers);
    layer.appendChild(el("div", "sl-om-grid"));
    var lines = svg("svg");
    lines.setAttribute("class", "sl-om-connectors");
    lines.setAttribute("aria-hidden", "true");
    layer.appendChild(lines);
    layer.appendChild(el("div", "sl-om-guides"));
    layer.appendChild(el("div", "sl-om-objects"));
    layer.appendChild(el("div", "sl-om-rubber"));
    host.appendChild(layer);
    updateLocalBadge(layer);
    return layer;
  }

  function localObjectList() {
    if (!OM || typeof OM.init !== "function") return [];
    var state = OM.init();
    var list = [];
    Object.keys(state.slides || {}).forEach(function (key) {
      var slide = state.slides[key];
      (slide && Array.isArray(slide.objects) ? slide.objects : []).forEach(function (node) {
        // #4847 — server-backed imported elements/connectors are editable and
        // saved; only genuinely local-only objects carry the warning badge.
        if (node && node.source !== "server") list.push(node);
      });
    });
    return list;
  }

  function localObjectName(node, index) {
    var text = node && (node.text || node.alt);
    if (typeof text === "string" && text.trim()) {
      var trimmed = text.trim().replace(/\s+/g, " ");
      return '"' + (trimmed.length > 28 ? trimmed.slice(0, 27) + "…" : trimmed) + '"';
    }
    var type = (node && node.type) || "object";
    return OM.t("slides-om-local-object-name", "{type} {n}", {
      type: type,
      n: index + 1
    });
  }

  /// #4200 — the local-only badge appears only when local tool objects exist,
  /// names the objects it covers, and stays outside the slide canvas.
  function updateLocalBadge(layer) {
    layer = layer || ensureLayer();
    var host = canvas();
    var parent = host && host.parentNode && host.parentNode !== layer ? host.parentNode : null;
    if (!host || !parent) return null;
    var objects = localObjectList();
    var badge = parent.querySelector ? parent.querySelector(".sl-om-local-badge") : null;
    if (!objects.length) {
      if (badge && badge.parentNode) badge.parentNode.removeChild(badge);
      if (typeof window.gbSlidesSetLocalOnlyContent === "function") {
        window.gbSlidesSetLocalOnlyContent([]);
      }
      return null;
    }
    if (!badge) {
      badge = el("span", "sl-om-local-badge");
      badge.setAttribute("data-i18n", "slides-om-local-only");
      badge.setAttribute("data-om-local-badge", "1");
      parent.appendChild(badge);
    }
    var names = objects.slice(0, 3).map(localObjectName);
    if (objects.length > 3) {
      names.push(OM.t("slides-om-local-more", "+{n} more", { n: objects.length - 3 }));
    }
    var label = OM.t(
      "slides-om-local-only-objects",
      "Local only — not saved to the server: {objects}",
      { objects: names.join(", ") }
    );
    badge.textContent = label;
    badge.setAttribute("title", label);
    badge.setAttribute("aria-label", label);
    badge.setAttribute("data-om-local-objects", objects.map(function (node) {
      return node.id || "";
    }).filter(Boolean).join(","));
    if (typeof window.gbSlidesSetLocalOnlyContent === "function") {
      window.gbSlidesSetLocalOnlyContent(objects.map(function (node, index) {
        return localObjectName(node, index).replace(/^"|"$/g, "");
      }));
    }
    return badge;
  }

  function render() {
    var layer = ensureLayer();
    if (!layer) return;
    if (window.GBSlidesOMServer && typeof window.GBSlidesOMServer.hydrate === "function") {
      window.GBSlidesOMServer.hydrate(false);
    }
    var s = OM.slide();
    var objects = layer.querySelector(".sl-om-objects");
    var lines = layer.querySelector(".sl-om-connectors");
    var guides = layer.querySelector(".sl-om-guides");
    if (!objects || !lines || !guides) return;
    while (objects.firstChild) objects.removeChild(objects.firstChild);
    OM.topLevel(OM.slideIndex()).forEach(function (node) {
      if (node.type === undefined) Draw.drawGroup(node, s, objects);
      else Draw.drawNode(node, objects);
    });
    Draw.drawConnectors(s, lines);
    Draw.drawGuides(s, guides, smart);
    Draw.drawGrid(layer, s);
    updateLocalBadge(layer);
  }

  function nodeFromEvent(event) {
    var target = event.target;
    return target && target.closest ? target.closest(".sl-om-node") : null;
  }
  function localPoint(event) {
    var host = canvas();
    if (!host) return { x: 0, y: 0 };
    var rect = host.getBoundingClientRect ? host.getBoundingClientRect() : { left: 0, top: 0 };
    var factor = (window.SlideCanvas && window.SlideCanvas.scale) || 1;
    return { x: (event.clientX - rect.left) / factor, y: (event.clientY - rect.top) / factor };
  }

  function beginDrag(event, box) {
    var id = box.getAttribute("data-om-id");
    if (event.shiftKey) OM.toggle(id);
    else if (!OM.isSelected(id)) OM.setSelection([id]);
    if (OM.penMode || OM.connectorMode) return;
    var working = OM.clone(OM.state);
    var s = working.slides[OM.slideKey()];
    if (!s) return;
    var selected = OM.selection.slice();
    var groupNode = selected.length === 1 && s.groups
      ? s.groups.find(function (group) { return group.id === selected[0]; })
      : null;
    var start = localPoint(event);
    var moved = false;
    var cancelled = false;
    var token = 0;
    smart = [];
    function onMove(moveEvent) {
      var point = localPoint(moveEvent);
      var dx = point.x - start.x, dy = point.y - start.y;
      if (Math.abs(dx) + Math.abs(dy) < 1 && !moved) return;
      moved = true;
      var snapped = groupNode && groupNode.source === "server"
        ? { dx: dx, dy: dy, guides: [] }
        : Ops.smartGuides(selected, dx, dy);
      dx = snapped.dx; dy = snapped.dy;
      if (groupNode) {
        drag.dx = dx; drag.dy = dy;
        drag.token = token + 1;
        var currentToken = drag.token;
        var baseSlide = OM.state.slides[OM.slideKey()];
        var revision = OM.revision || 0;
        Ops.previewGroupMove(baseSlide, groupNode.id, dx, dy, revision, function (outcome) {
          if (!drag || cancelled || drag.token !== currentToken) return;
          if (!outcome || !outcome.ok) return;
          var candidate = OM.clone(OM.state);
          var nextSlide = candidate.slides[OM.slideKey()];
          if (!nextSlide) return;
          if (!OM.applyGroupProjection(nextSlide, groupNode.id, outcome.output)) return;
          drag.candidate = candidate;
          drag.guides = snapped.guides;
          renderWorking(candidate, snapped.guides);
        });
        return;
      }
      smart = snapped.guides;
      OM.move(s, selected, dx - (drag.dx || 0), dy - (drag.dy || 0));
      drag.dx = dx; drag.dy = dy;
      renderWorking(working, smart);
    }
    function cleanup() {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("keydown", onKey);
      drag = null;
      smart = [];
    }
    function onKey(keyEvent) {
      if (!groupNode || keyEvent.key !== "Escape") return;
      keyEvent.preventDefault();
      cancelled = true;
      token += 1;
      Ops.cancelGroupMove();
      cleanup();
      render();
    }
    function onUp() {
      if (groupNode) {
        var finalDx = drag ? drag.dx : 0;
        var finalDy = drag ? drag.dy : 0;
        cleanup();
        if (cancelled) { render(); return; }
        if (moved) {
          Ops.cancelGroupMove();
          var baseSlide = OM.state.slides[OM.slideKey()];
          var outcome = Ops.groupMoveOutcome(groupNode.id, finalDx, finalDy, baseSlide, OM.revision || 0);
          if (outcome && outcome.ok) {
            var beforeState = OM.clone(OM.state);
            var candidate = OM.clone(OM.state);
            var nextSlide = candidate.slides[OM.slideKey()];
            if (nextSlide && OM.applyGroupProjection(nextSlide, groupNode.id, outcome.output)) {
              OM.replaceState(candidate, OM.t("slides-om-move", "move objects"));
              if (window.GBSlidesOMServer && typeof window.GBSlidesOMServer.commitGroupMove === "function") {
                window.GBSlidesOMServer.commitGroupMove({
                  groupId: groupNode.id, dx: finalDx, dy: finalDy,
                  before: beforeState, after: candidate, slideIndex: OM.slideIndex()
                });
              }
              return;
            }
          }
        }
        render();
        return;
      }
      cleanup();
      if (moved) OM.replaceState(working, OM.t("slides-om-move", "move objects"));
      else render();
    }
    drag = { dx: 0, dy: 0, token: 0 };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    if (groupNode) window.addEventListener("keydown", onKey);
  }

  function renderWorking(working, guides) {
    var previous = OM.state;
    OM.state = working;
    smart = guides;
    render();
    OM.state = previous;
  }

  function beginRubber(event) {
    var layer = ensureLayer();
    if (!layer) return;
    var rubber = layer.querySelector(".sl-om-rubber");
    if (!rubber) return;
    var start = localPoint(event);
    if (!event.shiftKey) OM.clearSelection();
    function onMove(moveEvent) {
      var point = localPoint(moveEvent);
      var x = Math.min(start.x, point.x), y = Math.min(start.y, point.y);
      rubber.style.left = x + "px"; rubber.style.top = y + "px";
      rubber.style.width = Math.abs(point.x - start.x) + "px";
      rubber.style.height = Math.abs(point.y - start.y) + "px";
      rubber.classList.add("is-active");
    }
    function onUp(moveEvent) {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      rubber.classList.remove("is-active");
      rubber.style.width = "0px"; rubber.style.height = "0px";
      var end = localPoint(moveEvent);
      var box = { x: Math.min(start.x, end.x), y: Math.min(start.y, end.y),
        w: Math.abs(end.x - start.x), h: Math.abs(end.y - start.y) };
      if (box.w < 3 || box.h < 3) return;
      var s = OM.slide();
      OM.topLevel(OM.slideIndex()).forEach(function (node) {
        var r = OM.rect(s, node.id);
        if (!r) return;
        if (r.x < box.x + box.w && r.x + r.w > box.x && r.y < box.y + box.h && r.y + r.h > box.y) {
          OM.add(node.id);
        }
      });
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  function beginPen(event) {
    var points = [localPoint(event)];
    function onMove(moveEvent) { points.push(localPoint(moveEvent)); }
    function onUp() {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      Ops.addFreeform(points);
      OM.penMode = false;
      render();
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  function onPointerDown(event) {
    if (event.button !== 0) return;
    var box = nodeFromEvent(event);
    if (box) {
      event.preventDefault();
      if (OM.connectorMode && OM.connectorMode.from && OM.connectorMode.from !== box.getAttribute("data-om-id")) {
        Ops.addConnector(OM.connectorMode.from, box.getAttribute("data-om-id"),
          OM.connectorMode.anchor || "center", "center");
        OM.connectorMode = null;
        render();
        return;
      }
      beginDrag(event, box);
      return;
    }
    if (OM.penMode) { event.preventDefault(); beginPen(event); return; }
    if (event.target && event.target.closest && event.target.closest(".sl-om-layer")) beginRubber(event);
  }

  function onKeyDown(event) {
    var target = event.target;
    if (target && target.closest && target.closest("input,textarea,select,[contenteditable='true']")) return;
    var key = event.key;
    if (!OM.selection.length) return;
    var step = event.shiftKey ? 1 : 10;
    if (key === "ArrowLeft") Ops.nudge(-step, 0);
    else if (key === "ArrowRight") Ops.nudge(step, 0);
    else if (key === "ArrowUp") Ops.nudge(0, -step);
    else if (key === "ArrowDown") Ops.nudge(0, step);
    else if (key === "Delete" || key === "Backspace") Ops.deleteSelected();
    else return;
    event.preventDefault();
  }

  function bind() {
    var host = canvas();
    if (host && !host.__omBound) {
      host.__omBound = true;
      host.addEventListener("pointerdown", onPointerDown);
    }
    if (!window.__omKeysBound && typeof document !== "undefined") {
      window.__omKeysBound = true;
      document.addEventListener("keydown", onKeyDown);
    }
    if (!OM.__canvasListenersBound) {
      OM.__canvasListenersBound = true;
      OM.on("change", render);
      OM.on("undo", render);
      OM.on("redo", render);
      OM.on("selection", render);
      if (typeof document !== "undefined" && document.body) {
        document.body.addEventListener("htmx:afterSwap", function () {
          setTimeout(function () {
            var current = canvas();
            if (current && !current.__omBound) bind();
            render();
          }, 0);
        });
      }
    }
    render();
  }

  window.GBSlidesOMCanvas = {
    render: render,
    bind: bind,
    canvas: canvas,
    clearSmartGuides: function () { smart = []; }
  };

  if (typeof document !== "undefined") {
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", bind);
    else bind();
  }
}());
