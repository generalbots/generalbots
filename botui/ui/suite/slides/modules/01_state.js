"use strict";

var SIDEBAR_TAB_KEY = "slides_sidebar_tab";
var SLIDE_W = 960;
var SLIDE_H = 540;
var SCALE_MIN = 0.25;
var SCALE_MAX = 2.0;
var H_SZ = 8;
var ROT_H_SZ = 10;
var ROT_OFF = 28;
var DRAG_THRESHOLD = 3;

function $(s, r) { return (r || document).querySelector(s); }
function $$(s, r) { return Array.from((r || document).querySelectorAll(s)); }

var HANDLE_POSITIONS = [
  {pos:"nw",cursor:"nwse-resize",cx:0,cy:0},
  {pos:"n", cursor:"ns-resize",   cx:0.5,cy:0},
  {pos:"ne",cursor:"nesw-resize", cx:1,cy:0},
  {pos:"e", cursor:"ew-resize",   cx:1,cy:0.5},
  {pos:"se",cursor:"nwse-resize", cx:1,cy:1},
  {pos:"s", cursor:"ns-resize",   cx:0.5,cy:1},
  {pos:"sw",cursor:"nesw-resize", cx:0,cy:1},
  {pos:"w", cursor:"ew-resize",   cx:0,cy:0.5}
];

var SlideCanvas = {
  scale: 1.0,
  selectedId: null,
  canvas: null,
  elements: [],

  attach: function (host) {
    if (!host) return;
    var c = host.querySelector(".sl-canvas");
    if (!c) return;
    this.canvas = c;
    this.selectedId = null;
    var rg = document.getElementById("rotation-group");
    if (rg) rg.style.display = "none";
    this.elements = $$(".sl-element", c);
    this.pageWidth = parseFloat(c.dataset.pageWidth) || SLIDE_W;
    this.pageHeight = parseFloat(c.dataset.pageHeight) || SLIDE_H;
    SLIDE_W = this.pageWidth;
    SLIDE_H = this.pageHeight;
    var self = this;
    this.elements.forEach(function (el) { self.bindElement(el); });
    this.bindGlobalKeys();
    this.bindDeleteButton();
    this.bindCanvasScroll(host);
    this.bindQuickShapes();
    this.bindRotationInput();
    this.bindCanvasClick();
    if (window.GBSlidesZoom && typeof window.GBSlidesZoom.bind === "function") {
      window.GBSlidesZoom.bind(c);
    }
  },

  /* #4190 — resolve editing commands against the active/focused Slides
   * window and its live editable canvas, never a thumbnail, sorter or
   * presenter clone carrying the same data-id. */
  activeScope: function () {
    var focused = document.querySelector(".window-element-glass.window-focused, .window-element.window-focused");
    if (focused && focused.querySelector("#slide-canvas")) return focused;
    var scope = document.querySelector('[id^="window-body-slides"]');
    if (scope && scope.querySelector("#slide-canvas")) return scope;
    return document;
  },

  activeCanvas: function () {
    if (this.canvas && this.canvas.isConnected !== false &&
        (!document.contains || document.contains(this.canvas))) {
      var focused = document.querySelector(".window-element-glass.window-focused, .window-element.window-focused");
      if (!focused || focused.contains(this.canvas)) return this.canvas;
    }
    var scope = this.activeScope();
    return scope.querySelector ? scope.querySelector("#slide-canvas") : null;
  },

  elementById: function (id) {
    if (!id) return null;
    var canvas = this.activeCanvas();
    if (!canvas || !canvas.querySelectorAll) return null;
    var list = canvas.querySelectorAll(".sl-element");
    for (var i = 0; i < list.length; i += 1) {
      if (list[i].classList && list[i].classList.contains &&
          list[i].classList.contains("sl-preview-element")) continue;
      if ((" " + (list[i].className || "") + " ").indexOf(" sl-preview-element ") >= 0) continue;
      if (list[i].dataset && list[i].dataset.id === id) return list[i];
      if (list[i].getAttribute && list[i].getAttribute("data-id") === id) return list[i];
    }
    return null;
  },

  bindDeleteButton: function () {
    var scope = this.activeScope ? this.activeScope() : document;
    var button = scope && scope.querySelector ? scope.querySelector("#slDeleteBtn") : null;
    if (!button) return;
    if (!button.__slidesDeleteBound) {
      button.__slidesDeleteBound = true;
      button.addEventListener("click", function (event) {
        event.preventDefault();
        if ((this.activeScope ? this.activeScope() : document) !== scope) return;
        var selected = this.selectedId && this.elementById(this.selectedId);
        if (selected) this.deleteElement(selected);
      }.bind(this));
    }
    this.syncDeleteButton();
  },

  syncDeleteButton: function () {
    var scope = this.activeScope ? this.activeScope() : document;
    var button = scope && scope.querySelector ? scope.querySelector("#slDeleteBtn") : null;
    if (!button) return;
    button.disabled = !(this.selectedId && this.elementById(this.selectedId));
  }
};
