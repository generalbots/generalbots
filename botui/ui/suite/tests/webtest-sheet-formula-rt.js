"use strict";

var harness = require("./webtest-sheet-formula-rt/00_harness");

require("./webtest-sheet-formula-rt/10_roundtrip");
require("./webtest-sheet-formula-rt/20_errors_persistence");
require("./webtest-sheet-formula-rt/30_formula_semantics");

harness.finish();
