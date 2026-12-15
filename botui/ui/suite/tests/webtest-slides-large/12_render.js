"use strict";

var h = require("./00_harness");
var s = require("./01_sources");

var test = h.test;
var assert = h.assert;

test("#2529: presentation view renders exactly one requested slide", function () {
  var src = s.rust("sidebars");
  assert(s.has(src, "pub fn render_presentation_view(pres: &Presentation, requested: usize)"),
    "view renderer takes a requested slide index");
  assert(s.has(src, "pres.slides.get(current)"), "only one slide is selected");
  assert(s.has(src, "current_slide.map_or_else(String::new, render_slide)"),
    "only the selected slide is rendered");
  assert(!s.has(src, "for (index, slide) in pres.slides.iter()"), "no all-slide loop in the view renderer");
});

test("#3711: the thumbnail fragment exposes stable keys for the windowed rail", function () {
  var src = s.rust("getBridge");
  assert(s.has(src, "fn thumbnails_html(pres: &Presentation)"), "thumbnail fragment builder exists");
  assert(s.has(src, "fn thumbnail_html(pres: &Presentation, index: usize, total: usize)"),
    "single preview builder exists");
  assert(s.has(src, "for index in 0..total"), "the initial render covers the requested deck");
  assert(s.has(src, "data-thumb-key="), "a stable slide key survives reorder");
  assert(s.has(src, "data-thumb-total="), "the rail carries its total for scroll extents");
  assert(s.has(src, ".get(\"index\")"), "an edit can request one preview");
});

test("#3711: the sorter grid is a bounded scroll host on the client", function () {
  var src = s.rust("panels");
  assert(s.has(src, "sl-sorter-grid"), "sorter grid carries the window hook");
  assert(s.has(src, "max-height:70vh;overflow:auto"), "sorter grid is the scroll host");
  var js = s.readModule("05_sorter.js");
  assert(s.has(js, "api.ensure(grid"), "sorter asks the shared window to mount");
  assert(s.has(js, "api.nodes(grid"), "sorter saves the full logical order");
});

test("#3711: an edit requests one preview instead of rebuilding the rail", function () {
  var src = s.readModule("04_events.js");
  assert(s.has(src, "window.refreshSlideView = function (slideIndex)"), "refresh entry point exists");
  assert(s.has(src, "\"&slide=\" + encodeURIComponent(index)"), "canvas request is slide-scoped");
  assert(s.has(src, "rail.refreshSlide(thumbs, target, deck)"), "the rail patches the touched slide");
  assert(s.has(src, "slide-thumbnails?id="), "full rail remains the structural fallback");
});

test("#3711: windowing keeps a bounded DOM and reconciles changed previews", function () {
  var core = s.readModule("91a_thumb_window.js");
  var dom = s.readModule("91d_thumb_window_dom.js");
  var bind = s.readModule("91e_thumb_window_bind.js");
  assert(s.has(core, "NS.visibleRange = function"), "shared range math exists");
  assert(s.has(core, "NS.OVERSCAN"), "overscan is explicit");
  assert(s.has(core, "NS.fingerprint = function"), "preview fingerprint exists");
  assert(s.has(dom, "NS.reconcile = function"), "keyed reconcile exists");
  assert(s.has(dom, "data-window-total"), "mount exposes the total for scroll extents");
  assert(s.has(dom, "sl-thumb-window-spacer"), "spacers keep scroll geometry");
  assert(s.has(bind, "NS.refreshSlide = function"), "single-preview refresh exists");
});
