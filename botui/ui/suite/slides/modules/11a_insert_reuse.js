"use strict";

// #3882 — a Reuse-from-deck load outlives the category that started it. Every
// reply is bound to the request object that asked for the deck: a reply for a
// closed or superseded load is dropped, and a failure is stored on the Reuse
// state instead of the status of whichever category happens to be active when
// the reply lands. Switching categories therefore never leaks another tab's
// progress or error.

SlidesInsertHub.resetReuse = function () {
  this.reuseItems = [];
  this.reuseRequest = null;
  this.reuseStatus = "idle";
  this.reuseError = "";
};

SlidesInsertHub.reuseUnavailable = function () {
  return siT("slides-insert-reuse-failed", "Deck unavailable: {error}", { error: this.reuseError });
};

SlidesInsertHub.emptyStatus = function () {
  if ((this.query || "").trim()) return siT("slides-insert-empty", "No matches. Try a different search.");
  if (this.category === "recent" || this.category === "favorites") {
    return siT("slides-insert-status-ready", "Choose an item to preview");
  }
  return siT("slides-insert-empty", "No matches. Try a different search.");
};

SlidesInsertHub.categoryStatus = function () {
  if (this.category !== "reuse") return siT("slides-insert-status-ready", "Choose an item to preview");
  if (this.reuseStatus === "loading") return siT("slides-insert-reuse-loading", "Loading deck…");
  if (this.reuseStatus === "error") return this.reuseUnavailable();
  if (this.reuseStatus === "empty") return siT("slides-insert-reuse-empty", "No reusable elements found.");
  return siT("slides-insert-status-ready", "Choose an item to preview");
};

SlidesInsertHub.ensureReuse = function () {
  if (this.reuseStatus !== "idle") return;
  var self = this;
  var request = {};
  this.reuseRequest = request;
  this.reuseStatus = "loading";
  this.reuseError = "";
  var pending;
  try {
    pending = SlidesInsertPlace.reuseItems();
  } catch (error) {
    this.finishReuse(request, { error: error });
    return;
  }
  pending.then(function (items) {
    self.finishReuse(request, { items: items });
  }, function (error) {
    self.finishReuse(request, { error: error });
  });
};

SlidesInsertHub.finishReuse = function (request, result) {
  if (this.reuseRequest !== request) return;
  this.reuseRequest = null;
  if (result.error) {
    this.reuseStatus = "error";
    this.reuseError = (result.error && result.error.message) || String(result.error || "");
  } else {
    this.reuseItems = result.items || [];
    this.reuseStatus = this.reuseItems.length ? "ready" : "empty";
    this.reuseError = "";
  }
  if (this.category === "reuse") {
    this.setStatus(this.categoryStatus());
    this.renderGrid();
  }
};

SlidesInsertHub.retryReuse = function () {
  if (this.reuseRequest) return;
  this.reuseStatus = "idle";
  this.reuseError = "";
  this.ensureReuse();
  this.setStatus(this.categoryStatus());
  this.renderGrid();
};

SlidesInsertHub.renderReuseState = function () {
  var self = this;
  if (this.reuseStatus === "loading") {
    this.grid.appendChild(this.el("p", "sl-insert-empty",
      siT("slides-insert-reuse-loading", "Loading deck…")));
    return;
  }
  if (this.reuseStatus !== "error") {
    this.grid.appendChild(this.el("p", "sl-insert-empty",
      siT("slides-insert-reuse-empty", "No reusable elements found.")));
    return;
  }
  var message = this.el("p", "sl-insert-empty", this.reuseUnavailable());
  var retry = this.el("button", "sl-insert-resolve sl-insert-retry",
    siT("slides-insert-reuse-retry", "Retry"));
  retry.type = "button";
  retry.setAttribute("aria-label", siT("slides-insert-reuse-retry", "Retry"));
  retry.addEventListener("click", function () { self.retryReuse(); });
  message.appendChild(retry);
  this.grid.appendChild(message);
};

// #4196 — "Apply layout to current slide" is deliberately separate from
// creating a new slide. The plan re-flows existing element boxes into the
// layout placeholders without deleting elements or rewriting their text; a
// slide with content first gets an explicit confirmation.
SlidesInsertHub.canvasElement = function () {
  if (window.SlideCanvas && typeof window.SlideCanvas.activeCanvas === "function") {
    var active = window.SlideCanvas.activeCanvas();
    if (active) return active;
  }
  return document.getElementById("slide-canvas");
};

SlidesInsertHub.canvasElements = function () {
  var canvas = this.canvasElement();
  if (!canvas || typeof canvas.querySelectorAll !== "function") return [];
  return Array.prototype.slice.call(canvas.querySelectorAll(".sl-element"));
};

SlidesInsertHub.applyLayoutToCurrent = function (item) {
  return this.requestApplyLayout(item || this.findItem(this.selectedId));
};

SlidesInsertHub.clearPendingApply = function (restoreFocus) {
  var pending = this.pendingApply;
  this.pendingApply = null;
  if (pending && pending.warning && pending.warning.remove) pending.warning.remove();
  if (restoreFocus && pending && pending.trigger && pending.trigger.focus) {
    try { pending.trigger.focus(); } catch (e) {   }
  }
  return !!pending;
};

SlidesInsertHub.requestApplyLayout = function (item) {
  if (!item || item.kind !== "layout") return;
  this.clearPendingApply(false);
  var elements = this.canvasElements();
  var self = this;
  var warning = this.el("div", "sl-insert-reflow-warning");
  warning.setAttribute("role", "alert");
  if (elements.length) {
    warning.setAttribute("data-existing", String(elements.length));
    warning.appendChild(this.el("p", "sl-insert-reflow-title",
      siT("slides-insert-reflow-title", "Reflow existing content?")));
    warning.appendChild(this.el("p", "sl-insert-reflow-text",
      siT("slides-insert-reflow-warning",
        "Applying this layout reflows the { $count } existing element(s) on this slide. Text is preserved; positions and sizes change.",
        { count: elements.length })));
  } else {
    warning.appendChild(this.el("p", "sl-insert-reflow-title",
      siT("slides-insert-apply-current-title", "Apply layout to current slide?")));
    warning.appendChild(this.el("p", "sl-insert-reflow-text",
      siT("slides-insert-reflow-empty", "The layout placeholders will be added to the current slide.")));
  }
  var actions = this.el("div", "sl-insert-warning-actions");
  var confirm = this.el("button", "sl-insert-apply-confirm",
    siT("slides-masters-apply-layout", "Apply layout"));
  confirm.type = "button";
  confirm.addEventListener("click", function (event) {
    if (event && event.stopPropagation) event.stopPropagation();
    self.confirmApplyLayout(item);
  });
  var cancel = this.el("button", "sl-insert-apply-cancel", siT("action-cancel", "Cancel"));
  cancel.type = "button";
  cancel.addEventListener("click", function (event) {
    if (event && event.stopPropagation) event.stopPropagation();
    self.clearPendingApply(true);
  });
  actions.appendChild(confirm);
  actions.appendChild(cancel);
  warning.appendChild(actions);
  this.options.appendChild(warning);
  this.pendingApply = { item: item, warning: warning, trigger: this.applyBtn || confirm };
  confirm.focus();
};

function siInsertLayoutSnapshot(node) {
  var snap = {};
  if (!node || !node.style) return snap;
  var left = parseFloat(node.style.left);
  var top = parseFloat(node.style.top);
  var width = parseFloat(node.style.width);
  var height = parseFloat(node.style.height);
  if (isFinite(left)) snap.x = left;
  if (isFinite(top)) snap.y = top;
  if (isFinite(width)) snap.width = width;
  if (isFinite(height)) snap.height = height;
  var style = {};
  var fontSize = parseFloat(node.style.fontSize);
  if (isFinite(fontSize)) style.font_size = fontSize;
  if (node.style.fontWeight) style.font_weight = node.style.fontWeight === "normal" ? "" : node.style.fontWeight;
  if (node.style.fontStyle) style.font_style = node.style.fontStyle === "normal" ? "" : node.style.fontStyle;
  if (node.style.textAlign) style.text_align = node.style.textAlign;
  if (node.style.color) style.color = node.style.color;
  if (Object.keys(style).length) snap.style = style;
  return snap;
}

SlidesInsertHub.confirmApplyLayout = function (item) {
  var self = this;
  item = item || (this.pendingApply && this.pendingApply.item);
  if (!item || item.kind !== "layout") return Promise.resolve(false);
  this.clearPendingApply(false);
  var canvas = this.canvasElement();
  var elements = this.canvasElements();
  var plan = siInsertLayoutPlan(item, elements);
  if (!plan.updates.length && !plan.adds.length) {
    this.setStatus(siT("slides-masters-status-applied", "Applied to {n} slide(s)", { n: 0 }));
    return Promise.resolve(true);
  }
  var deck = SlidesInsertPlace.deck();
  var slideIndex = SlidesInsertPlace.slide();
  var snapshots = {};
  plan.updates.forEach(function (update) {
    var node = canvas && canvas.querySelector
      ? canvas.querySelector('[data-id="' + String(update.elementId).replace(/"/g, '\\"') + '"]')
      : null;
    snapshots[update.elementId] = siInsertLayoutSnapshot(node);
  });
  if (this.insertBtn) this.insertBtn.disabled = true;
  if (this.applyBtn) this.applyBtn.disabled = true;
  this.setStatus(siT("slides-insert-inserting", "Inserting…"));
  var requests = plan.updates.map(function (update) {
    var payload = {
      presentation_id: deck,
      slide_index: slideIndex,
      element_id: update.elementId,
      x: update.x, y: update.y, width: update.width, height: update.height,
    };
    if (update.style) payload.style = update.style;
    return SlidesInsertPlace.post("/api/slides/element/update", payload);
  });
  var addedIds = [];
  plan.adds.forEach(function (role) {
    var elementId = SlidesInsertPlace.newId();
    addedIds.push(elementId);
    var payload = {
      presentation_id: deck,
      slide_index: slideIndex,
      slide_id: String(slideIndex),
      element_id: elementId,
      element_type: "text",
      x: role.x, y: role.y, width: role.w, height: role.h,
      rotation: 0, text: "",
    };
    if (role.fontSize) payload.font_size = role.fontSize;
    if (role.bold) payload.font_weight = "bold";
    if (role.align) payload.text_align = role.align;
    requests.push(SlidesInsertPlace.post("/api/slides/element/add", payload));
  });
  return Promise.all(requests).then(function () {
    if (canvas) {
      plan.updates.forEach(function (update) {
        var node = canvas.querySelector ? canvas.querySelector('[data-id="' + update.elementId + '"]') : null;
        if (!node || !node.style) return;
        node.style.left = update.x + "px";
        node.style.top = update.y + "px";
        node.style.width = update.width + "px";
        node.style.height = update.height + "px";
      });
    }
    if (typeof siInsertRecordUndo === "function") {
      siInsertRecordUndo({
        type: "layout",
        deck: deck,
        slideIndex: slideIndex,
        updates: plan.updates.map(function (update) {
          return { elementId: update.elementId, before: snapshots[update.elementId] || {} };
        }),
        added: addedIds,
      });
    }
    SlidesInsertPlace.refresh(slideIndex);
    self.close();
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(siT("slides-insert-title", "Insert"),
        siT("slides-masters-status-applied", "Applied to {n} slide(s)", { n: 1 }), "success");
    }
    return true;
  }, function (error) {
    if (self.insertBtn) self.insertBtn.disabled = false;
    if (self.applyBtn) self.applyBtn.disabled = false;
    self.setStatus(siT("slides-insert-status-failed", "Insert failed: {error}", { error: error.message }));
    return false;
  });
};

// #4196 — one-step undo for the insertion flow (starter slide or text box).
// It stays local to the insert lane so Escape and Ctrl/Cmd+Z never split one
// insertion into several history steps.
var siInsertUndoStack = [];
var siInsertTextTool = null;
var siInsertPendingFocus = null;

function siInsertClearUndo() {
  siInsertUndoStack.length = 0;
}

function siInsertRecordUndo(action) {
  if (!action) return;
  action.deck = action.deck || (typeof SlidesInsertPlace !== "undefined" && SlidesInsertPlace.deck
    ? SlidesInsertPlace.deck() : "");
  siInsertUndoStack.push(action);
  if (siInsertUndoStack.length > 20) siInsertUndoStack.shift();
  if (window.SlidesUndo && typeof window.SlidesUndo.recordInsert === "function") {
    try { window.SlidesUndo.recordInsert(action); } catch (e) {   }
  }
}

function siInsertCanUndo() {
  return siInsertUndoStack.length > 0;
}

function siInsertUndoLast() {
  if (!siInsertUndoStack.length) return Promise.resolve(false);
  var action = siInsertUndoStack[siInsertUndoStack.length - 1];
  var place = SlidesInsertPlace;
  var deck = action.deck || place.deck();
  if (action.deck && action.deck !== place.deck()) return Promise.resolve(false);
  siInsertUndoStack.pop();
  function keepAction() { siInsertUndoStack.push(action); }
  function findNode(elementId) {
    if (!elementId) return null;
    if (window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
      var found = window.SlideCanvas.elementById(elementId);
      if (found) return found;
    }
    var canvas = (SlidesInsertHub.canvasElement && SlidesInsertHub.canvasElement()) || document.getElementById("slide-canvas");
    if (!canvas || !canvas.querySelector) return null;
    return canvas.querySelector('[data-id="' + String(elementId).replace(/"/g, '\\"') + '"]');
  }
  if (action.type === "slide") {
    return place.post("/api/slides/slide/delete", {
      presentation_id: deck,
      slide_index: action.position,
    }).then(function () {
      if (window.SlidesAnchors && typeof window.SlidesAnchors.shift === "function") {
        window.SlidesAnchors.shift("deleteSpace", action.position);
      }
      place.refresh(Math.max(0, action.position - 1));
      return true;
    }, function (error) {
      keepAction();
      throw error;
    });
  }
  if (action.type === "element") {
    return place.post("/api/slides/element/delete", {
      presentation_id: deck,
      slide_index: action.slideIndex,
      element_id: action.elementId,
    }).then(function () {
      var node = findNode(action.elementId);
      if (node && node.remove) node.remove();
      place.refresh(action.slideIndex);
      return true;
    }, function (error) {
      keepAction();
      throw error;
    });
  }
  if (action.type === "layout") {
    var slideIndex = action.slideIndex;
    var jobs = [];
    (action.added || []).forEach(function (elementId) {
      jobs.push(place.post("/api/slides/element/delete", {
        presentation_id: deck,
        slide_index: slideIndex,
        element_id: elementId,
      }));
    });
    (action.updates || []).forEach(function (update) {
      var before = update.before || {};
      var payload = {
        presentation_id: deck,
        slide_index: slideIndex,
        element_id: update.elementId,
      };
      var hasChange = false;
      ["x", "y", "width", "height"].forEach(function (key) {
        if (isFinite(before[key])) { payload[key] = before[key]; hasChange = true; }
      });
      if (before.style && Object.keys(before.style).length) {
        payload.style = before.style;
        hasChange = true;
      }
      if (!hasChange) return;
      jobs.push(place.post("/api/slides/element/update", payload));
    });
    if (!jobs.length) {
      place.refresh(slideIndex);
      return Promise.resolve(true);
    }
    return Promise.all(jobs).then(function () {
      (action.added || []).forEach(function (elementId) {
        var node = findNode(elementId);
        if (node && node.remove) node.remove();
      });
      (action.updates || []).forEach(function (update) {
        var before = update.before || {};
        var node = findNode(update.elementId);
        if (!node || !node.style) return;
        if (isFinite(before.x)) node.style.left = before.x + "px";
        if (isFinite(before.y)) node.style.top = before.y + "px";
        if (isFinite(before.width)) node.style.width = before.width + "px";
        if (isFinite(before.height)) node.style.height = before.height + "px";
      });
      place.refresh(slideIndex);
      return true;
    }, function (error) {
      keepAction();
      throw error;
    });
  }
  return Promise.resolve(false);
}

function siInsertBindUndoKey() {
  if (typeof document === "undefined" || !document.addEventListener) return;
  document.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.shiftKey || event.altKey) return;
    if (String(event.key || "").toLowerCase() !== "z") return;
    var target = event.target;
    var tag = target && String(target.tagName || target.tag || "").toLowerCase();
    if (target && (target.isContentEditable || tag === "input" || tag === "textarea" || tag === "select" ||
      (target.closest && target.closest("input,textarea,[contenteditable=true]")))) return;
    if (!siInsertCanUndo()) return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopImmediatePropagation) event.stopImmediatePropagation();
    else if (event.stopPropagation) event.stopPropagation();
    siInsertUndoLast().catch(function () {   });
  }, true);
}

function siInsertStagePoint(event, canvas) {
  var scale = (window.SlideCanvas && window.SlideCanvas.scale) || 1;
  if (!(scale > 0)) scale = 1;
  var rect = canvas && canvas.getBoundingClientRect ? canvas.getBoundingClientRect() : { left: 0, top: 0 };
  return {
    x: Math.round(((event.clientX || 0) - (rect.left || 0)) / scale),
    y: Math.round(((event.clientY || 0) - (rect.top || 0)) / scale),
  };
}

function siInsertCleanupTextTool() {
  if (!siInsertTextTool) return;
  var tool = siInsertTextTool;
  siInsertTextTool = null;
  if (tool.canvas && tool.canvas.classList) tool.canvas.classList.remove("sl-insert-placing-text");
  if (tool.marquee && tool.marquee.remove) tool.marquee.remove();
  if (document.removeEventListener) {
    document.removeEventListener("pointerdown", tool.onDown, true);
    document.removeEventListener("pointermove", tool.onMove, true);
    document.removeEventListener("pointerup", tool.onUp, true);
    document.removeEventListener("pointercancel", tool.onCancel, true);
    document.removeEventListener("keydown", tool.onKey, true);
  }
}

function siInsertArmTextBox(item, options) {
  options = options || {};
  var canvas = (SlidesInsertHub.canvasElement && SlidesInsertHub.canvasElement()) || document.getElementById("slide-canvas");
  if (!canvas) return false;
  siInsertCleanupTextTool();
  var tool = {
    item: item, text: String(options.text == null ? "" : options.text),
    canvas: canvas, active: true, drag: null, marquee: null,
  };
  siInsertTextTool = tool;
  if (canvas.classList) canvas.classList.add("sl-insert-placing-text");
  tool.onKey = function (event) {
    if (siInsertTextTool !== tool) return;
    if (event.key !== "Escape") return;
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
    siInsertCleanupTextTool();
  };
  tool.onDown = function (event) {
    if (!siInsertTextTool || siInsertTextTool !== tool) return;
    if (!event.target || !event.target.closest) return;
    if (!event.target.closest("#slide-canvas") && !event.target.closest(".sl-canvas")) return;
    if (event.button !== undefined && event.button !== 0) return;
    var start = siInsertStagePoint(event, canvas);
    tool.drag = { start: start, last: start, moved: false };
    if (event.preventDefault) event.preventDefault();
    if (event.stopPropagation) event.stopPropagation();
  };
  tool.onMove = function (event) {
    if (!tool.drag) return;
    var point = siInsertStagePoint(event, canvas);
    tool.drag.last = point;
    if (Math.abs(point.x - tool.drag.start.x) > 3 || Math.abs(point.y - tool.drag.start.y) > 3) tool.drag.moved = true;
    if (!tool.marquee && canvas.appendChild) {
      tool.marquee = document.createElement("div");
      tool.marquee.className = "sl-insert-stage-marquee";
      canvas.appendChild(tool.marquee);
    }
    if (tool.marquee && tool.marquee.style) {
      var box = siInsertDragBox(tool.drag);
      tool.marquee.style.left = box.x + "px";
      tool.marquee.style.top = box.y + "px";
      tool.marquee.style.width = box.width + "px";
      tool.marquee.style.height = box.height + "px";
    }
  };
  tool.onUp = function (event) {
    if (!tool.drag) return;
    var drag = tool.drag;
    tool.drag = null;
    if (event) {
      var end = siInsertStagePoint(event, canvas);
      if (Math.abs(end.x - drag.start.x) > 3 || Math.abs(end.y - drag.start.y) > 3) {
        drag.moved = true;
        drag.last = end;
      }
    }
    var box = drag.moved ? siInsertDragBox(drag)
      : { x: drag.start.x, y: drag.start.y, width: 360, height: 90 };
    siInsertCleanupTextTool();
    var place = SlidesInsertPlace;
    place.place(tool.item, Object.assign({}, options, {
      text: tool.text, width: box.width, height: box.height,
    }), { x: box.x, y: box.y }).catch(function (error) {
      if (window.GBToasts && window.GBToasts.show) {
        window.GBToasts.show(siT("slides-insert-title", "Insert"), error.message, "error");
      }
    });
  };
  tool.onCancel = function () { siInsertCleanupTextTool(); };
  document.addEventListener("pointerdown", tool.onDown, true);
  document.addEventListener("pointermove", tool.onMove, true);
  document.addEventListener("pointerup", tool.onUp, true);
  document.addEventListener("pointercancel", tool.onCancel, true);
  document.addEventListener("keydown", tool.onKey, true);
  return true;
}

function siInsertDragBox(drag) {
  var x1 = Math.min(drag.start.x, drag.last.x);
  var y1 = Math.min(drag.start.y, drag.last.y);
  var width = Math.max(40, Math.abs(drag.last.x - drag.start.x));
  var height = Math.max(24, Math.abs(drag.last.y - drag.start.y));
  return { x: Math.max(0, x1), y: Math.max(0, y1), width: width, height: height };
}

// #4196 — insertion focus flow: after a starter slide or text box is placed,
// put the caret in the new text so the author can type immediately; Escape
// finishes the edit, and a refresh that arrives later (htmx swap) still gets
// the same pending focus target.
(function () {
  siInsertBindUndoKey();
  if (typeof document !== "undefined" && document.addEventListener) {
    document.addEventListener("htmx:afterSwap", function (event) {
      if (!siInsertPendingFocus) return;
      var detail = (event && event.detail) || {};
      var target = detail.target || (event && event.target);
      if (target && target.id !== "slides-content" && target.id !== "slide-canvas" &&
          !(target.closest && target.closest("#slides-content, #slide-canvas"))) return;
      siInsertApplyPendingFocus();
    });
  }
})();
