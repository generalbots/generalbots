"use strict";

var harness = require("./webtest-sheet-connect/00_harness");

require("./webtest-sheet-connect/10_connect");
require("./webtest-sheet-connect/11_sheets_connect");
require("./webtest-sheet-connect/12_sheets_connect_more");

harness.finish();
