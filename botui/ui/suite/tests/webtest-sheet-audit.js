"use strict";

var harness = require("./webtest-sheet-audit/00_harness");

require("./webtest-sheet-audit/10_graph");
require("./webtest-sheet-audit/20_eval");
require("./webtest-sheet-audit/30_reports");
require("./webtest-sheet-audit/40_ui");
require("./webtest-sheet-audit/50_static");

harness.finish();
