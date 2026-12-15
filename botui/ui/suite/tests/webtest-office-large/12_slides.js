"use strict";

var H = require("./00_harness");
var M = require("./01_matrix");

var INIT = "botui/ui/suite/slides/modules/99_init.js";
var GUARD = "botui/ui/suite/slides/modules/98_open_guard.js";

function anchor(rel, pattern) { return H.findLine(rel, pattern); }

H.matrixCell("Slides", "windowed_reads", "GAP", function () {
  H.assert(anchor(INIT, "fetch\\('/api/slides/").line > 0);
  H.assert(anchor(GUARD, "presentation-view").line > 0);
  H.equal(M.scanAppJs(H, "Slides", M.PATTERNS.serverWindow), 0,
    "no windowed/range deck read in slides JS");
}, anchor(INIT, "fetch\\('/api/slides/"),
  "GET /api/slides/<id> plus presentation-view loads the whole deck; no windowed read");

H.matrixCell("Slides", "progress_cancel", "GAP", function () {
  H.equal(M.scanAppJs(H, "Slides", M.PATTERNS.progressCancel), 0,
    "no AbortController/progress-bar/cancel affordance in slides JS");
  H.assert(anchor(INIT, "Opening deck").line > 0);
}, anchor(INIT, "Opening deck"),
  "setStatus('Opening deck...') is a one-shot label; no progress meter or cancel action for import/export");

H.matrixCell("Slides", "virtualized_render", "PASS", function () {
  H.assert(M.scanAppJs(H, "Slides", M.PATTERNS.virtualization) > 0,
    "thumbnail rail/sorter use a viewport window plus overscan");
  H.assert(anchor(GUARD, "slide-thumbnails").line > 0);
}, anchor(GUARD, "slide-thumbnails"),
  "slide-thumbnails still renders the requested deck; the client mounts a bounded rail/sorter window (#3711)");

H.matrixCell("Slides", "memory_caps", "PASS", function () {
  H.assert(anchor("botserver/crates/botslides/src/handlers/admission.rs",
    "per-request memory admission and import budget").line > 0);
  H.assert(anchor("botserver/crates/botslides/src/pptx/import.rs",
    "import_budget").line > 0);
}, anchor("botserver/crates/botslides/src/handlers/admission.rs",
  "per-request memory admission and import budget"),
  "server uses a shared cgroup-derived gate + import budget for Slides (#2530); the client path still loads a whole deck");

H.matrixCell("Slides", "documented_oom", "PASS", function () {
  H.assert(anchor("botserver/crates/botcore/src/shared/memory_admission/error.rs",
    "HTTP 507").line > 0);
  H.assert(anchor("botserver/crates/botslides/src/handlers/admission.rs",
    "fn reject").line > 0);
}, anchor("botserver/crates/botcore/src/shared/memory_admission/error.rs", "HTTP 507"),
  "slides reject() maps shared AdmissionError to 413/507/429; 507 documents peak-heap-over-budget");
