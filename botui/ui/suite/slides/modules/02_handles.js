"use strict";

// #4191 — handles and the rotation control live on an unclipped selection
// layer in the canvas, positioned from the element's stored rectangle. The
// element's own content clipping stays independent.
SlideCanvas.selectionCanvas = function (el) {
  if (this.activeCanvas) {
    var active = this.activeCanvas();
    if (active && (!el || !el.closest || active.contains(el) || el === active)) return active;
  }
  if (el && el.closest) {
    var owner = el.closest(".sl-canvas");
    if (owner) return owner;
  }
  return this.canvas;
};

SlideCanvas.findHandles = function (el) {
  if (!el || !el.dataset || !el.dataset.id) return null;
  var canvas = this.selectionCanvas(el);
  if (!canvas || !canvas.querySelectorAll) return null;
  var id = String(el.dataset.id);
  var list = canvas.querySelectorAll(".sl-handles-container");
  for (var i = 0; i < list.length; i += 1) {
    if (list[i].dataset && list[i].dataset.handleFor === id) return list[i];
  }
  return null;
};

SlideCanvas.syncHandles = function (el) {
  if (!el) return;
  var container = this.findHandles(el) || (el.querySelector && el.querySelector(".sl-handles-container"));
  if (!container) return;
  var parsedX = parseFloat(el.style.left);
  var parsedY = parseFloat(el.style.top);
  var parsedW = parseFloat(el.style.width);
  var parsedH = parseFloat(el.style.height);
  var x = isFinite(parsedX) ? parsedX : 0;
  var y = isFinite(parsedY) ? parsedY : 0;
  var w = isFinite(parsedW) ? parsedW : (el.offsetWidth || 0);
  var h = isFinite(parsedH) ? parsedH : (el.offsetHeight || 0);
  var rotation = parseFloat(el.dataset.rotation) || 0;
  container.style.left = x + "px";
  container.style.top = y + "px";
  container.style.width = w + "px";
  container.style.height = h + "px";
  container.style.transform = "rotate(" + rotation + "deg)";
  container.style.transformOrigin = "center center";
};

SlideCanvas.addHandles = function (el) {
  this.removeHandles(el);
  var canvas = this.selectionCanvas(el);
  if (!canvas || !el || !el.dataset) return;
  var container = document.createElement("div");
  container.className = "sl-handles-container";
  container.dataset.handleFor = el.dataset.id || "";
  container.style.cssText = "position:absolute;pointer-events:none;z-index:var(--z-sticky);overflow:visible;box-sizing:border-box;";
  var self = this;

  HANDLE_POSITIONS.forEach(function (h) {
    var hd = document.createElement("div");
    hd.className = "sl-handle";
    hd.dataset.handle = h.pos;
    var sz = H_SZ;
    hd.style.cssText = "position:absolute;width:"+sz+"px;height:"+sz+
      "px;background:var(--id-accent);border:1px solid var(--id-surface-solid);border-radius:2px;"+
      "cursor:"+h.cursor+";pointer-events:all;z-index:var(--z-sticky);"+
      "top:calc("+(h.cy*100)+"% - "+(sz*h.cy)+"px - 1px);"+
      "left:calc("+(h.cx*100)+"% - "+(sz*h.cx)+"px - 1px);";
    self.makeResizeHandler(hd, el);
    container.appendChild(hd);
  });

  var rot = document.createElement("div");
  rot.className = "sl-rotator";
  rot.style.cssText = "position:absolute;top:-"+ROT_OFF+"px;left:calc(50% - "+ROT_H_SZ+"px + 4px);"+
    "width:10px;height:10px;border-radius:50%;background:var(--id-success);border:2px solid var(--id-surface-solid);"+
    "cursor:grab;pointer-events:all;z-index:var(--z-sticky);";
  var line = document.createElement("div");
  line.className = "sl-rotator-line";
  line.style.cssText = "position:absolute;top:-"+ROT_OFF+"px;left:calc(50% - 1px);width:2px;height:"+ROT_OFF+"px;background:var(--id-success);pointer-events:none;z-index:var(--z-sticky);";
  container.appendChild(line);

  self.makeRotateHandler(rot, line, el);
  container.appendChild(rot);
  canvas.appendChild(container);
  this.syncHandles(el);
};

SlideCanvas.removeHandles = function (el) {
  if (!el) return;
  var c = el.querySelector && el.querySelector(".sl-handles-container");
  if (c) c.remove();
  var overlay = this.findHandles ? this.findHandles(el) : null;
  if (overlay) overlay.remove();
};

SlideCanvas.makeResizeHandler = function (hd, el) {
  var pos = hd.dataset.handle;
  var self = this;
  hd.addEventListener("pointerdown", function (pe) {
    pe.stopPropagation();
    pe.preventDefault();
    if (pe.button !== undefined && pe.button !== 0) return;
    var startL = parseFloat(el.style.left) || 0;
    var startT = parseFloat(el.style.top) || 0;
    var parsedStartW = parseFloat(el.style.width);
    var parsedStartH = parseFloat(el.style.height);
    var startW = isFinite(parsedStartW) ? parsedStartW : el.offsetWidth;
    var startH = isFinite(parsedStartH) ? parsedStartH : el.offsetHeight;
    var startX = pe.clientX;
    var startY = pe.clientY;
    var scale = self.scale || 1;
    if (!(scale > 0)) scale = 1;
    var rotation = (parseFloat(el.dataset.rotation) || 0) * Math.PI / 180;
    var cos = Math.cos(rotation);
    var sin = Math.sin(rotation);
    var pointerId = pe.pointerId;
    var moved = false;

    var restore = function () {
      el.style.left = startL + "px";
      el.style.top = startT + "px";
      el.style.width = startW + "px";
      el.style.height = startH + "px";
      if (self.syncHandles) self.syncHandles(el);
    };

    var onMove = function (ev) {
      var dxPx = ev.clientX - startX;
      var dyPx = ev.clientY - startY;
      if (!moved && Math.sqrt(dxPx * dxPx + dyPx * dyPx) < DRAG_THRESHOLD) return;
      moved = true;
      var dxScreen = dxPx / scale;
      var dyScreen = dyPx / scale;
      // Resize along the element's local axes so a rotated object does not
      // stretch diagonally; keep the opposite edge anchored in screen space.
      var dx = dxScreen * cos + dyScreen * sin;
      var dy = -dxScreen * sin + dyScreen * cos;
      var nx = startL, ny = startT, nw = startW, nh = startH;

      if (pos.indexOf("e") >= 0) {
        nw = Math.max(20, startW + dx);
        var growEast = nw - startW;
        nx += growEast * (cos - 1) / 2;
        ny += growEast * sin / 2;
      }
      if (pos.indexOf("w") >= 0) {
        var west = Math.min(startW - 20, dx);
        nx += west * (1 + cos) / 2;
        ny += west * sin / 2;
        nw = startW - west;
      }
      if (pos.indexOf("s") >= 0) {
        nh = Math.max(20, startH + dy);
        var growSouth = nh - startH;
        nx -= growSouth * sin / 2;
        ny += growSouth * (cos - 1) / 2;
      }
      if (pos.indexOf("n") >= 0) {
        var north = Math.min(startH - 20, dy);
        nx -= north * sin / 2;
        ny += north * (1 + cos) / 2;
        nh = startH - north;
      }

      el.style.left = nx + "px";
      el.style.top = ny + "px";
      el.style.width = nw + "px";
      el.style.height = nh + "px";
      if (self.syncHandles) self.syncHandles(el);
    };
    var finish = function (commit) {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      if (el.releasePointerCapture && pointerId !== undefined) {
        try { el.releasePointerCapture(pointerId); } catch (err) { /* not captured */ }
      }
      if (!moved) return;
      if (!commit) {
        restore();
        return;
      }
      var changed = {};
      if (parseFloat(el.style.left) !== startL) changed.x = true;
      if (parseFloat(el.style.top) !== startT) changed.y = true;
      if (parseFloat(el.style.width) !== startW) changed.width = true;
      if (parseFloat(el.style.height) !== startH) changed.height = true;
      if (!changed.x && !changed.y && !changed.width && !changed.height) return;
      self.persistElement(el, null, changed, {
        left: startL + "px", top: startT + "px",
        width: startW + "px", height: startH + "px"
      });
    };
    var onUp = function () { finish(true); };
    var onCancel = function () { finish(false); };
    if (el.setPointerCapture && pointerId !== undefined) {
      try { el.setPointerCapture(pointerId); } catch (err) { /* ignore */ }
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
  });
};

SlideCanvas.makeRotateHandler = function (rotEl, line, el) {
  var self = this;
  rotEl.addEventListener("pointerdown", function (pe) {
    pe.stopPropagation();
    pe.preventDefault();
    if (pe.button !== undefined && pe.button !== 0) return;
    var rect = el.getBoundingClientRect();
    var cx = rect.left + rect.width / 2;
    var cy = rect.top + rect.height / 2;
    var startRotation = parseFloat(el.dataset.rotation) || 0;
    var startX = pe.clientX;
    var startY = pe.clientY;
    var startAngle = Math.atan2(pe.clientY - cy, pe.clientX - cx);
    var pointerId = pe.pointerId;
    var moved = false;
    var last = startRotation;

    var onMove = function (ev) {
      var dxPx = ev.clientX - startX;
      var dyPx = ev.clientY - startY;
      if (!moved && Math.sqrt(dxPx * dxPx + dyPx * dyPx) < DRAG_THRESHOLD) return;
      moved = true;
      var dx = ev.clientX - cx;
      var dy = ev.clientY - cy;
      var delta = Math.atan2(dy, dx) - startAngle;
      while (delta > Math.PI) delta -= Math.PI * 2;
      while (delta < -Math.PI) delta += Math.PI * 2;
      var deg = Math.round(startRotation + delta * 180 / Math.PI);
      last = deg;
      el.dataset.rotation = deg;
      el.style.transform = "rotate(" + deg + "deg)";
      self.updateRotationInput(el);
      if (self.syncHandles) self.syncHandles(el);
    };
    var finish = function (commit) {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      if (el.releasePointerCapture && pointerId !== undefined) {
        try { el.releasePointerCapture(pointerId); } catch (err) { /* not captured */ }
      }
      if (!moved) return;
      if (!commit) {
        el.dataset.rotation = startRotation;
        el.style.transform = "rotate(" + startRotation + "deg)";
        self.updateRotationInput(el);
        if (self.syncHandles) self.syncHandles(el);
        return;
      }
      if (last !== startRotation) {
        self.persistElement(el, null, { rotation: true }, {
          rotation: String(startRotation),
          transform: "rotate(" + startRotation + "deg)"
        });
      }
    };
    var onUp = function () { finish(true); };
    var onCancel = function () { finish(false); };
    if (el.setPointerCapture && pointerId !== undefined) {
      try { el.setPointerCapture(pointerId); } catch (err) { /* ignore */ }
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
  });
};
