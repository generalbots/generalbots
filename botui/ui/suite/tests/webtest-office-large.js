"use strict";

var harness = require("./webtest-office-large/00_harness");

require("./webtest-office-large/01_matrix");
require("./webtest-office-large/10_docs");
require("./webtest-office-large/11_sheet");
require("./webtest-office-large/12_slides");
require("./webtest-office-large/20_vm");
require("./webtest-office-large/30_complete");

harness.finish();
