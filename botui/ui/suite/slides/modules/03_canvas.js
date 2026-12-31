"use strict";

// #4191 — every canvas write (drag/resize/rotate/delete/add) runs with the
// same double-submit CSRF header used by the import path. Direct Slides pages
// mount without the suite security bootstrap, so a bare fetch is rejected with
// 403 csrf_validation_failed and the optimistic move is rolled back.
function slidesCanvasWriteHeaders(base) {
  var headers = Object.assign({ "Content-Type": "application/json" }, base || {});
  try {
    if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
      headers = window.GBSecurity.buildAuthHeaders(headers);
    }
    if (typeof slidesCsrfHeaders === "function") {
      headers = slidesCsrfHeaders(headers);
    } else if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
  } catch (err) { /* same-origin cookie fallback */ }
  return headers;
}

// #4187 — editable text helpers. Paragraph elements separate lines; <br> is a
// soft line break; the bullet marker span is chrome, never content. Serializing
// the live editable DOM preserves empty lines so the model/PPTX receive them.
function slidesTextIsBlock(node) {
  if (!node || node.nodeType !== 1) return false;
  var tag = String(node.tagName || "").toLowerCase();
  return tag === "p" || tag === "div" || tag === "li" || /^h[1-6]$/.test(tag);
}

function slidesSerializeEditableText(host) {
  if (!host) return "";
  function skipNode(node) {
    if (!node || node.nodeType !== 1) return false;
    var cls = " " + String(node.className || "") + " ";
    return cls.indexOf(" sl-bullet ") >= 0 || node.getAttribute("aria-hidden") === "true";
  }
  function inlineText(node) {
    if (!node) return "";
    if (node.nodeType === 3) return String(node.nodeValue || "");
    if (node.nodeType !== 1) return "";
    if (skipNode(node)) return "";
    var tag = String(node.tagName || "").toLowerCase();
    if (tag === "br") return "\n";
    var out = "";
    var kids = node.childNodes || [];
    for (var i = 0; i < kids.length; i += 1) out += inlineText(kids[i]);
    return out;
  }
  var parts = [];
  var pending = "";
  function flushPending() {
    if (pending !== "") {
      parts.push(pending);
      pending = "";
    }
  }
  function walk(node) {
    if (!node) return;
    if (node.nodeType === 3) {
      pending += String(node.nodeValue || "");
      return;
    }
    if (node.nodeType !== 1) return;
    if (skipNode(node)) return;
    var tag = String(node.tagName || "").toLowerCase();
    if (tag === "br") {
      pending += "\n";
      return;
    }
    if (slidesTextIsBlock(node)) {
      flushPending();
      var block = "";
      if (tag === "li") block = "• ";
      var kids = node.childNodes || [];
      for (var i = 0; i < kids.length; i += 1) block += inlineText(kids[i]);
      parts.push(block);
      return;
    }
    var children = node.childNodes || [];
    for (var j = 0; j < children.length; j += 1) walk(children[j]);
  }
  var roots = host.childNodes || [];
  for (var r = 0; r < roots.length; r += 1) walk(roots[r]);
  flushPending();
  if (!parts.length) return "";
  return parts.join("\n");
}

function slidesEditableHost(el) {
  if (!el) return null;
  return el.querySelector ? (el.querySelector(".sl-text") || el.querySelector("p, h1, h2, h3") || el) : el;
}

function slidesInsertPlainTextAtSelection(text) {
  if (!text || !window.getSelection || !document.createElement) return false;
  var selection = window.getSelection();
  if (!selection || !selection.rangeCount) return false;
  var range = selection.getRangeAt(0);
  range.deleteContents();
  var lines = String(text).replace(/\r\n?/g, "\n").split("\n");
  var fragment = document.createDocumentFragment();
  var last = null;
  for (var i = 0; i < lines.length; i += 1) {
    if (i > 0) {
      last = document.createElement("br");
      fragment.appendChild(last);
    }
    if (lines[i] !== "") {
      last = document.createTextNode(lines[i]);
      fragment.appendChild(last);
    }
  }
  range.insertNode(fragment);
  if (last) {
    range.setStartAfter(last);
    range.collapse(true);
    selection.removeAllRanges();
    selection.addRange(range);
  }
  return true;
}

window.SlidesTextEditing = {
  serialize: slidesSerializeEditableText,
  host: slidesEditableHost,
  insertPlainText: slidesInsertPlainTextAtSelection
};

// #3877 — the formatting toggles report the element that is selected now, not
// the value of the last click. Every selection change re-reads that element.
function slidesSyncFormatToolbar() {
  if (window.GBSlidesToolbar && typeof window.GBSlidesToolbar.sync === "function") {
    window.GBSlidesToolbar.sync();
  }
}

SlideCanvas.bindCanvasClick = function () {
  var self = this;
  if (!this.canvas) return;
  this.canvas.addEventListener("pointerdown", function (e) {
    if (e.target === self.canvas || e.target.classList.contains("sl-canvas")) {
      self.deselectAll();
    }
  });
};

SlideCanvas.deselectAll = function () {
  var self = this;
  this.selectedId = null;
  if (this.syncDeleteButton) this.syncDeleteButton();
  var canvas = this.activeCanvas ? this.activeCanvas() : this.canvas;
  $$(".sl-element", canvas).forEach(function (el) {
    el.style.outline = "none";
    self.removeHandles(el);
  });
  if (canvas && canvas.querySelectorAll) {
    $$(".sl-handles-container", canvas).forEach(function (node) { node.remove(); });
  }
  var rg = document.getElementById("rotation-group");
  if (rg) rg.style.display = "none";
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("cursor", {
      slide_index: parseInt((this.canvas && this.canvas.dataset.slideId) || "0", 10) || 0,
      element_id: null
    });
  }
  slidesSyncFormatToolbar();
};

SlideCanvas.selectElement = function (el) {
  var self = this;
  var canvas = (el.closest && el.closest(".sl-canvas")) ||
    (this.activeCanvas ? this.activeCanvas() : this.canvas);
  if (!canvas || (canvas.contains && !canvas.contains(el)) ||
      (this.activeCanvas && canvas !== this.activeCanvas())) return;
  this.selectedId = el.dataset.id;
  if (this.syncDeleteButton) this.syncDeleteButton();
  $$(".sl-element", canvas).forEach(function (x) {
    if (x.classList && x.classList.contains && x.classList.contains("sl-preview-element")) return;
    var isSel = x === el;
    x.style.outline = isSel ? "2px solid var(--id-accent)" : "none";
    if (isSel) {
      self.addHandles(x);
    } else {
      self.removeHandles(x);
    }
  });
  this.syncRotationInput(el);
  var rg = document.getElementById("rotation-group");
  if (rg) rg.style.display = "inline-flex";
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("cursor", {
      slide_index: parseInt((this.canvas && this.canvas.dataset.slideId) || "0", 10) || 0,
      element_id: el.dataset.id
    });
  }
  slidesSyncFormatToolbar();
};

SlideCanvas.bindElement = function (el) {
  var self = this;
  el.addEventListener("pointerdown", function (e) {
    if (e.button !== undefined && e.button !== 0) return;
    if (e.target.isContentEditable) return;
    if (e.target.closest && e.target.closest("[contenteditable=true]")) return;
    if (e.target.closest(".sl-handle") || e.target.closest(".sl-rotator")) return;
    var canvas = self.activeCanvas ? self.activeCanvas() : self.canvas;
    if (canvas && el.closest && !canvas.contains(el)) return;
    self.selectElement(el);
    var rect = el.getBoundingClientRect();
    var cRect = canvas ? canvas.getBoundingClientRect() : { left: 0, top: 0 };
    var scale = self.scale || 1;
    if (!(scale > 0)) scale = 1;
    var parsedLeft = parseFloat(el.style.left);
    var parsedTop = parseFloat(el.style.top);
    var start = {
      x: e.clientX,
      y: e.clientY,
      left: isFinite(parsedLeft) ? parsedLeft : ((rect.left - cRect.left) / scale),
      top: isFinite(parsedTop) ? parsedTop : ((rect.top - cRect.top) / scale),
      moved: false
    };
    var onMove = function (ev) {
      var dxPx = ev.clientX - start.x;
      var dyPx = ev.clientY - start.y;
      if (!start.moved && Math.sqrt(dxPx * dxPx + dyPx * dyPx) < DRAG_THRESHOLD) return;
      start.moved = true;
      var dx = dxPx / scale;
      var dy = dyPx / scale;
      el.style.left = (start.left + dx) + "px";
      el.style.top = (start.top + dy) + "px";
      if (self.syncHandles) self.syncHandles(el);
    };
    var finish = function (commit) {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      if (el.releasePointerCapture && start.pointerId !== undefined) {
        try { el.releasePointerCapture(start.pointerId); } catch (err) { /* not captured */ }
      }
      if (!start.moved) return;
      if (!commit) {
        el.style.left = start.left + "px";
        el.style.top = start.top + "px";
        if (self.syncHandles) self.syncHandles(el);
        return;
      }
      var nextLeft = parseFloat(el.style.left) || 0;
      var nextTop = parseFloat(el.style.top) || 0;
      if (nextLeft === start.left && nextTop === start.top) return;
      var changed = {};
      if (nextLeft !== start.left) changed.x = true;
      if (nextTop !== start.top) changed.y = true;
      if (window.SlidesUndo && typeof window.SlidesUndo.recordMove === "function") {
        var slideIndex = parseInt((canvas && canvas.dataset && canvas.dataset.slideId) || "0", 10) || 0;
        var width = parseFloat(el.style.width) || el.offsetWidth || 0;
        var height = parseFloat(el.style.height) || el.offsetHeight || 0;
        window.SlidesUndo.recordMove({
          changes: [{
            elementId: el.dataset.id,
            before: { x: start.left, y: start.top, width: width, height: height },
            after: { x: nextLeft, y: nextTop, width: width, height: height }
          }]
        }, slideIndex);
      }
      self.persistElement(el, null, changed, {
        left: start.left + "px",
        top: start.top + "px"
      });
    };
    var onUp = function () { finish(true); };
    var onCancel = function () { finish(false); };
    start.pointerId = e.pointerId;
    if (el.setPointerCapture && e.pointerId !== undefined) {
      try { el.setPointerCapture(e.pointerId); } catch (err) { /* ignore */ }
    }
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    e.stopPropagation();
  });
  el.addEventListener("dblclick", function (e) {
    if (el.dataset.type === "text" || el.dataset.type === "title") {
      var t = slidesEditableHost(el);
      if (!t) t = el;
      var beforeSnapshot = window.SlidesUndoPayload && typeof window.SlidesUndoPayload.elementSnapshot === "function"
        ? window.SlidesUndoPayload.elementSnapshot(el)
        : null;
      var beforeText = slidesSerializeEditableText(t);
      t.contentEditable = "true";
      if (t.focus) t.focus();
      var slideIdx = parseInt((el.closest && el.closest(".sl-canvas") && el.closest(".sl-canvas").dataset.slideId) ||
        (self.canvas && self.canvas.dataset.slideId) || "0", 10) || 0;
      var onInput = function () {
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.send("typing_start", { slide_index: slideIdx, element_id: el.dataset.id });
        }
      };
      var onPaste = function (ev) {
        var clipboard = ev.clipboardData || window.clipboardData;
        if (!clipboard || typeof clipboard.getData !== "function") return;
        var pasted = clipboard.getData("text/plain");
        if (pasted === null || pasted === undefined) return;
        ev.preventDefault();
        slidesInsertPlainTextAtSelection(String(pasted));
        onInput();
      };
      var finish = function () {
        t.removeEventListener("input", onInput);
        t.removeEventListener("paste", onPaste);
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.send("typing_stop", {});
        }
        t.contentEditable = "false";
        var text = slidesSerializeEditableText(t);
        if (text === beforeText) return;
        var afterSnapshot = window.SlidesUndoPayload && typeof window.SlidesUndoPayload.elementSnapshot === "function"
          ? window.SlidesUndoPayload.elementSnapshot(el)
          : null;
        if (afterSnapshot) afterSnapshot.content.text = text;
        var entry = null;
        if (beforeSnapshot && afterSnapshot && window.SlidesUndo && typeof window.SlidesUndo.recordElementChange === "function") {
          entry = window.SlidesUndo.recordElementChange(el.dataset.id, beforeSnapshot, afterSnapshot, slideIdx);
        }
        var request = self.persistElement(el, text);
        if (request && typeof request.then === "function") {
          request.then(function (result) {
            if (result && result.conflict) return;
            if (window.htmx && typeof window.refreshSlideView === "function") {
              window.refreshSlideView(slideIdx);
            }
          });
        }
      };
      t.addEventListener("input", onInput);
      t.addEventListener("paste", onPaste);
      t.addEventListener("blur", finish, { once: true });
    }
    e.stopPropagation();
  });
};

SlideCanvas.deleteElement = function (el) {
  if (!el) return;
  var canvas = (el.closest && el.closest(".sl-canvas")) ||
    (this.activeCanvas ? this.activeCanvas() : this.canvas);
  if (!canvas || (canvas.contains && !canvas.contains(el)) ||
      (this.activeCanvas && canvas !== this.activeCanvas())) return;
  var slide = canvas ? canvas.dataset.slideId : "0";
  var deck = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
  var elementId = el.dataset.id;
  var slideIndex = parseInt(slide, 10) || 0;
  var parent = el.parentNode;
  var nextSibling = el.nextSibling;
  var wasSelected = this.selectedId === elementId;
  this.removeHandles(el);
  el.remove();
  if (wasSelected) {
    this.selectedId = null;
    if (this.syncDeleteButton) this.syncDeleteButton();
    var rg = document.getElementById("rotation-group");
    if (rg) rg.style.display = "none";
  }
  var self = this;
  var handledConflict = false;
  function restoreElement() {
    if (!parent || parent.isConnected === false ||
        (parent.contains && parent.contains(el))) return;
    var reference = nextSibling && nextSibling.parentNode === parent ? nextSibling : null;
    try { parent.insertBefore(el, reference); } catch (_) { parent.appendChild(el); }
    if (wasSelected && self && typeof self.selectElement === "function" && !self.selectedId &&
        (self.activeCanvas ? self.activeCanvas() === canvas : self.canvas === canvas)) {
      self.selectElement(el);
    }
  }
  fetch("/api/slides/element/delete", {
    method: "POST",
    headers: slidesCanvasWriteHeaders(),
    body: JSON.stringify({
      presentation_id: deck,
      slide_index: slideIndex,
      element_id: elementId
    })
  }).then(function (response) {
    if (response && (response.status === 401 || response.status === 403)) {
      var denied = new Error("HTTP " + response.status);
      denied.denied = true;
      denied.status = response.status;
      throw denied;
    }
    var bodyPromise = response && typeof response.json === "function"
      ? response.json().catch(function () { return null; })
      : Promise.resolve(null);
    return bodyPromise.then(function (body) {
      if (body && window.GBSlidesConflict &&
          typeof window.GBSlidesConflict.fromBody === "function") {
        var conflict = window.GBSlidesConflict.fromBody(body);
        if (conflict) {
          handledConflict = true;
          if (window.GBSlidesClose && typeof window.GBSlidesClose.markDirty === "function") {
            window.GBSlidesClose.markDirty();
          }
          var context = {
            origin: "element",
            deckId: deck,
            body: body,
            slideIndex: slideIndex,
            elementId: elementId
          };
          if (typeof window.GBSlidesConflict.noteMutation === "function") {
            window.GBSlidesConflict.noteMutation(conflict, context);
          } else if (typeof window.GBSlidesConflict.show === "function") {
            window.GBSlidesConflict.show(conflict, context);
          }
          return { conflict: true };
        }
      }
      if (!response || !response.ok) throw new Error("HTTP " + (response && response.status || "error"));
      if (body && body.success === false) throw new Error(body.message || "Delete refused");
      if (window.SlidesUndo && typeof window.SlidesUndo.recordDelete === "function" &&
          !(window.SlidesUndo.isApplying && window.SlidesUndo.isApplying())) {
        window.SlidesUndo.recordDelete(elementId, el, slideIndex);
      }
      return { ok: true };
    });
  }).catch(function (err) {
    if (handledConflict) return;
    console.error("[gb-slides] Failed to delete element:", err);
    // #4190 — a failed delete restores the object, selection and preview so
    // the user never sees a ghost deletion the server rejected.
    restoreElement();
    if (window.SlidesUndo && typeof window.SlidesUndo.updateButtons === "function") window.SlidesUndo.updateButtons();
    if (err && err.denied) {
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          siT("slides-readonly-title", "Read-only"),
          siT("slides-edit-denied", "This share does not allow editing."),
          "error"
        );
      }
      return;
    }
    if (window.GBToasts && window.GBToasts.show) {
      var detail = err && err.message ? String(err.message) : "HTTP error";
      window.GBToasts.show(
        siT("slides-delete-failed-title", "Delete failed"),
        siT("slides-delete-failed", "Could not delete the element — try again.", { error: detail }),
        "error"
      );
    }
  }.bind(this));
  if (window.recordSlidesEdit) window.recordSlidesEdit();
  if (window.recordSlidesSnapshot) window.recordSlidesSnapshot();
};

SlideCanvas.bindGlobalKeys = function () {
  var self = this;
  if (SlideCanvas._globalKeysBound) return;
  SlideCanvas._globalKeysBound = true;
  document.addEventListener("keydown", function (e) {
    var focused = document.querySelector(".window-element-glass.window-focused, .window-element.window-focused");
    var activeCanvas = self.activeCanvas ? self.activeCanvas() : self.canvas;
    if (focused && (!activeCanvas || !focused.contains(activeCanvas))) return;
    if (self.canvas !== activeCanvas) return;
    if (e.target.isContentEditable) return;
    if (e.target.closest && e.target.closest("input,textarea,select,[contenteditable=true]")) return;
    if (!self.selectedId) return;
    var el = self.elementById(self.selectedId);
    if (!el) {
      self.selectedId = null;
      if (self.syncDeleteButton) self.syncDeleteButton();
      var rg = document.getElementById("rotation-group");
      if (rg) rg.style.display = "none";
      return;
    }
    var step = e.shiftKey ? 10 : 1;
    var x = parseFloat(el.style.left) || 0;
    var y = parseFloat(el.style.top) || 0;
    var changed = {};
    var previous = {};
    if (e.key === "ArrowLeft") { previous.left = x + "px"; x -= step; changed.x = true; e.preventDefault(); }
    else if (e.key === "ArrowRight") { previous.left = x + "px"; x += step; changed.x = true; e.preventDefault(); }
    else if (e.key === "ArrowUp") { previous.top = y + "px"; y -= step; changed.y = true; e.preventDefault(); }
    else if (e.key === "ArrowDown") { previous.top = y + "px"; y += step; changed.y = true; e.preventDefault(); }
    else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      self.deleteElement(el);
      return;
    } else { return; }
    if (changed.x) el.style.left = x + "px";
    if (changed.y) el.style.top = y + "px";
    if (self.syncHandles) self.syncHandles(el);
    self.persistElement(el, null, changed, previous);
  });
};

SlideCanvas.bindCanvasScroll = function (host) {
  if (!host) return;
  var c = host.querySelector(".sl-canvas-scroll");
  if (!c) return;
  if (c.dataset.gbScrollBound) return;
  // Wheel zoom is owned by GBSlidesZoom (04e_zoom.js) so Fit, 100% and the
  // +/- controls share one scale and the event never zooms twice.
  c.dataset.gbScrollBound = "1";
};

SlideCanvas.bindQuickShapes = function () {
  var self = this;
  $$(".quick-shape").forEach(function (btn) {
    if (btn.dataset.gbShapeBound) return;
    btn.dataset.gbShapeBound = "1";
    btn.addEventListener("click", function () {
      var type = btn.dataset.shape;
      self.insertShape(type);
    });
  });
};

SlideCanvas.insertShape = function (type) {
  if (!this.canvas) return;
  var slideId = this.canvas.dataset.slideId || "0";
  var shapeStyle = "";
  if (type === "rectangle") {
    shapeStyle = "border-radius:4px;";
  } else if (type === "circle") {
    shapeStyle = "border-radius:50%;";
  } else if (type === "triangle") {
    shapeStyle = "clip-path:polygon(50% 0%, 0% 100%, 100% 100%);";
  }
  var id = "el_" + Date.now() + "_" + Math.random().toString(36).slice(2, 6);
  var el = document.createElement("div");
  el.className = "sl-element";
  el.dataset.id = id;
  el.dataset.type = "shape";
  el.dataset.rotation = 0;
  var x = 150 + Math.random() * 200;
  var y = 100 + Math.random() * 150;
  el.style.cssText = "position:absolute;left:"+x+"px;top:"+y+"px;width:120px;height:80px;"+
    "background:var(--id-accent);"+shapeStyle+
    "border:1px solid var(--id-hl-function);color:var(--id-gray-100);display:flex;align-items:center;justify-content:center;"+
    "font-size:var(--id-text-sm);transform:rotate(0deg);";
  this.canvas.appendChild(el);
  this.bindElement(el);
  this.selectElement(el);
  var payload = {
    presentation_id: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
    slide_id: slideId,
    element_id: id,
    element_type: "shape",
    shape_type: type,
    x: x, y: y, width: 120, height: 80,
    rotation: 0,
    fill: (window.GBIdentityTokens && window.GBIdentityTokens.color("accent")) || ""
  };
  fetch("/api/slides/element/add", {
    method: "POST",
    headers: slidesCanvasWriteHeaders(),
    body: JSON.stringify(payload)
  }).catch(function (err) {
    console.error("[gb-slides] Failed to add element:", err);
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show("Slides", "Could not save new element", "error");
    }
  });
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("slide_update", { data: { content: JSON.stringify(payload) }, slide_index: parseInt(slideId, 10) || 0, element_id: id });
  }
};

SlideCanvas.persistElement = function (el, text, changed, previous) {
  var canvas = (el && el.closest && el.closest(".sl-canvas")) ||
    (this.activeCanvas ? this.activeCanvas() : this.canvas);
  var slide = canvas ? canvas.dataset.slideId : null;
  if (!slide) return Promise.resolve();
  var zoom = this.scale || 1;
  if (!(zoom > 0)) zoom = 1;
  var payload = {
    presentation_id: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
    slide_id: slide,
    element_id: el.dataset.id
  };
  var all = !changed || changed === true;
  var hasChange = typeof text === "string";
  if (all || changed.x) { payload.x = parseFloat(el.style.left) || 0; hasChange = true; }
  if (all || changed.y) { payload.y = parseFloat(el.style.top) || 0; hasChange = true; }
  if (all || changed.width) { payload.width = parseFloat(el.style.width) || (el.offsetWidth / zoom); hasChange = true; }
  if (all || changed.height) { payload.height = parseFloat(el.style.height) || (el.offsetHeight / zoom); hasChange = true; }
  if (all || changed.rotation) { payload.rotation = parseFloat(el.dataset.rotation || "0"); hasChange = true; }
  if (typeof text === "string") payload.text = text;
  if (window.GBSlidesFormattedRangeUi &&
      typeof window.GBSlidesFormattedRangeUi.attachPayload === "function") {
    window.GBSlidesFormattedRangeUi.attachPayload(payload, el, text);
  }
  if (typeof text === "string" && !payload.text_run) el._gbTextRun = null;
  if (!hasChange) return Promise.resolve();
  var self = this;
  var restore = function () {
    if (!previous) return;
    if (previous.left !== undefined) el.style.left = previous.left;
    if (previous.top !== undefined) el.style.top = previous.top;
    if (previous.width !== undefined) el.style.width = previous.width;
    if (previous.height !== undefined) el.style.height = previous.height;
    if (previous.rotation !== undefined) {
      el.dataset.rotation = previous.rotation;
      if (self && typeof self.updateRotationInput === "function") self.updateRotationInput(el);
    }
    if (previous.transform !== undefined) el.style.transform = previous.transform;
    if (self && self.syncHandles) self.syncHandles(el);
  };
  var handledConflict = false;
  var deckId = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
  var request = fetch("/api/slides/element/update", {
    method: "POST",
    headers: slidesCanvasWriteHeaders(),
    body: JSON.stringify(payload)
  }).then(function (response) {
    if (response.status === 403 || response.status === 401) {
      // #4186 — a permission downgrade or revocation must never discard the
      // user's local draft or replace the open deck with a silent reload. Keep
      // the local edit recoverable, mark the deck unsaved so close/copy paths
      // see it, and report the honest refusal; the server original stays intact.
      if (window.GBSlidesClose && typeof window.GBSlidesClose.markDirty === "function") {
        window.GBSlidesClose.markDirty();
      }
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          siT("slides-readonly-title", "Read-only"),
          siT("slides-edit-denied", "This share does not allow editing."),
          "error"
        );
      }
      return { denied: true, status: response.status };
    }
    var bodyPromise = typeof response.json === "function"
      ? response.json().catch(function () { return null; })
      : Promise.resolve(null);
    return bodyPromise.then(function (body) {
      var conflict = null;
      if (body) {
        if (window.GBSlidesConflict && typeof window.GBSlidesConflict.fromBody === "function") {
          conflict = window.GBSlidesConflict.fromBody(body);
        }
        if (!conflict && !response.ok &&
            (body.code === "source_version_conflict" ||
             body.code === "source_changed_conflict")) {
          conflict = body.conflict || body;
        }
      }
      if (conflict) {
        // #4186 — keep the local canvas edit (do not restore it) until the
        // user resolves the Drive conflict. The server rejected the write, so
        // the save state must stay not saved.
        handledConflict = true;
        var context = {
          origin: "element",
          deckId: deckId,
          body: body,
          slideIndex: parseInt(slide, 10) || 0,
          elementId: el.dataset.id,
          payload: payload
        };
        if (window.GBSlidesConflict && typeof window.GBSlidesConflict.noteMutation === "function") {
          window.GBSlidesConflict.noteMutation(conflict, context);
        } else if (window.GBSlidesConflict && typeof window.GBSlidesConflict.show === "function") {
          window.GBSlidesConflict.show(conflict, context);
          if (window.GBSlidesClose && typeof window.GBSlidesClose.markDirty === "function") {
            window.GBSlidesClose.markDirty();
          }
        }
        return { conflict: true, body: body };
      }
      if (!response.ok) throw new Error("HTTP " + response.status);
      if (body && window.GBSlidesFormattedRangeUi &&
          typeof window.GBSlidesFormattedRangeUi.rememberRevision === "function") {
        window.GBSlidesFormattedRangeUi.rememberRevision(body);
      }
      return body;
    });
  }).catch(function (err) {
    if (handledConflict) return { conflict: true };
    console.error("[gb-slides] Failed to persist element update:", err);
    restore();
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(
        siT("slides-save-failed-title", "Not saved"),
        siT("slides-shared-save-failed", "Could not save element changes — try again."),
        "error"
      );
    }
  });  if (window.recordSlidesEdit) window.recordSlidesEdit();
  if (window.recordSlidesSnapshot) window.recordSlidesSnapshot();
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("slide_update", { data: { content: JSON.stringify(payload) }, slide_index: parseInt(slide, 10) || 0, element_id: el.dataset.id });
  }
  return request;
};

SlideCanvas.persistSlide = function () {
  var canvas = this.activeCanvas ? this.activeCanvas() : this.canvas;
  if (!canvas) return;
  var slide = canvas.dataset.slideId;
  var elements = $$(".sl-element", canvas).map(function (el) { return el.dataset.id; });
  fetch("/api/slides/element/add", {
    method: "POST",
    headers: slidesCanvasWriteHeaders(),
    body: JSON.stringify({ presentation_id: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "", slide_id: slide, elements: elements })
  }).catch(function (err) {
    console.error("[gb-slides] Failed to persist slide elements:", err);
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show("Slides", "Could not save slide changes", "error");
    }
  });
};

SlideCanvas.bindRotationInput = function () {
  var inp = document.getElementById("rotationInput");
  var rst = document.getElementById("resetRotationBtn");
  var self = this;
  if (inp && !inp.dataset.gbRotBound) {
    inp.dataset.gbRotBound = "1";
    var rotationState = function (el) {
      var r = parseFloat(el.dataset.rotation) || 0;
      return {
        rotation: String(r),
        transform: el.style.transform || ("rotate(" + r + "deg)")
      };
    };
    inp.addEventListener("input", function () {
      var el = self.elementById(self.selectedId);
      if (!el) return;
      if (!el._gbRotationPrevious) el._gbRotationPrevious = rotationState(el);
      var v = parseFloat(inp.value) || 0;
      el.dataset.rotation = v;
      el.style.transform = "rotate(" + v + "deg)";
      if (self.syncHandles) self.syncHandles(el);
    });
    inp.addEventListener("change", function () {
      var el = self.elementById(self.selectedId);
      if (!el) return;
      var previous = el._gbRotationPrevious || rotationState(el);
      delete el._gbRotationPrevious;
      var v = parseFloat(inp.value) || 0;
      el.dataset.rotation = v;
      el.style.transform = "rotate(" + v + "deg)";
      if (self.syncHandles) self.syncHandles(el);
      if (String(previous.rotation) !== String(v)) {
        self.persistElement(el, null, { rotation: true }, previous);
      }
    });
  }
  if (rst && !rst.dataset.gbRotBound) {
    rst.dataset.gbRotBound = "1";
    rst.addEventListener("click", function () {
      var el = self.elementById(self.selectedId);
      if (!el) return;
      var old = parseFloat(el.dataset.rotation) || 0;
      var previous = {
        rotation: String(old),
        transform: el.style.transform || ("rotate(" + old + "deg)")
      };
      el.dataset.rotation = 0;
      el.style.transform = "rotate(0deg)";
      if (inp) inp.value = 0;
      if (self.syncHandles) self.syncHandles(el);
      self.persistElement(el, null, { rotation: true }, previous);
    });
  }
};

SlideCanvas.syncRotationInput = function (el) {
  var inp = document.getElementById("rotationInput");
  if (!inp) return;
  var r = parseFloat(el.dataset.rotation) || 0;
  inp.value = r;
};

SlideCanvas.updateRotationInput = function (el) {
  var inp = document.getElementById("rotationInput");
  if (!inp) return;
  var r = parseFloat(el.dataset.rotation) || 0;
  inp.value = r;
};
