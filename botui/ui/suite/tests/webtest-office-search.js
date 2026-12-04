"use strict";

var harness = require("./webtest-office-search/00_harness");

require("./webtest-office-search/10_command_palette");
require("./webtest-office-search/11_universal_search");
require("./webtest-office-search/20_static_gaps");

harness.finish();
