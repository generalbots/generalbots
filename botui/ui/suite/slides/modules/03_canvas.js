"use strict";
/* slides canvas — selection, drag, insert, persistence, keyboard, scroll, rotation input */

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
  $$(".sl-element", this.canvas).forEach(function (el) {
    el.style.outline = "none";
    self.removeHandles(el);
  });
  var rg = document.getElementById("rotation-group");
  if (rg) rg.style.display = "none";
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("cursor", {
      slide_index: parseInt((this.canvas && this.canvas.dataset.slideId) || "0", 10) || 0,
      element_id: null
    });
  }
};

SlideCanvas.selectElement = function (el) {
  var self = this;
  this.selectedId = el.dataset.id;
  $$(".sl-element", this.canvas).forEach(function (x) {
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
};

SlideCanvas.bindElement = function (el) {
  var self = this;
  el.addEventListener("pointerdown", function (e) {
    if (e.target.closest(".sl-handle") || e.target.closest(".sl-rotator")) return;
    self.selectElement(el);
    var rect = el.getBoundingClientRect();
    var cRect = self.canvas.getBoundingClientRect();
    // #2515 — the fitted phone canvas is zoomed; client rects are in screen
    // pixels while `style.left/top` are canvas pixels. Divide once here so a
    // one-finger drag keeps the element under the finger at any zoom.
    var z = self.scale || 1;
    var start = {
      x: e.clientX,
      y: e.clientY,
      left: (rect.left - cRect.left) / z,
      top: (rect.top - cRect.top) / z
    };
    var onMove = function (ev) {
      var dx = (ev.clientX - start.x) / self.scale;
      var dy = (ev.clientY - start.y) / self.scale;
      el.style.left = (start.left + dx) + "px";
      el.style.top = (start.top + dy) + "px";
    };
    var onUp = function () {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      self.persistElement(el);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    e.stopPropagation();
  });
  el.addEventListener("dblclick", function (e) {
    if (el.dataset.type === "text" || el.dataset.type === "title") {
      var t = el.querySelector("p, h1, h2, h3");
      if (!t) t = el;
      t.contentEditable = "true";
      t.focus();
      var slideIdx = parseInt((self.canvas && self.canvas.dataset.slideId) || "0", 10) || 0;
      t.addEventListener("input", function () {
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.send("typing_start", { slide_index: slideIdx, element_id: el.dataset.id });
        }
      });
      t.addEventListener("blur", function () {
        if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
          window.GBCollab.send("typing_stop", {});
        }
        t.contentEditable = "false";
        self.persistElement(el, t.textContent || "");
      }, { once: true });
    }
    e.stopPropagation();
  });
};

SlideCanvas.deleteElement = function (el) {
  if (!el) return;
  var slide = this.canvas ? this.canvas.dataset.slideId : "0";
  var deck = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
  var elementId = el.dataset.id;
  var slideIndex = parseInt(slide, 10) || 0;
  if (window.SlidesUndo && typeof window.SlidesUndo.recordDelete === "function" && !(window.SlidesUndo.isApplying && window.SlidesUndo.isApplying())) {
    window.SlidesUndo.recordDelete(elementId, el, slideIndex);
  }
  el.remove();
  this.selectedId = null;
  var rg = document.getElementById("rotation-group");
  if (rg) rg.style.display = "none";
  // The old handler only removed the node client-side and re-posted the
  // element list, so a refresh brought the element back.
  fetch("/api/slides/element/delete", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      presentation_id: deck,
      slide_index: slideIndex,
      element_id: elementId
    })
  }).catch(function (err) {
    console.error("[gb-slides] Failed to delete element:", err);
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show("Slides", "Could not save element deletion", "error");
    }
  });
  if (window.recordSlidesEdit) window.recordSlidesEdit();
  if (window.recordSlidesSnapshot) window.recordSlidesSnapshot();
};

SlideCanvas.bindGlobalKeys = function () {
  var self = this;
  if (SlideCanvas._globalKeysBound) return;
  SlideCanvas._globalKeysBound = true;
  document.addEventListener("keydown", function (e) {
    if (e.target.isContentEditable) return;
    if (e.target.closest && e.target.closest("input,textarea,select,[contenteditable=true]")) return;
    if (!self.selectedId) return;
    var el = document.querySelector('[data-id="' + self.selectedId + '"]');
    if (!el) return;
    var step = e.shiftKey ? 10 : 1;
    var x = parseInt(el.style.left, 10) || 0;
    var y = parseInt(el.style.top, 10) || 0;
    if (e.key === "ArrowLeft") { x -= step; e.preventDefault(); }
    else if (e.key === "ArrowRight") { x += step; e.preventDefault(); }
    else if (e.key === "ArrowUp") { y -= step; e.preventDefault(); }
    else if (e.key === "ArrowDown") { y += step; e.preventDefault(); }
    else if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      self.deleteElement(el);
      return;
    } else { return; }
    el.style.left = x + "px";
    el.style.top = y + "px";
    self.persistElement(el);
  });
};

SlideCanvas.bindCanvasScroll = function (host) {
  var c = host.querySelector(".sl-canvas-scroll");
  if (!c) return;
  if (c.dataset.gbScrollBound) return;
  c.dataset.gbScrollBound = "1";
  var self = this;
  c.addEventListener("wheel", function (e) {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      var newScale = Math.max(SCALE_MIN, Math.min(SCALE_MAX, self.scale * (e.deltaY < 0 ? 1.1 : 0.9)));
      self.scale = newScale;
      var cv = c.querySelector(".sl-canvas");
      if (cv) {
        cv.style.width = (SLIDE_W * newScale) + "px";
        cv.style.height = (SLIDE_H * newScale) + "px";
        $$(".sl-element", cv).forEach(function (el) {
          el.style.transformOrigin = "0 0";
          el.style.transform = "scale(" + newScale + ")";
        });
      }
    }
  }, { passive: false });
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
    headers: { "Content-Type": "application/json" },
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

SlideCanvas.persistElement = function (el, text) {
  var slide = this.canvas ? this.canvas.dataset.slideId : null;
  if (!slide) return;
  var payload = {
    presentation_id: (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "",
    slide_id: slide,
    element_id: el.dataset.id,
    x: parseInt(el.style.left, 10) || 0,
    y: parseInt(el.style.top, 10) || 0,
    width: el.offsetWidth,
    height: el.offsetHeight,
    rotation: parseFloat(el.dataset.rotation || "0")
  };
  // Inline text edits must reach the server; geometry-only updates used to
  // overwrite nothing and the typed text vanished on reload.
  if (typeof text === "string") payload.text = text;
  fetch("/api/slides/element/update", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload)
  }).then(function (response) {
    // #3059 — a commenter/viewer grant is refused server-side (403). Leaving
    // the refused text on screen convinced the user the edit was saved, so
    // say it and discard the local change by reloading the server copy.
    if (response.status === 403 || response.status === 401) {
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(
          siT("slides-readonly-title", "Read-only"),
          siT("slides-edit-denied", "This share does not allow editing."),
          "error"
        );
      }
      var deckId = (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
      if (deckId && typeof window.loadDeckById === "function") window.loadDeckById(deckId);
      return;
    }
    if (!response.ok) throw new Error("HTTP " + response.status);
  }).catch(function (err) {
    console.error("[gb-slides] Failed to persist element update:", err);
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(
        siT("slides-readonly-title", "Read-only"),
        siT("slides-shared-save-failed", "Could not save element changes"),
        "error"
      );
    }
  });
  if (window.recordSlidesEdit) window.recordSlidesEdit();
  if (window.recordSlidesSnapshot) window.recordSlidesSnapshot();
  if (window.GBCollab && window.GBCollab.isConnected && window.GBCollab.isConnected()) {
    window.GBCollab.send("slide_update", { data: { content: JSON.stringify(payload) }, slide_index: parseInt(slide, 10) || 0, element_id: el.dataset.id });
  }
};

SlideCanvas.persistSlide = function () {
  if (!this.canvas) return;
  var slide = this.canvas.dataset.slideId;
  var elements = $$(".sl-element", this.canvas).map(function (el) { return el.dataset.id; });
  fetch("/api/slides/element/add", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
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
    inp.addEventListener("input", function () {
      var el = document.querySelector('[data-id="' + self.selectedId + '"]');
      if (!el) return;
      var v = parseFloat(inp.value) || 0;
      el.dataset.rotation = v;
      el.style.transform = "rotate(" + v + "deg)";
      self.persistElement(el);
    });
  }
  if (rst && !rst.dataset.gbRotBound) {
    rst.dataset.gbRotBound = "1";
    rst.addEventListener("click", function () {
      var el = document.querySelector('[data-id="' + self.selectedId + '"]');
      if (!el) return;
      el.dataset.rotation = 0;
      el.style.transform = "rotate(0deg)";
      if (inp) inp.value = 0;
      self.persistElement(el);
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
