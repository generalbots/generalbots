"use strict";

var SlidesInsertHub = {
  dialog: null,
  opener: null,
  category: "recent",
  query: "",
  selectedId: null,
  reuseItems: [],
  optionCache: null,
  mediaGeneration: 0,
  mediaSourceChoice: "",
  pendingApply: null,
};
SlidesInsertHub.el = function (tag, className, text) {
  var node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined && text !== null) node.textContent = text;
  return node;
};
SlidesInsertHub.open = function (opener) {
  if (this.dialog) return;
  this.resetReuse();
  if (typeof SlidesInsertPlace !== "undefined" && SlidesInsertPlace && typeof SlidesInsertPlace.clearUndo === "function") SlidesInsertPlace.clearUndo();
  if (typeof siInsertPendingFocus !== "undefined") siInsertPendingFocus = null;
  if (opener && opener.closest) {
    var sheet = opener.closest("[popover]");
    if (sheet) {
      var toggle = sheet.id
        ? document.querySelector('[popovertarget="' + String(sheet.id).replace(/"/g, '\\"') + '"]')
        : null;
      this.opener = toggle || opener || document.activeElement;
      this._openingSheet = sheet;
    } else {
      this.opener = opener || document.activeElement;
      this._openingSheet = null;
    }
  } else {
    this.opener = opener || document.activeElement;
    this._openingSheet = null;
  }
  this.category = "recent";
  this.query = "";
  this.selectedId = null;
  this.optionCache = null;
  this.pendingApply = null;
  this.applyBtn = null;
  this._invalidStatus = false;
  this._dragPayload = null;
  this.shell = null;
  this.mediaGeneration += 1;
  this.mediaSourceChoice = "";
  this.dialog = this.build();
  var host = document.getElementById("slides-modal-container") || document.body;
  host.appendChild(this.dialog);
  if (this._openingSheet && typeof this._openingSheet.hidePopover === "function") {
    try { this._openingSheet.hidePopover(); } catch (e) {   }
  }
  this._openingSheet = null;
  this.renderCategories();
  this.renderGrid();
  this.search.focus();
  this.setStatus(siT("slides-insert-status-ready", "Choose an item to preview"));
};
SlidesInsertHub.close = function (skipRestore) {
  this.resetReuse();
  this.pendingApply = null;
  if (this.clearApplyAction) this.clearApplyAction();
  if (this.dialog) this.dialog.remove();
  this.dialog = null;
  if (!skipRestore && this.opener && this.opener.focus) {
    try { this.opener.focus(); } catch (e) {   }
  }
  this.opener = null;
  this.optionCache = null;
  this.applyBtn = null;
  this._invalidStatus = false;
  this._dragPayload = null;
  this._openingSheet = null;
  this.mediaGeneration += 1;
  this.mediaSourceChoice = "";
};
SlidesInsertHub.build = function () {
  var self = this;
  var backdrop = this.el("div", "sl-insert-backdrop");
  var dialog = this.el("div", "sl-insert-dialog");
  this.shell = dialog;
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-labelledby", "sl-insert-title");

  var header = this.el("div", "sl-insert-header");
  var title = this.el("h2", "sl-insert-title", siT("slides-insert-title", "Insert"));
  title.id = "sl-insert-title";
  this.search = this.el("input", "sl-insert-search");
  this.search.type = "search";
  this.search.setAttribute("aria-label", siT("slides-insert-search-label", "Search insertables"));
  this.search.setAttribute("placeholder", siT("slides-insert-search-placeholder", "Search layouts, media, shapes…"));
  var hint = this.el("span", "sl-insert-hint", siT("slides-insert-keyboard-hint", "Arrow keys to browse · Enter to select · Esc to close"));
  var close = this.el("button", "sl-insert-close", "×");
  close.type = "button";
  close.setAttribute("aria-label", siT("slides-insert-close", "Close"));
  close.addEventListener("click", function () { self.close(); });
  header.appendChild(title);
  header.appendChild(this.search);
  header.appendChild(hint);
  header.appendChild(close);

  var body = this.el("div", "sl-insert-body");
  this.cats = this.el("div", "sl-insert-cats");
  this.cats.setAttribute("role", "tablist");
  this.cats.setAttribute("aria-label", siT("slides-insert-categories", "Categories"));
  var main = this.el("div", "sl-insert-main");
  this.grid = this.el("div", "sl-insert-grid");
  this.grid.setAttribute("role", "listbox");
  this.grid.setAttribute("aria-label", siT("slides-insert-items", "Insertable items"));
  main.appendChild(this.grid);
  var side = this.el("div", "sl-insert-side");
  this.preview = this.el("div", "sl-insert-preview");
  this.options = this.el("div", "sl-insert-options");
  side.appendChild(this.preview);
  side.appendChild(this.options);
  body.appendChild(this.cats);
  body.appendChild(main);
  body.appendChild(side);

  var footer = this.el("div", "sl-insert-footer");
  this.footer = footer;
  this.status = this.el("p", "sl-insert-status");
  this.status.setAttribute("role", "status");
  this.status.setAttribute("aria-live", "polite");
  var cancel = this.el("button", "sl-insert-cancel", siT("slides-insert-cancel", "Cancel"));
  cancel.type = "button";
  cancel.addEventListener("click", function () { self.close(); });
  this.insertBtn = this.el("button", "sl-insert-insert", siT("slides-insert-insert", "Insert"));
  this.insertBtn.type = "button";
  this.insertBtn.disabled = true;
  this.insertBtn.addEventListener("click", function () { self.doInsert(); });
  footer.appendChild(this.status);
  footer.appendChild(cancel);
  footer.appendChild(this.insertBtn);

  dialog.appendChild(header);
  dialog.appendChild(body);
  dialog.appendChild(footer);
  backdrop.appendChild(dialog);

  this.search.addEventListener("input", function () {
    self.query = self.search.value || "";
    self.clearPendingApply();
    self.renderGrid();
  });
  this.search.addEventListener("keydown", function (event) {
    if (event.key === "ArrowDown" || event.key === "Enter") {
      var first = self.grid.querySelector(".sl-insert-card");
      if (first) { event.preventDefault(); first.focus(); }
    }
  });
  dialog.addEventListener("keydown", function (event) { self.onKeyDown(event); });
  backdrop.addEventListener("pointerdown", function (event) {
    if (event.target === backdrop) self.close();
  });
  self.bindCanvasDrop();
  return backdrop;
};

SlidesInsertHub.setStatus = function (message) {
  if (this.status) this.status.textContent = message;
};

SlidesInsertHub.cards = function () {
  return Array.prototype.slice.call(this.grid.querySelectorAll(".sl-insert-card"));
};

SlidesInsertHub.renderCategories = function () {
  var self = this;
  this.cats.textContent = "";
  SI_CATEGORIES.forEach(function (category) {
    var btn = self.el("button", "sl-insert-cat", siT(category.key, category.fallback));
    btn.type = "button";
    btn.setAttribute("role", "tab");
    btn.dataset.category = category.id;
    btn.setAttribute("aria-selected", category.id === self.category ? "true" : "false");
    btn.tabIndex = category.id === self.category ? 0 : -1;
    btn.addEventListener("click", function () { self.setCategory(category.id); });
    btn.addEventListener("keydown", function (event) {
      if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
      event.preventDefault();
      var at = SI_CATEGORIES.findIndex(function (c) { return c.id === category.id; });
      var next = SI_CATEGORIES[(at + (event.key === "ArrowRight" ? 1 : SI_CATEGORIES.length - 1)) % SI_CATEGORIES.length];
      var target = self.cats.querySelector('[data-category="' + next.id + '"]');
      if (target) { target.focus(); self.setCategory(next.id); }
    });
    self.cats.appendChild(btn);
  });
};

SlidesInsertHub.setCategory = function (id) {
  var changed = id !== this.category;
  this.category = id;
  this.clearPendingApply();
  Array.prototype.forEach.call(this.cats.children, function (btn) {
    var active = btn.dataset.category === id;
    btn.setAttribute("aria-selected", active ? "true" : "false");
    btn.tabIndex = active ? 0 : -1;
  });
  if (changed) {
    this.clearSelection();
    if (id === "reuse") this.ensureReuse();
    this.setStatus(this.categoryStatus());
  }
  this.renderGrid();
};

SlidesInsertHub.reuseMatches = function (query) {
  var needle = siNorm(query || "");
  return this.reuseItems.filter(function (item) {
    if (!needle) return true;
    var haystack = siNorm(siT(item.key, item.fallback) + " " + item.keywords + " " + item.labelSuffix);
    return haystack.indexOf(needle) >= 0;
  });
};

SlidesInsertHub.items = function () {
  var query = (this.query || "").trim();
  // #4196 — a real query searches every content category, not only the rail
  // tab (including Reuse) that was open when the author started typing.
  if (query) {
    var results = siSearchAll(query);
    if (this.reuseStatus === "ready" && this.reuseItems.length) {
      var reuse = this.reuseMatches(query);
      if (reuse.length) return reuse.concat(results);
    }
    return results;
  }
  if (this.category === "reuse") return this.reuseMatches("");
  var items = siItemsFor(this.category, "");
  if (this.category === "recent" && !items.length) return siStarterItems();
  return items;
};

SlidesInsertHub.addOnboarding = function (kind) {
  var self = this;
  var box = this.el("div", "sl-insert-onboarding sl-insert-" + kind + "-empty");
  var labelKey = kind === "favorites" ? "slides-insert-favorites" : "slides-insert-recent";
  var labelFallback = kind === "favorites" ? "Favourites" : "Recent";
  box.appendChild(this.el("p", "sl-insert-onboarding-title", siT(labelKey, labelFallback)));
  box.appendChild(this.el("p", "sl-insert-onboarding-desc",
    siT("gb-state-empty-title", "Nothing here yet") + " · " +
    siT("gb-state-empty-desc", "There is nothing to show here yet.")));
  var browse = this.el("button", "sl-insert-browse-all", siT("slides-insert-cat-layouts", "Layouts"));
  browse.type = "button";
  browse.dataset.target = "layouts";
  browse.addEventListener("click", function () {
    self.setCategory("layouts");
    var target = self.cats.querySelector('[data-category="layouts"]');
    if (target) target.focus();
  });
  box.appendChild(browse);
  this.grid.appendChild(box);
  return box;
};

SlidesInsertHub.renderGrid = function () {
  var self = this;
  this.grid.textContent = "";
  this.clearPendingApply();
  var query = (this.query || "").trim();
  if (!query && this.category === "reuse" && this.reuseStatus !== "ready") {
    this.renderReuseState();
    return;
  }
  var items = this.items();
  var onboarding = this.category === "recent" && !query && !siItemsFor("recent", "").length;
  var favoritesEmpty = this.category === "favorites" && !query && !siItemsFor("favorites", "").length;
  if (favoritesEmpty) {
    this.addOnboarding("favorites");
    this.reconcileSelection([]);
    return;
  }
  if (onboarding) {
    this.addOnboarding("recent");
    // Keep the description visible next to the starter cards, not as a
    // no-match error: the empty history is an onboarding state, not a search.
    this.grid.appendChild(this.el("p", "sl-insert-group-label", siT("label-new", "New")));
  }
  if (!items.length) {
    this.grid.appendChild(this.el("p", "sl-insert-empty", siT("slides-insert-empty", "No matches. Try a different search.")));
  }
  items.forEach(function (item) {
    var card = self.el("div", "sl-insert-card" + (item.kind === "layout" ? " sl-insert-card-layout" : "") +
      (onboarding ? " sl-insert-starter-card" : "") + (item.id === "text-body" ? " sl-insert-text-box" : ""));
    card.setAttribute("role", "option");
    card.setAttribute("aria-selected", "false");
    card.tabIndex = -1;
    card.dataset.itemId = item.id;
    card.dataset.kind = item.kind;
    card.draggable = true;
    if (onboarding) card.dataset.starter = "true";
    if (item.kind === "layout" && typeof self.layoutMiniature === "function") {
      card.appendChild(self.layoutMiniature(item, "sl-insert-card-layout"));
    } else {
      card.appendChild(self.previewGlyph(item, "sl-insert-card-glyph"));
    }
    var label = item.kind === "reuse"
      ? siT(item.key, item.fallback) + " · " + item.labelSuffix
      : siLabel(item);
    card.appendChild(self.el("span", "sl-insert-card-label", label));
    card.addEventListener("click", function () { self.select(item.id); });
    card.addEventListener("dblclick", function () { self.select(item.id); self.doInsert(); });
    card.addEventListener("dragstart", function (event) {
      event.dataTransfer.setData("application/x-slides-insert", item.id);
      // Browsers that strip custom MIME types still expose text/plain, and a
      // synthetic drop may not expose either; remember the payload so the
      // canvas drop handler can complete the insert.
      try { event.dataTransfer.setData("text/plain", "slides-insert:" + item.id); } catch (e) {   }
      event.dataTransfer.effectAllowed = "copy";
      self.rememberDrag({ kind: "insert", id: item.id });
    });
    card.addEventListener("keydown", function (event) { self.onCardKey(event, card); });
    self.grid.appendChild(card);
  });
  // #3881 — the grid is the source of truth: an item that left it loses its
  // selection, preview, fields and armed Insert in the same pass.
  this.reconcileSelection(items);
};

SlidesInsertHub.markSelected = function (id) {
  Array.prototype.forEach.call(this.grid.querySelectorAll(".sl-insert-card"), function (card) {
    var active = card.dataset.itemId === id;
    card.setAttribute("aria-selected", active ? "true" : "false");
    card.classList.toggle("selected", active);
  });
};

SlidesInsertHub.previewGlyph = function (item, className) {
  var box = this.el("div", className);
  var glyph = item.glyph || item.kind;
  if (SI_GLYPHS[glyph]) {
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("width", "22");
    svg.setAttribute("height", "22");
    svg.setAttribute("fill", "none");
    svg.setAttribute("stroke", "currentColor");
    svg.setAttribute("stroke-width", "1.8");
    var path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", SI_GLYPHS[glyph]);
    svg.appendChild(path);
    box.appendChild(svg);
    return box;
  }
  box.classList.add("sl-insert-glyph-" + String(glyph).replace(/[^a-z-]/gi, ""));
  box.textContent = glyph === "text" ? "T" : glyph === "heading" ? "H" : glyph === "equation" ? "ƒ" : "◆";
  return box;
};

SlidesInsertHub.renderPreview = function (item) {
  var self = this;
  this.preview.textContent = "";
  var frame = this.el("div", "sl-insert-preview-frame" + (item.kind === "layout" ? " sl-insert-preview-frame-layout" : ""));
  var stage = this.el("div", "sl-insert-preview-stage");
  if (item.kind === "image") {
    var src = this.stagedSrc(item);
    if (src && this.validMediaUrl(src, "image")) {
      var img = this.el("img", "sl-insert-preview-image");
      img.src = src;
      img.alt = "";
      stage.appendChild(img);
    } else {
      stage.appendChild(this.previewGlyph(item, "sl-insert-preview-icon"));
    }
  } else if (item.kind === "video") {
    var videoSrc = this.stagedSrc(item);
    if (videoSrc && this.supportedVideo(videoSrc) && this.validMediaUrl(videoSrc, "video")) {
      var video = this.el("video", "sl-insert-preview-video");
      video.src = videoSrc;
      video.controls = true;
      video.muted = true;
      video.preload = "metadata";
      video.setAttribute("playsinline", "playsinline");
      stage.appendChild(video);
    } else {
      stage.appendChild(this.previewGlyph(item, "sl-insert-preview-icon"));
      if (videoSrc && (!this.supportedVideo(videoSrc) || !this.validMediaUrl(videoSrc, "video"))) {
        stage.appendChild(this.el("span", "sl-insert-preview-caption",
          this.validMediaUrl(videoSrc, "video")
            ? siT("slides-insert-video-unsupported", "This link is not a supported video. Use MP4, WebM or MOV.")
            : siT("slides-insert-video-url-invalid", "Enter a valid video URL (http:// or https://).")));
      }
    }
  } else if (item.kind === "layout") {
    var mini = this.layoutMiniature(item, "sl-insert-preview-layout", {
      detailed: true,
      interactive: true,
      sample: this.layoutSample(item),
      legacy: "sl-insert-mini-a sl-insert-mini-b sl-insert-mini-c",
    });
    if (mini.className.indexOf("sl-insert-mini-layout") < 0) mini.className += " sl-insert-mini-layout";
    stage.appendChild(mini);
  } else if (item.kind === "table") {
    var table = this.el("div", "sl-insert-mini-table");
    for (var i = 0; i < 3; i++) {
      for (var j = 0; j < 3; j++) table.appendChild(this.el("span", "sl-insert-mini-cell"));
    }
    stage.appendChild(table);
  } else if (item.kind === "chart") {
    var bars = this.el("div", "sl-insert-mini-chart");
    [40, 70, 55, 85].forEach(function (h) {
      var bar = self.el("span", "sl-insert-mini-bar");
      bar.style.height = h + "%";
      bars.appendChild(bar);
    });
    stage.appendChild(bars);
  } else {
    stage.appendChild(this.previewGlyph(item, "sl-insert-preview-icon"));
    var sample = item.kind === "equation" ? siT(item.formulaKey, item.formula)
      : item.kind === "field" ? this.fieldPreview(item)
      : siLabel(item);
    stage.appendChild(this.el("span", "sl-insert-preview-caption", sample));
  }
  frame.appendChild(stage);
  this.preview.appendChild(frame);
  if (item.kind === "text") {
    var placeStage = this.el("button", "sl-insert-place-stage", siT("action-add", "Add to slide"));
    placeStage.type = "button";
    placeStage.setAttribute("aria-label", siT("action-add", "Add to slide"));
    placeStage.addEventListener("click", function () { self.placeTextOnStage(item); });
    this.preview.appendChild(placeStage);
  }
};
// #4196 — insertion focus flow: put the caret in the new title/body/text box
// so the author can type immediately; Escape ends the edit, and a refresh that
// arrives after the request (htmx swap) applies the same pending focus.
function siInsertFocusCaret(role, elementId, slideIndex) {
  var canvas = (SlidesInsertHub.canvasElement && SlidesInsertHub.canvasElement()) || document.getElementById("slide-canvas");
  if (!canvas) return false;
  if (slideIndex !== undefined && slideIndex !== null && canvas.dataset) {
    var live = parseInt(canvas.dataset.slideId, 10);
    if (isFinite(live) && live !== Number(slideIndex)) return false;
  }
  var target = null;
  if (elementId && window.SlideCanvas && typeof window.SlideCanvas.elementById === "function") {
    target = window.SlideCanvas.elementById(elementId);
  }
  if (!target && elementId && canvas.querySelector) {
    target = canvas.querySelector('[data-id="' + String(elementId).replace(/"/g, '\\"') + '"]');
  }
  if (!target && canvas.querySelectorAll) {
    var list = Array.prototype.slice.call(canvas.querySelectorAll(".sl-element"));
    var texts = list.filter(function (node) {
      var type = (node.dataset && node.dataset.type) || (node.getAttribute && node.getAttribute("data-type")) || "";
      type = String(type).toLowerCase();
      return type === "text" || type === "title";
    });
    if (role === "body") target = texts[1] || texts[0] || null;
    else if (role === "text") target = texts[texts.length - 1] || texts[0] || null;
    else target = texts[0] || null;
  }
  if (!target) return false;
  var editable = target.querySelector ? (target.querySelector("p,h1,h2,h3") || target) : target;
  if (editable.__gbSlidesFocusEscape && editable.removeEventListener) {
    try { editable.removeEventListener("keydown", editable.__gbSlidesFocusEscape); } catch (e) {   }
  }
  try {
    editable.contentEditable = "true";
    editable.focus();
    if (editable.isContentEditable && document.createRange && window.getSelection) {
      var range = document.createRange();
      range.selectNodeContents(editable);
      range.collapse(false);
      var selection = window.getSelection();
      if (selection) {
        selection.removeAllRanges();
        selection.addRange(range);
      }
    } else if (typeof editable.setSelectionRange === "function") {
      var textLength = String(editable.value || "").length;
      editable.setSelectionRange(textLength, textLength);
    }
  } catch (e) {   }
  if (editable.addEventListener) {
    var onEscape = function onEscape(event) {
      if (editable.__gbSlidesFocusEscape !== onEscape) return;
      if (event.key !== "Escape") return;
      if (event.preventDefault) event.preventDefault();
      if (event.stopPropagation) event.stopPropagation();
      editable.contentEditable = "false";
      if (editable.blur) editable.blur();
      editable.__gbSlidesFocusEscape = null;
      if (editable.removeEventListener) {
        try { editable.removeEventListener("keydown", onEscape); } catch (e) {   }
      }
      if (window.SlideCanvas && typeof window.SlideCanvas.persistElement === "function") {
        window.SlideCanvas.persistElement(target, editable.textContent || "");
      }
    };
    editable.__gbSlidesFocusEscape = onEscape;
    editable.addEventListener("keydown", onEscape);
  }
  return true;
}

function siInsertFocusAfterRefresh(slideIndex, role, elementId) {
  var focusRole = role || "title";
  siInsertPendingFocus = { slideIndex: slideIndex, role: focusRole, elementId: elementId || "" };
  var canvas = (SlidesInsertHub.canvasElement && SlidesInsertHub.canvasElement()) || document.getElementById("slide-canvas");
  var current = canvas && canvas.dataset ? parseInt(canvas.dataset.slideId, 10) : NaN;
  if (canvas && (isNaN(current) || current === Number(slideIndex))) {
    return siInsertFocusCaret(focusRole, elementId, slideIndex);
  }
  return false;
}

function siInsertApplyPendingFocus() {
  if (!siInsertPendingFocus) return false;
  var pending = siInsertPendingFocus;
  var canvas = (SlidesInsertHub.canvasElement && SlidesInsertHub.canvasElement()) || document.getElementById("slide-canvas");
  var current = canvas && canvas.dataset ? parseInt(canvas.dataset.slideId, 10) : NaN;
  if (canvas && isFinite(current) && typeof pending.slideIndex === "number" &&
      current !== pending.slideIndex) return false;
  siInsertPendingFocus = null;
  return siInsertFocusCaret(pending.role, pending.elementId, pending.slideIndex);
}
