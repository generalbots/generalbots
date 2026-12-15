"use strict";

var harness = require("./webtest-slides-insert/00_harness");

require("./webtest-slides-insert/10_insert");
require("./webtest-slides-insert/11_insert_async");
require("./webtest-slides-insert/12_insert_drop");

harness.finish();
