"use strict";

var harness = require("./webtest-sheet-large/00_harness");

require("./webtest-sheet-large/10_measure_js");
require("./webtest-sheet-large/11_measure_rust");
require("./webtest-sheet-large/20_criteria");
require("./webtest-sheet-large/30_vm");

harness.finish();
