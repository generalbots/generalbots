"use strict";

var harness = require("./webtest-sheet-ocr/00_harness");

require("./webtest-sheet-ocr/10_confidence_gate");
require("./webtest-sheet-ocr/20_confidence_treatment");
require("./webtest-sheet-ocr/30_pipeline_baseline");
require("./webtest-sheet-ocr/40_bug_proofs");

harness.finish();
